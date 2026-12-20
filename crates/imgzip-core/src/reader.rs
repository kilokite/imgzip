use crate::codec::av1::decode_av1_chunk;
use crate::codec::lossless::decode_lossless_sequence;
use crate::color::{encode_image_bytes, merge_rgba, DecodedPixels};
use crate::error::{ImgzipError, Result};
use crate::format::{
    decode_footer, parse_trailer, read_header, sanitize_entry_name, ArchiveIndex, ArchiveStats,
    BucketInfo, ChunkInfo, CodecKind, ExtractReport, PhotoEntry, VerifyReport, HEADER_LEN,
    TRAILER_LEN,
};
use crate::metadata::MetaBlobTable;
use crate::options::{ExtractOptions, OutputImageFormat, ProgressEvent, ProgressPhase};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

enum ArchiveSource {
    File(Mutex<File>),
    Memory(Arc<Vec<u8>>),
}

impl ArchiveSource {
    fn read_exact_at(&self, offset: u64, len: usize) -> Result<Vec<u8>> {
        match self {
            ArchiveSource::File(file_mutex) => {
                let mut file = file_mutex.lock().map_err(|_| {
                    ImgzipError::Io(std::io::Error::other("archive file lock poisoned"))
                })?;
                file.seek(SeekFrom::Start(offset))?;
                let mut buf = vec![0u8; len];
                file.read_exact(&mut buf)?;
                Ok(buf)
            }
            ArchiveSource::Memory(bytes) => {
                let start = usize::try_from(offset).map_err(|_| {
                    ImgzipError::CorruptedArchive("archive offset out of bounds".to_string())
                })?;
                let end = start.checked_add(len).ok_or_else(|| {
                    ImgzipError::CorruptedArchive("archive slice length overflow".to_string())
                })?;
                bytes.get(start..end).map(|s| s.to_vec()).ok_or_else(|| {
                    ImgzipError::CorruptedArchive("archive read out of bounds".to_string())
                })
            }
        }
    }
}

type CachedChunkFrames = Arc<Vec<Vec<u8>>>;

/// Small LRU cache of decoded chunks so sequential single-photo reads avoid re-decoding the same GOP.
struct ChunkCache {
    max_chunks: usize,
    max_bytes: usize,
    total_bytes: usize,
    order: VecDeque<u32>,
    entries: HashMap<u32, (CachedChunkFrames, usize)>,
}

impl ChunkCache {
    fn new(max_chunks: usize, max_bytes: usize) -> Self {
        Self {
            max_chunks,
            max_bytes,
            total_bytes: 0,
            order: VecDeque::new(),
            entries: HashMap::new(),
        }
    }

    fn get(&mut self, chunk_id: u32) -> Option<Arc<Vec<Vec<u8>>>> {
        let frames = self.entries.get(&chunk_id).map(|(f, _)| Arc::clone(f))?;
        if let Some(pos) = self.order.iter().position(|&id| id == chunk_id) {
            self.order.remove(pos);
            self.order.push_back(chunk_id);
        }
        Some(frames)
    }

    fn insert(&mut self, chunk_id: u32, frames: Arc<Vec<Vec<u8>>>) {
        let approx_bytes: usize = frames.iter().map(|f| f.len()).sum();
        if approx_bytes > self.max_bytes {
            return;
        }
        if self.entries.contains_key(&chunk_id) {
            return;
        }
        while self.entries.len() >= self.max_chunks
            || (self.total_bytes + approx_bytes > self.max_bytes && !self.order.is_empty())
        {
            if let Some(oldest) = self.order.pop_front() {
                if let Some((_, sz)) = self.entries.remove(&oldest) {
                    self.total_bytes = self.total_bytes.saturating_sub(sz);
                }
            }
        }
        self.total_bytes += approx_bytes;
        self.order.push_back(chunk_id);
        self.entries.insert(chunk_id, (frames, approx_bytes));
    }
}

/// Random-access reader for `.imgz` archives (supports files on disk and in-memory buffers).
pub struct ArchiveReader {
    source: ArchiveSource,
    archive_total_bytes: u64,
    footer_len: u64,
    index: ArchiveIndex,
    entry_map: HashMap<String, usize>,
    meta_table: OnceLock<Option<MetaBlobTable>>,
    chunk_cache: Mutex<ChunkCache>,
}

impl ArchiveReader {
    /// Open an `.imgz` archive file on disk.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let mut file = File::open(path.as_ref())?;
        let total_len = file.metadata()?.len();
        if total_len < (HEADER_LEN + TRAILER_LEN) as u64 {
            return Err(ImgzipError::InvalidTrailer);
        }
        let _header = read_header(&mut file)?;

        file.seek(SeekFrom::End(-(TRAILER_LEN as i64)))?;
        let mut trailer_buf = [0u8; TRAILER_LEN];
        file.read_exact(&mut trailer_buf)?;
        let trailer = parse_trailer(&trailer_buf)?;

        let footer_end = trailer
            .footer_offset
            .checked_add(trailer.footer_len)
            .ok_or_else(|| ImgzipError::CorruptedArchive("footer offset overflow".to_string()))?;
        if trailer.footer_offset < HEADER_LEN as u64 || footer_end > total_len - TRAILER_LEN as u64
        {
            return Err(ImgzipError::CorruptedArchive(
                "footer bounds exceed archive size".to_string(),
            ));
        }

        file.seek(SeekFrom::Start(trailer.footer_offset))?;
        let footer_len = usize::try_from(trailer.footer_len)
            .map_err(|_| ImgzipError::CorruptedArchive("footer length too large".to_string()))?;
        let mut footer_bytes = vec![0u8; footer_len];
        file.read_exact(&mut footer_bytes)?;

        let index = decode_footer(&footer_bytes, trailer.footer_crc32)?;
        Self::from_parts(
            ArchiveSource::File(Mutex::new(file)),
            total_len,
            trailer.footer_len,
            index,
        )
    }

    /// Open an `.imgz` archive directly from an in-memory byte buffer.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self> {
        let total_len = bytes.len() as u64;
        if bytes.len() < HEADER_LEN + TRAILER_LEN {
            return Err(ImgzipError::InvalidTrailer);
        }
        let _header = read_header(&bytes[..HEADER_LEN])?;

        let trailer_buf: [u8; TRAILER_LEN] = bytes[bytes.len() - TRAILER_LEN..]
            .try_into()
            .map_err(|_| ImgzipError::InvalidTrailer)?;
        let trailer = parse_trailer(&trailer_buf)?;

        let footer_end = trailer
            .footer_offset
            .checked_add(trailer.footer_len)
            .ok_or_else(|| ImgzipError::CorruptedArchive("footer offset overflow".to_string()))?;
        if trailer.footer_offset < HEADER_LEN as u64 || footer_end > total_len - TRAILER_LEN as u64
        {
            return Err(ImgzipError::CorruptedArchive(
                "footer bounds exceed archive size".to_string(),
            ));
        }

        let start = trailer.footer_offset as usize;
        let end = footer_end as usize;
        let index = decode_footer(&bytes[start..end], trailer.footer_crc32)?;

        Self::from_parts(
            ArchiveSource::Memory(Arc::new(bytes)),
            total_len,
            trailer.footer_len,
            index,
        )
    }

    fn from_parts(
        source: ArchiveSource,
        archive_total_bytes: u64,
        footer_len: u64,
        index: ArchiveIndex,
    ) -> Result<Self> {
        let mut entry_map = HashMap::with_capacity(index.entries.len());
        for (i, entry) in index.entries.iter().enumerate() {
            // Re-validate entry names on read for defense-in-depth against tampered archives.
            let sanitized = sanitize_entry_name(&entry.name)?;
            if sanitized != entry.name {
                return Err(ImgzipError::InvalidPath(entry.name.clone()));
            }
            entry_map.insert(entry.name.clone(), i);
        }

        Ok(Self {
            source,
            archive_total_bytes,
            footer_len,
            index,
            entry_map,
            meta_table: OnceLock::new(),
            chunk_cache: Mutex::new(ChunkCache::new(2, 192 * 1024 * 1024)),
        })
    }

    pub fn index(&self) -> &ArchiveIndex {
        &self.index
    }

    pub fn entries(&self) -> &[PhotoEntry] {
        &self.index.entries
    }

    pub fn buckets(&self) -> &[BucketInfo] {
        &self.index.buckets
    }

    pub fn chunks(&self) -> &[ChunkInfo] {
        &self.index.chunks
    }

    /// Look up a photo entry by name (automatically normalizes `\` to `/`).
    pub fn get_entry(&self, name: &str) -> Option<&PhotoEntry> {
        if let Some(&idx) = self.entry_map.get(name) {
            return Some(&self.index.entries[idx]);
        }
        let normalized = sanitize_entry_name(name).ok()?;
        self.entry_map
            .get(&normalized)
            .map(|&idx| &self.index.entries[idx])
    }

    /// Compute high-level compression and size statistics for the archive.
    pub fn stats(&self) -> ArchiveStats {
        let original_total_bytes: u64 = self.index.entries.iter().map(|e| e.orig_size_bytes).sum();
        let payload_bytes: u64 = self
            .index
            .chunks
            .iter()
            .map(|c| c.byte_len + c.alpha_byte_len.unwrap_or(0))
            .sum();
        let metadata_bytes = self
            .index
            .meta_blob
            .as_ref()
            .map_or(0, |m| m.compressed_len);
        let ratio = if original_total_bytes > 0 {
            self.archive_total_bytes as f64 / original_total_bytes as f64
        } else {
            1.0
        };
        let savings = ((1.0 - ratio) * 100.0).clamp(-1000.0, 100.0);

        ArchiveStats {
            version: self.index.version,
            generator: self.index.generator.clone(),
            preset: self.index.preset.clone(),
            created_at_unix_ms: self.index.created_at_unix_ms,
            photo_count: self.index.entries.len(),
            bucket_count: self.index.buckets.len(),
            chunk_count: self.index.chunks.len(),
            original_total_bytes,
            archive_total_bytes: self.archive_total_bytes,
            payload_bytes,
            metadata_bytes,
            index_bytes: self.footer_len,
            compression_ratio: ratio,
            space_savings_percent: savings,
        }
    }

    fn load_meta_table(&self) -> Result<Option<&MetaBlobTable>> {
        if let Some(existing) = self.meta_table.get() {
            return Ok(existing.as_ref());
        }
        let loaded = match &self.index.meta_blob {
            None => None,
            Some(header) => {
                let len = usize::try_from(header.compressed_len).map_err(|_| {
                    ImgzipError::CorruptedArchive("metadata blob length overflow".to_string())
                })?;
                let compressed = self.source.read_exact_at(header.offset, len)?;
                Some(MetaBlobTable::from_compressed(&compressed, header)?)
            }
        };
        let _ = self.meta_table.set(loaded);
        Ok(self.meta_table.get().and_then(|o| o.as_ref()))
    }

    /// Retrieve raw EXIF bytes for a photo entry, if preserved in the archive.
    pub fn get_exif(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let entry = self
            .get_entry(name)
            .ok_or_else(|| ImgzipError::EntryNotFound(name.to_string()))?;
        let Some(blob_id) = entry.exif_blob_id else {
            return Ok(None);
        };
        let table = self.load_meta_table()?.ok_or_else(|| {
            ImgzipError::CorruptedArchive(
                "entry references EXIF but archive has no metadata blob".to_string(),
            )
        })?;
        Ok(Some(table.get(blob_id)?.to_vec()))
    }

    /// Retrieve raw ICC color profile bytes for a photo entry, if preserved in the archive.
    pub fn get_icc(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let entry = self
            .get_entry(name)
            .ok_or_else(|| ImgzipError::EntryNotFound(name.to_string()))?;
        let Some(blob_id) = entry.icc_blob_id else {
            return Ok(None);
        };
        let table = self.load_meta_table()?.ok_or_else(|| {
            ImgzipError::CorruptedArchive(
                "entry references ICC but archive has no metadata blob".to_string(),
            )
        })?;
        Ok(Some(table.get(blob_id)?.to_vec()))
    }

    /// Verify all CRC32 checksums (chunks, alpha streams, and metadata blob) across the archive.
    pub fn verify(&self) -> Result<VerifyReport> {
        let mut verified_chunks = 0usize;
        let mut verified_alpha_chunks = 0usize;

        for chunk in &self.index.chunks {
            let len = usize::try_from(chunk.byte_len).map_err(|_| {
                ImgzipError::CorruptedArchive(format!("chunk {} length overflow", chunk.id))
            })?;
            let bytes = self.source.read_exact_at(chunk.offset, len)?;
            let actual = crc32fast::hash(&bytes);
            if actual != chunk.crc32 {
                return Err(ImgzipError::ChecksumMismatch {
                    context: format!("chunk #{}", chunk.id),
                    expected: chunk.crc32,
                    actual,
                });
            }
            verified_chunks += 1;

            if let (Some(a_off), Some(a_len), Some(a_crc)) =
                (chunk.alpha_offset, chunk.alpha_byte_len, chunk.alpha_crc32)
            {
                let alen = usize::try_from(a_len).map_err(|_| {
                    ImgzipError::CorruptedArchive(format!(
                        "alpha chunk {} length overflow",
                        chunk.id
                    ))
                })?;
                let abytes = self.source.read_exact_at(a_off, alen)?;
                let actual_a = crc32fast::hash(&abytes);
                if actual_a != a_crc {
                    return Err(ImgzipError::ChecksumMismatch {
                        context: format!("alpha chunk #{}", chunk.id),
                        expected: a_crc,
                        actual: actual_a,
                    });
                }
                verified_alpha_chunks += 1;
            }
        }

        let verified_metadata_blob = if self.index.meta_blob.is_some() {
            let _ = self.load_meta_table()?;
            true
        } else {
            false
        };

        Ok(VerifyReport {
            valid: true,
            photo_count: self.index.entries.len(),
            chunk_count: self.index.chunks.len(),
            verified_chunks,
            verified_alpha_chunks,
            verified_metadata_blob,
        })
    }

    fn decode_chunk_uncached(&self, chunk_id: u32) -> Result<Vec<Vec<u8>>> {
        let chunk = self
            .index
            .chunks
            .iter()
            .find(|c| c.id == chunk_id)
            .ok_or_else(|| ImgzipError::CorruptedArchive(format!("missing chunk #{chunk_id}")))?;
        let bucket = self
            .index
            .buckets
            .get(chunk.bucket_id as usize)
            .ok_or_else(|| {
                ImgzipError::CorruptedArchive(format!("missing bucket #{}", chunk.bucket_id))
            })?;

        let len = usize::try_from(chunk.byte_len).map_err(|_| {
            ImgzipError::CorruptedArchive(format!("chunk {chunk_id} length overflow"))
        })?;
        let payload = self.source.read_exact_at(chunk.offset, len)?;
        let actual_crc = crc32fast::hash(&payload);
        if actual_crc != chunk.crc32 {
            return Err(ImgzipError::ChecksumMismatch {
                context: format!("chunk #{chunk_id}"),
                expected: chunk.crc32,
                actual: actual_crc,
            });
        }

        let alpha_payload = if let (Some(a_off), Some(a_len), Some(a_crc)) =
            (chunk.alpha_offset, chunk.alpha_byte_len, chunk.alpha_crc32)
        {
            let alen = usize::try_from(a_len).map_err(|_| {
                ImgzipError::CorruptedArchive(format!("alpha chunk {chunk_id} length overflow"))
            })?;
            let abytes = self.source.read_exact_at(a_off, alen)?;
            let actual_a = crc32fast::hash(&abytes);
            if actual_a != a_crc {
                return Err(ImgzipError::ChecksumMismatch {
                    context: format!("alpha chunk #{chunk_id}"),
                    expected: a_crc,
                    actual: actual_a,
                });
            }
            Some(abytes)
        } else {
            None
        };

        decode_chunk_payload(bucket, chunk, &payload, alpha_payload.as_deref())
    }

    fn decode_chunk_cached(&self, chunk_id: u32) -> Result<Arc<Vec<Vec<u8>>>> {
        if let Ok(mut cache) = self.chunk_cache.lock() {
            if let Some(hit) = cache.get(chunk_id) {
                return Ok(hit);
            }
        }

        let frames = Arc::new(self.decode_chunk_uncached(chunk_id)?);

        if let Ok(mut cache) = self.chunk_cache.lock() {
            cache.insert(chunk_id, Arc::clone(&frames));
        }

        Ok(frames)
    }

    /// Decode a single photo into raw tightly-packed RGB8 (or RGBA8 if `has_alpha`) pixels.
    pub fn extract_pixels(&self, name: &str) -> Result<DecodedPixels> {
        let entry = self
            .get_entry(name)
            .ok_or_else(|| ImgzipError::EntryNotFound(name.to_string()))?;
        let chunk_frames = self.decode_chunk_cached(entry.chunk_id)?;
        let frame = chunk_frames
            .get(entry.frame_index as usize)
            .ok_or_else(|| {
                ImgzipError::CorruptedArchive(format!(
                    "frame index {} out of bounds in chunk #{}",
                    entry.frame_index, entry.chunk_id
                ))
            })?;

        Ok(DecodedPixels {
            width: entry.orig_width,
            height: entry.orig_height,
            has_alpha: entry.has_alpha,
            pixels: frame.clone(),
        })
    }

    /// Decode and re-encode a single photo into image file bytes (JPEG/PNG/WebP/etc.) with EXIF/ICC restored.
    pub fn extract_entry_bytes(&self, name: &str, options: &ExtractOptions) -> Result<Vec<u8>> {
        options.validate()?;
        let entry = self
            .get_entry(name)
            .ok_or_else(|| ImgzipError::EntryNotFound(name.to_string()))?;
        let chunk_frames = self.decode_chunk_cached(entry.chunk_id)?;
        let frame = chunk_frames
            .get(entry.frame_index as usize)
            .ok_or_else(|| {
                ImgzipError::CorruptedArchive(format!(
                    "frame index {} out of bounds in chunk #{}",
                    entry.frame_index, entry.chunk_id
                ))
            })?;

        let (exif, icc) = if options.preserve_metadata {
            let table = self.load_meta_table()?;
            let exif = match (entry.exif_blob_id, table) {
                (Some(id), Some(t)) => Some(t.get(id)?),
                _ => None,
            };
            let icc = match (entry.icc_blob_id, table) {
                (Some(id), Some(t)) => Some(t.get(id)?),
                _ => None,
            };
            (exif, icc)
        } else {
            (None, None)
        };

        let target_format = options.format.resolve(entry.orig_format);
        encode_image_bytes(
            frame,
            entry.orig_width,
            entry.orig_height,
            entry.has_alpha,
            target_format,
            options.jpeg_quality,
            exif,
            icc,
            &entry.name,
        )
    }

    /// Extract a single photo directly to a destination file on disk.
    pub fn extract_entry_to_file(
        &self,
        name: &str,
        output_path: impl AsRef<Path>,
        options: &ExtractOptions,
    ) -> Result<usize> {
        let output_path = output_path.as_ref();
        if !options.overwrite && output_path.exists() {
            return Err(ImgzipError::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("output file already exists: {}", output_path.display()),
            )));
        }
        let bytes = self.extract_entry_bytes(name, options)?;
        if let Some(parent) = output_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(output_path, &bytes)?;
        if options.preserve_mtime {
            if let Some(ms) = self.get_entry(name).and_then(|e| e.mtime_unix_ms) {
                apply_mtime(output_path, ms);
            }
        }
        Ok(bytes.len())
    }

    /// Extract all photos in the archive to `output_dir`.
    ///
    /// Decodes every chunk exactly once in parallel across worker threads.
    pub fn extract_all(
        &self,
        output_dir: impl AsRef<Path>,
        options: &ExtractOptions,
        progress: Option<&(dyn Fn(ProgressEvent) + Sync)>,
    ) -> Result<ExtractReport> {
        options.validate()?;
        let started = Instant::now();
        let output_dir = output_dir.as_ref();
        fs::create_dir_all(output_dir)?;

        // Preload metadata table once if needed so workers can borrow it lock-free.
        if options.preserve_metadata {
            let _ = self.load_meta_table()?;
        }
        let meta_table = self.meta_table.get().and_then(|o| o.as_ref());

        // Group entries by chunk_id so each chunk is read & decoded exactly once.
        let mut entries_by_chunk: BTreeMap<u32, Vec<&PhotoEntry>> = BTreeMap::new();
        for entry in &self.index.entries {
            entries_by_chunk
                .entry(entry.chunk_id)
                .or_default()
                .push(entry);
        }

        let total_photos = self.index.entries.len();
        let extracted_count = AtomicUsize::new(0);
        let total_output_bytes = AtomicU64::new(0);

        let chunk_tasks: Vec<(u32, Vec<&PhotoEntry>)> = entries_by_chunk.into_iter().collect();
        let threads = options.effective_threads();

        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .map_err(|e| ImgzipError::Codec(format!("failed to create rayon thread pool: {e}")))?;

        // Process chunks in bounded batches to keep RAM low on huge archives.
        let batch_size = (threads * 2).clamp(2, 16);
        for batch in chunk_tasks.chunks(batch_size) {
            // Read raw compressed chunk bytes for this batch first.
            let mut raw_chunks = Vec::with_capacity(batch.len());
            for (chunk_id, chunk_entries) in batch {
                let chunk = self
                    .index
                    .chunks
                    .iter()
                    .find(|c| c.id == *chunk_id)
                    .ok_or_else(|| {
                        ImgzipError::CorruptedArchive(format!("missing chunk #{chunk_id}"))
                    })?;
                let bucket = self
                    .index
                    .buckets
                    .get(chunk.bucket_id as usize)
                    .ok_or_else(|| {
                        ImgzipError::CorruptedArchive(format!(
                            "missing bucket #{}",
                            chunk.bucket_id
                        ))
                    })?;

                let len = usize::try_from(chunk.byte_len).map_err(|_| {
                    ImgzipError::CorruptedArchive(format!("chunk {chunk_id} length overflow"))
                })?;
                let payload = self.source.read_exact_at(chunk.offset, len)?;
                let actual_crc = crc32fast::hash(&payload);
                if actual_crc != chunk.crc32 {
                    return Err(ImgzipError::ChecksumMismatch {
                        context: format!("chunk #{chunk_id}"),
                        expected: chunk.crc32,
                        actual: actual_crc,
                    });
                }

                let alpha_payload = if let (Some(a_off), Some(a_len), Some(a_crc)) =
                    (chunk.alpha_offset, chunk.alpha_byte_len, chunk.alpha_crc32)
                {
                    let alen = usize::try_from(a_len).map_err(|_| {
                        ImgzipError::CorruptedArchive(format!(
                            "alpha chunk {chunk_id} length overflow"
                        ))
                    })?;
                    let abytes = self.source.read_exact_at(a_off, alen)?;
                    let actual_a = crc32fast::hash(&abytes);
                    if actual_a != a_crc {
                        return Err(ImgzipError::ChecksumMismatch {
                            context: format!("alpha chunk #{chunk_id}"),
                            expected: a_crc,
                            actual: actual_a,
                        });
                    }
                    Some(abytes)
                } else {
                    None
                };

                raw_chunks.push((
                    bucket,
                    chunk,
                    payload,
                    alpha_payload,
                    chunk_entries.as_slice(),
                ));
            }

            pool.install(|| -> Result<()> {
                raw_chunks.par_iter().try_for_each(
                    |(bucket, chunk, payload, alpha_payload, chunk_entries)| {
                        let frames =
                            decode_chunk_payload(bucket, chunk, payload, alpha_payload.as_deref())?;

                        for entry in *chunk_entries {
                            let frame =
                                frames.get(entry.frame_index as usize).ok_or_else(|| {
                                    ImgzipError::CorruptedArchive(format!(
                                        "frame index {} out of bounds in chunk #{}",
                                        entry.frame_index, chunk.id
                                    ))
                                })?;

                            let target_fmt = options.format.resolve(entry.orig_format);
                            let dest_path = resolve_output_path(
                                output_dir,
                                &entry.name,
                                options.format,
                                target_fmt,
                            )?;

                            if !options.overwrite && dest_path.exists() {
                                return Err(ImgzipError::Io(std::io::Error::new(
                                    std::io::ErrorKind::AlreadyExists,
                                    format!("output file already exists: {}", dest_path.display()),
                                )));
                            }

                            let exif = if options.preserve_metadata {
                                match (entry.exif_blob_id, meta_table) {
                                    (Some(id), Some(t)) => Some(t.get(id)?),
                                    _ => None,
                                }
                            } else {
                                None
                            };
                            let icc = if options.preserve_metadata {
                                match (entry.icc_blob_id, meta_table) {
                                    (Some(id), Some(t)) => Some(t.get(id)?),
                                    _ => None,
                                }
                            } else {
                                None
                            };

                            let encoded = encode_image_bytes(
                                frame,
                                entry.orig_width,
                                entry.orig_height,
                                entry.has_alpha,
                                target_fmt,
                                options.jpeg_quality,
                                exif,
                                icc,
                                &entry.name,
                            )?;

                            if let Some(parent) = dest_path.parent() {
                                fs::create_dir_all(parent)?;
                            }
                            fs::write(&dest_path, &encoded)?;
                            if options.preserve_mtime {
                                if let Some(ms) = entry.mtime_unix_ms {
                                    apply_mtime(&dest_path, ms);
                                }
                            }

                            total_output_bytes.fetch_add(encoded.len() as u64, Ordering::Relaxed);
                            let done = extracted_count.fetch_add(1, Ordering::Relaxed) + 1;
                            if let Some(cb) = progress {
                                cb(ProgressEvent {
                                    phase: ProgressPhase::Extracting,
                                    completed: done,
                                    total: total_photos,
                                    item: Some(entry.name.clone()),
                                });
                            }
                        }

                        Ok(())
                    },
                )
            })?;
        }

        Ok(ExtractReport {
            extracted_count: extracted_count.load(Ordering::Relaxed),
            total_output_bytes: total_output_bytes.load(Ordering::Relaxed),
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    }
}

fn decode_chunk_payload(
    bucket: &BucketInfo,
    chunk: &ChunkInfo,
    payload: &[u8],
    alpha_payload: Option<&[u8]>,
) -> Result<Vec<Vec<u8>>> {
    match bucket.codec {
        CodecKind::LosslessDeltaZstd => {
            let bpp = if bucket.has_alpha { 4usize } else { 3usize };
            decode_lossless_sequence(
                payload,
                chunk.frame_count as usize,
                bucket.orig_width,
                bucket.orig_height,
                bpp,
            )
        }
        CodecKind::Av1 => {
            let rgb_frames = decode_av1_chunk(
                payload,
                chunk.frame_count as usize,
                bucket.orig_width,
                bucket.orig_height,
                bucket.encoded_width,
                bucket.encoded_height,
            )?;

            if bucket.has_alpha {
                let alpha_bytes = alpha_payload.ok_or_else(|| {
                    ImgzipError::CorruptedArchive(format!(
                        "alpha-enabled chunk #{} is missing alpha payload",
                        chunk.id
                    ))
                })?;
                let alpha_frames = decode_lossless_sequence(
                    alpha_bytes,
                    chunk.frame_count as usize,
                    bucket.orig_width,
                    bucket.orig_height,
                    1,
                )?;
                Ok(rgb_frames
                    .into_iter()
                    .zip(alpha_frames)
                    .map(|(rgb, a)| merge_rgba(&rgb, &a))
                    .collect())
            } else {
                Ok(rgb_frames)
            }
        }
    }
}

fn resolve_output_path(
    output_dir: &Path,
    entry_name: &str,
    requested_fmt: OutputImageFormat,
    resolved_fmt: crate::format::ImageFormatKind,
) -> Result<PathBuf> {
    let clean = sanitize_entry_name(entry_name)?;
    let mut path = output_dir.to_path_buf();
    for seg in clean.split('/') {
        path.push(seg);
    }
    if requested_fmt != OutputImageFormat::Original {
        path.set_extension(resolved_fmt.extension());
    }
    Ok(path)
}

fn apply_mtime(path: &Path, unix_ms: i64) {
    if unix_ms <= 0 {
        return;
    }
    if let Ok(file) = File::options().write(true).open(path) {
        let time = UNIX_EPOCH + Duration::from_millis(unix_ms as u64);
        let _ = file.set_modified(time);
    }
}
