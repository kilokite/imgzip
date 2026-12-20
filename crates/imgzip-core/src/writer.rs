use crate::codec::av1::{encode_av1_chunk, Av1EncodeParams};
use crate::codec::lossless::encode_lossless_sequence;
use crate::color::{av1_encoded_dims, decode_image_bytes, split_rgba, DecodedImage};
use crate::error::{ImgzipError, Result};
use crate::format::{
    encode_footer, sanitize_entry_name, unix_time_ms_now, write_header, write_trailer,
    ArchiveIndex, BucketInfo, ChunkInfo, CodecKind, FileTrailer, ImageFormatKind, PackReport,
    PhotoEntry, HEADER_LEN, TRAILER_LEN,
};
use crate::metadata::{ExtractedMetadata, MetaBlobBuilder};
use crate::options::{PackOptions, ProgressEvent, ProgressPhase};
use crate::sort::{compute_thumbnail_sig, natural_cmp, smart_sort_indices, ThumbnailSig};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufWriter, Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Instant, UNIX_EPOCH};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct BucketKey {
    orig_width: u32,
    orig_height: u32,
    has_alpha: bool,
}

struct PendingFrame {
    name: String,
    pixels: Vec<u8>,
    orig_format: ImageFormatKind,
    orig_size_bytes: u64,
    exif_blob_id: Option<u32>,
    icc_blob_id: Option<u32>,
    mtime_unix_ms: Option<i64>,
    thumbnail: Option<ThumbnailSig>,
}

struct ChunkJob {
    chunk_id: u32,
    bucket: BucketInfo,
    frames: Vec<PendingFrame>,
}

struct EncodedChunkResult {
    chunk_id: u32,
    bucket_id: u32,
    payload: Vec<u8>,
    payload_crc32: u32,
    alpha_payload: Option<(Vec<u8>, u32)>,
    entries: Vec<PhotoEntry>,
}

/// Streaming, parallel archive builder that compresses photo sequences into `.imgz`.
pub struct ArchiveWriter<W: Write> {
    writer: W,
    options: PackOptions,
    bytes_written: u64,
    started_at: Instant,
    finished: bool,
    seen_names: HashSet<String>,
    bucket_map: HashMap<BucketKey, u32>,
    buckets: Vec<BucketInfo>,
    pending_by_bucket: HashMap<u32, Vec<PendingFrame>>,
    ready_jobs: Vec<ChunkJob>,
    next_chunk_id: u32,
    chunks: Vec<ChunkInfo>,
    entries: Vec<PhotoEntry>,
    meta_builder: MetaBlobBuilder,
    original_total_bytes: u64,
    photo_count: usize,
}

impl ArchiveWriter<BufWriter<File>> {
    /// Create a new `.imgz` archive file on disk.
    pub fn create(path: impl AsRef<Path>, options: PackOptions) -> Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let file = File::create(path)?;
        Self::new(BufWriter::with_capacity(256 * 1024, file), options)
    }
}

impl ArchiveWriter<Cursor<Vec<u8>>> {
    /// Create an in-memory `.imgz` archive writer.
    pub fn in_memory(options: PackOptions) -> Result<Self> {
        Self::new(Cursor::new(Vec::new()), options)
    }

    /// Finalize the in-memory archive and return `(archive_bytes, report)`.
    pub fn finish_into_bytes(mut self) -> Result<(Vec<u8>, PackReport)> {
        let report = self.finish_with_progress(None)?;
        let bytes = self.writer.into_inner();
        Ok((bytes, report))
    }
}

impl<W: Write> ArchiveWriter<W> {
    /// Create a new archive writer wrapping any `Write` sink.
    pub fn new(mut writer: W, options: PackOptions) -> Result<Self> {
        options.validate()?;
        write_header(&mut writer)?;
        Ok(Self {
            writer,
            options,
            bytes_written: HEADER_LEN as u64,
            started_at: Instant::now(),
            finished: false,
            seen_names: HashSet::new(),
            bucket_map: HashMap::new(),
            buckets: Vec::new(),
            pending_by_bucket: HashMap::new(),
            ready_jobs: Vec::new(),
            next_chunk_id: 0,
            chunks: Vec::new(),
            entries: Vec::new(),
            meta_builder: MetaBlobBuilder::new(),
            original_total_bytes: 0,
            photo_count: 0,
        })
    }

    /// Read and add an image file from disk under `entry_name`.
    pub fn add_file(&mut self, path: impl AsRef<Path>, entry_name: &str) -> Result<()> {
        let path = path.as_ref();
        let bytes = fs::read(path)?;
        let mtime_unix_ms = fs::metadata(path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64);
        self.add_bytes(entry_name, &bytes, mtime_unix_ms)
    }

    /// Decode and add an encoded image (JPEG/PNG/WebP/BMP/TIFF) from bytes.
    pub fn add_bytes(
        &mut self,
        entry_name: &str,
        bytes: &[u8],
        mtime_unix_ms: Option<i64>,
    ) -> Result<()> {
        if self.finished {
            return Err(ImgzipError::WriterFinished);
        }
        let clean_name = sanitize_entry_name(entry_name)?;
        if self.seen_names.contains(&clean_name) {
            return Err(ImgzipError::DuplicateEntry(clean_name));
        }
        let decoded = decode_image_bytes(bytes, &clean_name, self.options.preserve_metadata)?;
        self.push_decoded(clean_name, decoded, bytes.len() as u64, mtime_unix_ms)
    }

    /// Add already-decoded raw RGB8 or RGBA8 pixels directly.
    #[allow(clippy::too_many_arguments)]
    pub fn add_raw_pixels(
        &mut self,
        entry_name: &str,
        pixels: Vec<u8>,
        width: u32,
        height: u32,
        has_alpha: bool,
        orig_format: ImageFormatKind,
        exif: Option<Vec<u8>>,
        icc: Option<Vec<u8>>,
        mtime_unix_ms: Option<i64>,
    ) -> Result<()> {
        if self.finished {
            return Err(ImgzipError::WriterFinished);
        }
        let clean_name = sanitize_entry_name(entry_name)?;
        if self.seen_names.contains(&clean_name) {
            return Err(ImgzipError::DuplicateEntry(clean_name));
        }
        let bpp = if has_alpha { 4usize } else { 3usize };
        let expected_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(bpp))
            .ok_or_else(|| ImgzipError::InvalidOption("image dimensions overflow".to_string()))?;
        if width == 0 || height == 0 || pixels.len() != expected_len {
            return Err(ImgzipError::InvalidOption(format!(
                "raw pixel buffer length mismatch for '{clean_name}': expected {expected_len}, got {}",
                pixels.len()
            )));
        }
        let orig_size = pixels.len() as u64;
        let decoded = DecodedImage {
            width,
            height,
            pixels,
            has_alpha,
            orig_format,
            metadata: ExtractedMetadata { exif, icc },
        };
        self.push_decoded(clean_name, decoded, orig_size, mtime_unix_ms)
    }

    pub(crate) fn push_decoded(
        &mut self,
        clean_name: String,
        decoded: DecodedImage,
        orig_size_bytes: u64,
        mtime_unix_ms: Option<i64>,
    ) -> Result<()> {
        if self.finished {
            return Err(ImgzipError::WriterFinished);
        }
        if !self.seen_names.insert(clean_name.clone()) {
            return Err(ImgzipError::DuplicateEntry(clean_name));
        }

        let bucket_id = self.get_or_create_bucket(decoded.width, decoded.height, decoded.has_alpha);

        let exif_blob_id = if self.options.preserve_metadata {
            decoded
                .metadata
                .exif
                .as_deref()
                .map(|b| self.meta_builder.intern(b))
        } else {
            None
        };
        let icc_blob_id = if self.options.preserve_metadata {
            decoded
                .metadata
                .icc
                .as_deref()
                .map(|b| self.meta_builder.intern(b))
        } else {
            None
        };

        let thumbnail = if self.options.smart_sort {
            Some(compute_thumbnail_sig(
                &decoded.pixels,
                decoded.width,
                decoded.height,
                decoded.has_alpha,
            ))
        } else {
            None
        };

        self.original_total_bytes += orig_size_bytes;
        self.photo_count += 1;

        let pending = self.pending_by_bucket.entry(bucket_id).or_default();
        pending.push(PendingFrame {
            name: clean_name,
            pixels: decoded.pixels,
            orig_format: decoded.orig_format,
            orig_size_bytes,
            exif_blob_id,
            icc_blob_id,
            mtime_unix_ms,
            thumbnail,
        });

        // In streaming (non-smart-sort) mode, flush completed GOP chunks incrementally to bound RAM.
        if !self.options.smart_sort && pending.len() >= self.options.gop_size as usize {
            let frames = std::mem::take(pending);
            let bucket = self.buckets[bucket_id as usize].clone();
            let chunk_id = self.next_chunk_id;
            self.next_chunk_id += 1;
            self.ready_jobs.push(ChunkJob {
                chunk_id,
                bucket,
                frames,
            });

            let max_in_flight = self.options.effective_threads().clamp(1, 8);
            if self.ready_jobs.len() >= max_in_flight {
                self.flush_ready_jobs(None)?;
            }
        }

        Ok(())
    }

    fn get_or_create_bucket(&mut self, width: u32, height: u32, has_alpha: bool) -> u32 {
        let key = BucketKey {
            orig_width: width,
            orig_height: height,
            has_alpha,
        };
        if let Some(&id) = self.bucket_map.get(&key) {
            return id;
        }
        let id = self.buckets.len() as u32;
        let lossless = self.options.preset.is_lossless();
        let (encoded_width, encoded_height) = if lossless {
            (width, height)
        } else {
            av1_encoded_dims(width, height)
        };
        let info = BucketInfo {
            id,
            orig_width: width,
            orig_height: height,
            encoded_width,
            encoded_height,
            has_alpha,
            chroma: self.options.effective_chroma(),
            codec: if lossless {
                CodecKind::LosslessDeltaZstd
            } else {
                CodecKind::Av1
            },
            lossless,
            bit_depth: 8,
        };
        self.buckets.push(info);
        self.bucket_map.insert(key, id);
        id
    }

    fn flush_ready_jobs(
        &mut self,
        progress: Option<&(dyn Fn(ProgressEvent) + Sync)>,
    ) -> Result<()> {
        if self.ready_jobs.is_empty() {
            return Ok(());
        }

        let jobs = std::mem::take(&mut self.ready_jobs);
        let total_jobs = jobs.len();
        let completed_frames = AtomicUsize::new(0);
        let total_batch_frames: usize = jobs.iter().map(|j| j.frames.len()).sum();

        let total_threads = self.options.effective_threads();
        let per_chunk_threads = (total_threads / total_jobs.max(1)).clamp(1, 8);
        let opts = self.options.clone();

        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(total_threads)
            .build()
            .map_err(|e| ImgzipError::Codec(format!("failed to create rayon thread pool: {e}")))?;

        let results: Result<Vec<EncodedChunkResult>> = pool.install(|| {
            jobs.into_par_iter()
                .map(|job| {
                    let frame_count = job.frames.len();
                    let res = encode_chunk_job(job, &opts, per_chunk_threads)?;
                    let done =
                        completed_frames.fetch_add(frame_count, Ordering::Relaxed) + frame_count;
                    if let Some(cb) = progress {
                        cb(ProgressEvent {
                            phase: ProgressPhase::Encoding,
                            completed: done,
                            total: total_batch_frames,
                            item: Some(format!("chunk #{}", res.chunk_id)),
                        });
                    }
                    Ok(res)
                })
                .collect()
        });

        let mut encoded_chunks = results?;
        encoded_chunks.sort_by_key(|c| c.chunk_id);

        for chunk in encoded_chunks {
            let offset = self.bytes_written;
            let byte_len = chunk.payload.len() as u64;
            self.writer.write_all(&chunk.payload)?;
            self.bytes_written += byte_len;

            let (alpha_offset, alpha_byte_len, alpha_crc32) =
                if let Some((alpha_bytes, alpha_crc)) = chunk.alpha_payload {
                    let a_off = self.bytes_written;
                    let a_len = alpha_bytes.len() as u64;
                    self.writer.write_all(&alpha_bytes)?;
                    self.bytes_written += a_len;
                    (Some(a_off), Some(a_len), Some(alpha_crc))
                } else {
                    (None, None, None)
                };

            let frame_count = chunk.entries.len() as u32;
            self.chunks.push(ChunkInfo {
                id: chunk.chunk_id,
                bucket_id: chunk.bucket_id,
                offset,
                byte_len,
                crc32: chunk.payload_crc32,
                frame_count,
                alpha_offset,
                alpha_byte_len,
                alpha_crc32,
            });
            self.entries.extend(chunk.entries);
        }

        Ok(())
    }

    /// Finalize encoding all remaining buffered photos, write metadata + index + trailer, and flush.
    pub fn finish(&mut self) -> Result<PackReport> {
        self.finish_with_progress(None)
    }

    /// Finalize archive with an optional progress callback.
    pub fn finish_with_progress(
        &mut self,
        progress: Option<&(dyn Fn(ProgressEvent) + Sync)>,
    ) -> Result<PackReport> {
        if self.finished {
            return Err(ImgzipError::WriterFinished);
        }
        if self.photo_count == 0 {
            return Err(ImgzipError::EmptyArchive);
        }

        // Convert remaining per-bucket pending frames into chunk jobs.
        let mut bucket_ids: Vec<u32> = self.pending_by_bucket.keys().copied().collect();
        bucket_ids.sort_unstable();

        for bucket_id in bucket_ids {
            let mut frames = match self.pending_by_bucket.remove(&bucket_id) {
                Some(f) if !f.is_empty() => f,
                _ => continue,
            };

            if self.options.smart_sort && frames.len() > 2 {
                if let Some(cb) = progress {
                    cb(ProgressEvent {
                        phase: ProgressPhase::Sorting,
                        completed: 0,
                        total: frames.len(),
                        item: Some(format!("bucket #{bucket_id}")),
                    });
                }
                let sigs: Vec<ThumbnailSig> = frames
                    .iter()
                    .map(|f| f.thumbnail.unwrap_or([0u8; 192]))
                    .collect();
                let order = smart_sort_indices(&sigs);
                let mut slots: Vec<Option<PendingFrame>> = frames.into_iter().map(Some).collect();
                frames = order
                    .into_iter()
                    .map(|idx| slots[idx].take().unwrap())
                    .collect();
            }

            let bucket = self.buckets[bucket_id as usize].clone();
            let gop = self.options.gop_size as usize;

            while !frames.is_empty() {
                let take = frames.len().min(gop);
                let batch: Vec<PendingFrame> = frames.drain(..take).collect();
                let chunk_id = self.next_chunk_id;
                self.next_chunk_id += 1;
                self.ready_jobs.push(ChunkJob {
                    chunk_id,
                    bucket: bucket.clone(),
                    frames: batch,
                });
            }
        }

        // Flush remaining jobs in parallel batches so memory stays bounded.
        let max_batch = (self.options.effective_threads() * 2).clamp(2, 16);
        let all_jobs = std::mem::take(&mut self.ready_jobs);
        let total_remaining_frames: usize = all_jobs.iter().map(|j| j.frames.len()).sum();
        let mut encoded_so_far = 0usize;

        let mut iter = all_jobs.into_iter();
        loop {
            let batch: Vec<ChunkJob> = iter.by_ref().take(max_batch).collect();
            if batch.is_empty() {
                break;
            }
            let batch_frames: usize = batch.iter().map(|j| j.frames.len()).sum();
            self.ready_jobs = batch;
            let offset_base = encoded_so_far;
            if let Some(cb) = progress {
                let wrapped = move |ev: ProgressEvent| {
                    cb(ProgressEvent {
                        phase: ev.phase,
                        completed: offset_base + ev.completed,
                        total: total_remaining_frames,
                        item: ev.item,
                    });
                };
                self.flush_ready_jobs(Some(&wrapped))?;
            } else {
                self.flush_ready_jobs(None)?;
            }
            encoded_so_far += batch_frames;
        }

        // Write deduplicated metadata blob (EXIF / ICC).
        let meta_builder = std::mem::take(&mut self.meta_builder);
        let meta_blob = if let Some((meta_bytes, header)) =
            meta_builder.finish(self.bytes_written, self.options.zstd_level)?
        {
            self.writer.write_all(&meta_bytes)?;
            self.bytes_written += meta_bytes.len() as u64;
            Some(header)
        } else {
            None
        };

        // Keep entries ordered deterministically by natural filename order for pleasant listings.
        self.entries.sort_by(|a, b| natural_cmp(&a.name, &b.name));

        let index = ArchiveIndex {
            version: crate::format::FORMAT_VERSION,
            created_at_unix_ms: unix_time_ms_now(),
            generator: format!("imgzip {}", env!("CARGO_PKG_VERSION")),
            preset: self.options.preset.as_str().to_string(),
            buckets: self.buckets.clone(),
            chunks: self.chunks.clone(),
            meta_blob,
            entries: self.entries.clone(),
        };

        let footer_offset = self.bytes_written;
        let (footer_bytes, footer_crc32) = encode_footer(&index, self.options.zstd_level)?;
        let footer_len = footer_bytes.len() as u64;
        self.writer.write_all(&footer_bytes)?;
        self.bytes_written += footer_len;

        write_trailer(
            &mut self.writer,
            FileTrailer {
                footer_offset,
                footer_len,
                footer_crc32,
            },
        )?;
        self.bytes_written += TRAILER_LEN as u64;
        self.writer.flush()?;
        self.finished = true;

        let archive_total_bytes = self.bytes_written;
        let ratio = if self.original_total_bytes > 0 {
            archive_total_bytes as f64 / self.original_total_bytes as f64
        } else {
            1.0
        };
        let savings = ((1.0 - ratio) * 100.0).clamp(-1000.0, 100.0);

        Ok(PackReport {
            photo_count: self.entries.len(),
            bucket_count: self.buckets.len(),
            chunk_count: self.chunks.len(),
            original_total_bytes: self.original_total_bytes,
            archive_total_bytes,
            compression_ratio: ratio,
            space_savings_percent: savings,
            elapsed_ms: self.started_at.elapsed().as_millis() as u64,
        })
    }
}

fn encode_chunk_job(
    job: ChunkJob,
    options: &PackOptions,
    per_chunk_threads: usize,
) -> Result<EncodedChunkResult> {
    let bucket = &job.bucket;
    let chunk_id = job.chunk_id;

    let (payload, alpha_payload) = match bucket.codec {
        CodecKind::LosslessDeltaZstd => {
            let bpp = if bucket.has_alpha { 4usize } else { 3usize };
            let refs: Vec<&[u8]> = job.frames.iter().map(|f| f.pixels.as_slice()).collect();
            let encoded = encode_lossless_sequence(
                &refs,
                bucket.orig_width,
                bucket.orig_height,
                bpp,
                options.zstd_level,
            )?;
            (encoded, None)
        }
        CodecKind::Av1 => {
            let av1_params = Av1EncodeParams {
                orig_width: bucket.orig_width,
                orig_height: bucket.orig_height,
                encoded_width: bucket.encoded_width,
                encoded_height: bucket.encoded_height,
                chroma: bucket.chroma,
                quantizer: options.effective_quantizer(),
                speed: options.effective_speed(),
                threads: per_chunk_threads,
            };

            if bucket.has_alpha {
                let mut rgb_owned = Vec::with_capacity(job.frames.len());
                let mut alpha_owned = Vec::with_capacity(job.frames.len());
                for frame in &job.frames {
                    let (rgb, alpha) = split_rgba(&frame.pixels);
                    rgb_owned.push(rgb);
                    alpha_owned.push(alpha);
                }
                let rgb_refs: Vec<&[u8]> = rgb_owned.iter().map(|v| v.as_slice()).collect();
                let alpha_refs: Vec<&[u8]> = alpha_owned.iter().map(|v| v.as_slice()).collect();

                let av1_bytes = encode_av1_chunk(&rgb_refs, av1_params)?;
                let alpha_bytes = encode_lossless_sequence(
                    &alpha_refs,
                    bucket.orig_width,
                    bucket.orig_height,
                    1,
                    options.zstd_level,
                )?;
                let alpha_crc = crc32fast::hash(&alpha_bytes);
                (av1_bytes, Some((alpha_bytes, alpha_crc)))
            } else {
                let rgb_refs: Vec<&[u8]> = job.frames.iter().map(|f| f.pixels.as_slice()).collect();
                let av1_bytes = encode_av1_chunk(&rgb_refs, av1_params)?;
                (av1_bytes, None)
            }
        }
    };

    let payload_crc32 = crc32fast::hash(&payload);
    let entries: Vec<PhotoEntry> = job
        .frames
        .into_iter()
        .enumerate()
        .map(|(frame_idx, f)| PhotoEntry {
            name: f.name,
            bucket_id: bucket.id,
            chunk_id,
            frame_index: frame_idx as u32,
            orig_width: bucket.orig_width,
            orig_height: bucket.orig_height,
            orig_format: f.orig_format,
            orig_size_bytes: f.orig_size_bytes,
            has_alpha: bucket.has_alpha,
            exif_blob_id: f.exif_blob_id,
            icc_blob_id: f.icc_blob_id,
            mtime_unix_ms: f.mtime_unix_ms,
        })
        .collect();

    Ok(EncodedChunkResult {
        chunk_id,
        bucket_id: bucket.id,
        payload,
        payload_crc32,
        alpha_payload,
        entries,
    })
}

/// Recursively scan a directory for supported image files, returning `(disk_path, relative_entry_name)`
/// sorted in natural order (`img_2.jpg` before `img_10.jpg`).
pub fn discover_images_in_dir(
    dir: impl AsRef<Path>,
    recursive: bool,
) -> Result<Vec<(PathBuf, String)>> {
    let dir = dir.as_ref();
    if !dir.is_dir() {
        return Err(ImgzipError::InvalidOption(format!(
            "input path '{}' is not a directory",
            dir.display()
        )));
    }

    let mut walker = WalkDir::new(dir).follow_links(false);
    if !recursive {
        walker = walker.max_depth(1);
    }

    let mut found = Vec::new();
    for entry in walker {
        let entry = entry.map_err(|e| {
            ImgzipError::Io(std::io::Error::other(format!("directory walk error: {e}")))
        })?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if ImageFormatKind::from_extension(ext).is_none() {
            continue;
        }
        let rel = path.strip_prefix(dir).map_err(|e| {
            ImgzipError::InvalidPath(format!("failed to compute relative path: {e}"))
        })?;
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let clean = sanitize_entry_name(&rel_str)?;
        found.push((path.to_path_buf(), clean));
    }

    found.sort_by(|a, b| natural_cmp(&a.1, &b.1));
    Ok(found)
}

/// Pack all supported images inside a directory into an `.imgz` archive.
pub fn pack_directory(
    input_dir: impl AsRef<Path>,
    output_archive: impl AsRef<Path>,
    options: PackOptions,
    recursive: bool,
    progress: Option<&(dyn Fn(ProgressEvent) + Sync)>,
) -> Result<PackReport> {
    options.validate()?;
    if let Some(cb) = progress {
        cb(ProgressEvent {
            phase: ProgressPhase::Scanning,
            completed: 0,
            total: 0,
            item: Some(input_dir.as_ref().display().to_string()),
        });
    }
    let files = discover_images_in_dir(input_dir, recursive)?;
    if files.is_empty() {
        return Err(ImgzipError::EmptyArchive);
    }
    pack_files(&files, output_archive, options, progress)
}

/// Pack a list of `(disk_path, entry_name)` photo files into an `.imgz` archive.
pub fn pack_files(
    files: &[(PathBuf, String)],
    output_archive: impl AsRef<Path>,
    options: PackOptions,
    progress: Option<&(dyn Fn(ProgressEvent) + Sync)>,
) -> Result<PackReport> {
    options.validate()?;
    if files.is_empty() {
        return Err(ImgzipError::EmptyArchive);
    }

    let total_files = files.len();
    let total_threads = options.effective_threads();
    let preserve_meta = options.preserve_metadata;
    let mut writer = ArchiveWriter::create(output_archive, options.clone())?;

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(total_threads)
        .build()
        .map_err(|e| ImgzipError::Codec(format!("failed to create rayon thread pool: {e}")))?;

    // Decode in bounded parallel batches so memory stays controlled while maximizing throughput.
    let decode_batch = (options.gop_size as usize).clamp(16, 64);
    let mut decoded_so_far = 0usize;

    type DecodedFileItem = (String, DecodedImage, u64, Option<i64>);

    for slice in files.chunks(decode_batch) {
        let batch_decoded: Result<Vec<DecodedFileItem>> = pool.install(|| {
            slice
                .par_iter()
                .map(|(path, name)| {
                    let clean = sanitize_entry_name(name)?;
                    let raw = fs::read(path)?;
                    let orig_size = raw.len() as u64;
                    let mtime = fs::metadata(path)
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as i64);
                    let img = decode_image_bytes(&raw, &clean, preserve_meta)?;
                    Ok((clean, img, orig_size, mtime))
                })
                .collect()
        });

        for (clean, img, orig_size, mtime) in batch_decoded? {
            decoded_so_far += 1;
            if let Some(cb) = progress {
                cb(ProgressEvent {
                    phase: ProgressPhase::Decoding,
                    completed: decoded_so_far,
                    total: total_files,
                    item: Some(clean.clone()),
                });
            }
            writer.push_decoded(clean, img, orig_size, mtime)?;
        }
    }

    writer.finish_with_progress(progress)
}

/// Pack in-memory `(entry_name, image_bytes)` items directly into an in-memory `.imgz` byte buffer.
pub fn pack_buffers<S: AsRef<str>, B: AsRef<[u8]>>(
    items: &[(S, B)],
    options: PackOptions,
) -> Result<(Vec<u8>, PackReport)> {
    options.validate()?;
    if items.is_empty() {
        return Err(ImgzipError::EmptyArchive);
    }

    let preserve_meta = options.preserve_metadata;
    let total_threads = options.effective_threads();
    let mut writer = ArchiveWriter::in_memory(options)?;

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(total_threads)
        .build()
        .map_err(|e| ImgzipError::Codec(format!("failed to create rayon thread pool: {e}")))?;

    let inputs: Vec<(&str, &[u8])> = items
        .iter()
        .map(|(k, v)| (k.as_ref(), v.as_ref()))
        .collect();

    let decoded: Result<Vec<(String, DecodedImage, u64)>> = pool.install(|| {
        inputs
            .par_iter()
            .map(|(name, bytes)| {
                let clean = sanitize_entry_name(name)?;
                let img = decode_image_bytes(bytes, &clean, preserve_meta)?;
                Ok((clean, img, bytes.len() as u64))
            })
            .collect()
    });

    for (clean, img, orig_size) in decoded? {
        writer.push_decoded(clean, img, orig_size, None)?;
    }

    writer.finish_into_bytes()
}
