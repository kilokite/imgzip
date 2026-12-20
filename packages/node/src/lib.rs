use imgzip_core::{
    pack_buffers as core_pack_buffers, pack_directory as core_pack_directory,
    pack_files as core_pack_files, ArchiveReader as CoreArchiveReader,
    ArchiveStats as CoreArchiveStats, ArchiveWriter as CoreArchiveWriter,
    BucketInfo as CoreBucketInfo, ChromaMode, ChunkInfo as CoreChunkInfo,
    DecodedPixels as CoreDecodedPixels, ExtractOptions as CoreExtractOptions,
    ExtractReport as CoreExtractReport, ImageFormatKind, OutputImageFormat,
    PackOptions as CorePackOptions, PackReport as CorePackReport, PhotoEntry as CorePhotoEntry,
    QualityPreset, VerifyReport as CoreVerifyReport,
};
use napi::bindgen_prelude::*;
use napi_derive::napi;
use std::fs::File;
use std::io::{BufWriter, Cursor};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

// ============================================================================
// JS / TS Options & Data Transfer Objects
// ============================================================================

/// Options controlling archive packing (`packDirectory`, `packFiles`, `packBuffers`, `ArchiveWriter`).
#[napi(object)]
#[derive(Debug, Clone, Default)]
pub struct PackOptions {
    /// Compression preset: `"fast" | "balanced" | "high" | "ultra" | "lossless"` (default: `"balanced"`).
    #[napi(ts_type = "'fast' | 'balanced' | 'high' | 'ultra' | 'lossless'")]
    pub preset: Option<String>,
    /// Optional visual quality override `1..=100` (higher = better quality). Ignored for `"lossless"`.
    pub quality: Option<u32>,
    /// Optional AV1 encoder speed `0..=10` (higher = faster encoding).
    pub speed: Option<u32>,
    /// Optional chroma subsampling override: `"yuv420" | "yuv444"`.
    #[napi(ts_type = "'yuv420' | 'yuv444'")]
    pub chroma: Option<String>,
    /// Maximum frames per independent closed-GOP chunk (`1..=512`, default: `48`).
    pub gop_size: Option<u32>,
    /// Reorder photos inside each resolution bucket by visual similarity before encoding (default: `false`).
    pub smart_sort: Option<bool>,
    /// Preserve original EXIF and ICC profiles losslessly (default: `true`).
    pub preserve_metadata: Option<bool>,
    /// Recursively scan subdirectories in `packDirectory` (default: `true`).
    pub recursive: Option<bool>,
    /// Worker thread count (default: auto based on CPU cores).
    pub threads: Option<u32>,
    /// Zstd compression level `1..=19` for metadata and lossless chunks (default: `6`).
    pub zstd_level: Option<i32>,
}

/// Options controlling photo extraction (`unpackArchive`, `extractBuffer`, `extractToFile`, `extractAll`).
#[napi(object)]
#[derive(Debug, Clone, Default)]
pub struct ExtractOptions {
    /// Target output image format: `"original" | "jpeg" | "png" | "webp" | "bmp" | "tiff"` (default: `"original"`).
    #[napi(ts_type = "'original' | 'jpeg' | 'png' | 'webp' | 'bmp' | 'tiff'")]
    pub format: Option<String>,
    /// JPEG encoding quality `1..=100` when writing JPEG outputs (default: `92`).
    pub jpeg_quality: Option<u32>,
    /// Re-inject stored EXIF and ICC metadata when supported by the output format (default: `true`).
    pub preserve_metadata: Option<bool>,
    /// Restore original file modification timestamps when writing to disk (default: `true`).
    pub preserve_mtime: Option<bool>,
    /// Overwrite existing files on disk (default: `true`).
    pub overwrite: Option<bool>,
    /// Worker thread count for batch extraction (default: auto).
    pub threads: Option<u32>,
}

/// File entry specification for `packFiles`.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct PackFileInput {
    /// Path to image file on disk.
    pub path: String,
    /// Optional relative entry name inside the archive (defaults to file basename).
    pub name: Option<String>,
}

/// In-memory photo item for `packBuffers`.
#[napi(object)]
pub struct BufferItem {
    /// Relative entry name inside the archive (e.g. `"burst/frame_0001.jpg"`).
    pub name: String,
    /// Raw encoded image bytes (JPEG, PNG, WebP, BMP, TIFF).
    pub data: Buffer,
}

/// Optional metadata when feeding raw RGB8/RGBA8 pixel buffers to `ArchiveWriter.addRawPixels`.
#[napi(object)]
#[derive(Default)]
pub struct RawPixelOptions {
    /// Set `true` for RGBA8 (4 bytes/pixel), `false` for RGB8 (3 bytes/pixel). Default: `false`.
    pub has_alpha: Option<bool>,
    /// Original format label recorded in index: `"jpeg" | "png" | "webp" | "bmp" | "tiff"`. Default: `"png"`.
    #[napi(ts_type = "'jpeg' | 'png' | 'webp' | 'bmp' | 'tiff'")]
    pub format: Option<String>,
    /// Optional raw EXIF bytes to preserve.
    pub exif: Option<Buffer>,
    /// Optional raw ICC color profile bytes to preserve.
    pub icc: Option<Buffer>,
    /// Optional file modification timestamp (Unix milliseconds).
    pub mtime_unix_ms: Option<i64>,
}

/// Result returned by in-memory packing operations (`packBuffers`, `ArchiveWriter.finishToBuffer`).
#[napi(object)]
pub struct PackBufferResult {
    pub data: Buffer,
    pub report: PackReport,
}

/// Summary report returned after packing an archive.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct PackReport {
    pub photo_count: u32,
    pub bucket_count: u32,
    pub chunk_count: u32,
    pub original_total_bytes: f64,
    pub archive_total_bytes: f64,
    pub compression_ratio: f64,
    pub space_savings_percent: f64,
    pub elapsed_ms: f64,
}

/// Summary report returned after batch extraction.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct ExtractReport {
    pub extracted_count: u32,
    pub total_output_bytes: f64,
    pub elapsed_ms: f64,
}

/// Integrity verification report.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct VerifyReport {
    pub valid: bool,
    pub photo_count: u32,
    pub chunk_count: u32,
    pub verified_chunks: u32,
    pub verified_alpha_chunks: u32,
    pub verified_metadata_blob: bool,
}

/// Metadata for a single photo entry inside an `.imgz` archive.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct PhotoEntry {
    pub name: String,
    pub bucket_id: u32,
    pub chunk_id: u32,
    pub frame_index: u32,
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub original_size_bytes: f64,
    pub has_alpha: bool,
    pub has_exif: bool,
    pub has_icc: bool,
    pub mtime_unix_ms: Option<f64>,
}

/// Metadata for a homogeneous resolution + codec bucket.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct BucketInfo {
    pub id: u32,
    pub orig_width: u32,
    pub orig_height: u32,
    pub encoded_width: u32,
    pub encoded_height: u32,
    pub has_alpha: bool,
    pub chroma: String,
    pub codec: String,
    pub lossless: bool,
    pub bit_depth: u32,
}

/// Metadata for an independently decodable closed-GOP chunk.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct ChunkInfo {
    pub id: u32,
    pub bucket_id: u32,
    pub offset: f64,
    pub byte_len: f64,
    pub frame_count: u32,
    pub has_alpha_stream: bool,
}

/// High-level statistics for an opened `.imgz` archive.
#[napi(object)]
#[derive(Debug, Clone)]
pub struct ArchiveStats {
    pub version: u32,
    pub generator: String,
    pub preset: String,
    pub created_at_unix_ms: f64,
    pub photo_count: u32,
    pub bucket_count: u32,
    pub chunk_count: u32,
    pub original_total_bytes: f64,
    pub archive_total_bytes: f64,
    pub payload_bytes: f64,
    pub metadata_bytes: f64,
    pub index_bytes: f64,
    pub compression_ratio: f64,
    pub space_savings_percent: f64,
}

/// Raw decoded pixel buffer (`RGB8` or `RGBA8`).
#[napi(object)]
pub struct DecodedPixels {
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    pub pixels: Buffer,
}

// ============================================================================
// Conversion Helpers
// ============================================================================

fn map_err(e: imgzip_core::ImgzipError) -> Error {
    Error::from_reason(e.to_string())
}

fn to_core_pack_options(opts: Option<&PackOptions>) -> Result<(CorePackOptions, bool)> {
    let mut core = CorePackOptions::default();
    let mut recursive = true;

    if let Some(o) = opts {
        if let Some(ref p) = o.preset {
            core.preset = p.parse::<QualityPreset>().map_err(map_err)?;
        }
        if let Some(q) = o.quality {
            if q == 0 || q > 100 {
                return Err(Error::from_reason(format!(
                    "quality must be between 1 and 100, got {q}"
                )));
            }
            core.quality = Some(q as u8);
        }
        if let Some(s) = o.speed {
            if s > 10 {
                return Err(Error::from_reason(format!(
                    "speed must be between 0 and 10, got {s}"
                )));
            }
            core.speed = Some(s as u8);
        }
        if let Some(ref c) = o.chroma {
            core.chroma = Some(match c.trim().to_ascii_lowercase().as_str() {
                "yuv420" | "420" => ChromaMode::Yuv420,
                "yuv444" | "444" => ChromaMode::Yuv444,
                other => {
                    return Err(Error::from_reason(format!(
                        "unknown chroma '{other}', expected 'yuv420' or 'yuv444'"
                    )));
                }
            });
        }
        if let Some(gop) = o.gop_size {
            core.gop_size = gop;
        }
        if let Some(ss) = o.smart_sort {
            core.smart_sort = ss;
        }
        if let Some(pm) = o.preserve_metadata {
            core.preserve_metadata = pm;
        }
        if let Some(rec) = o.recursive {
            recursive = rec;
        }
        if let Some(t) = o.threads {
            core.threads = Some(t as usize);
        }
        if let Some(z) = o.zstd_level {
            core.zstd_level = z;
        }
    }

    core.validate().map_err(map_err)?;
    Ok((core, recursive))
}

fn to_core_extract_options(opts: Option<&ExtractOptions>) -> Result<CoreExtractOptions> {
    let mut core = CoreExtractOptions::default();
    if let Some(o) = opts {
        if let Some(ref fmt) = o.format {
            core.format = fmt.parse::<OutputImageFormat>().map_err(map_err)?;
        }
        if let Some(jq) = o.jpeg_quality {
            if jq == 0 || jq > 100 {
                return Err(Error::from_reason(format!(
                    "jpegQuality must be between 1 and 100, got {jq}"
                )));
            }
            core.jpeg_quality = jq as u8;
        }
        if let Some(pm) = o.preserve_metadata {
            core.preserve_metadata = pm;
        }
        if let Some(pmt) = o.preserve_mtime {
            core.preserve_mtime = pmt;
        }
        if let Some(ow) = o.overwrite {
            core.overwrite = ow;
        }
        if let Some(t) = o.threads {
            core.threads = Some(t as usize);
        }
    }
    core.validate().map_err(map_err)?;
    Ok(core)
}

fn from_core_pack_report(r: CorePackReport) -> PackReport {
    PackReport {
        photo_count: r.photo_count as u32,
        bucket_count: r.bucket_count as u32,
        chunk_count: r.chunk_count as u32,
        original_total_bytes: r.original_total_bytes as f64,
        archive_total_bytes: r.archive_total_bytes as f64,
        compression_ratio: r.compression_ratio,
        space_savings_percent: r.space_savings_percent,
        elapsed_ms: r.elapsed_ms as f64,
    }
}

fn from_core_extract_report(r: CoreExtractReport) -> ExtractReport {
    ExtractReport {
        extracted_count: r.extracted_count as u32,
        total_output_bytes: r.total_output_bytes as f64,
        elapsed_ms: r.elapsed_ms as f64,
    }
}

fn from_core_verify_report(r: CoreVerifyReport) -> VerifyReport {
    VerifyReport {
        valid: r.valid,
        photo_count: r.photo_count as u32,
        chunk_count: r.chunk_count as u32,
        verified_chunks: r.verified_chunks as u32,
        verified_alpha_chunks: r.verified_alpha_chunks as u32,
        verified_metadata_blob: r.verified_metadata_blob,
    }
}

fn from_core_entry(e: &CorePhotoEntry) -> PhotoEntry {
    PhotoEntry {
        name: e.name.clone(),
        bucket_id: e.bucket_id,
        chunk_id: e.chunk_id,
        frame_index: e.frame_index,
        width: e.orig_width,
        height: e.orig_height,
        format: e.orig_format.as_str().to_string(),
        original_size_bytes: e.orig_size_bytes as f64,
        has_alpha: e.has_alpha,
        has_exif: e.exif_blob_id.is_some(),
        has_icc: e.icc_blob_id.is_some(),
        mtime_unix_ms: e.mtime_unix_ms.map(|v| v as f64),
    }
}

fn from_core_bucket(b: &CoreBucketInfo) -> BucketInfo {
    BucketInfo {
        id: b.id,
        orig_width: b.orig_width,
        orig_height: b.orig_height,
        encoded_width: b.encoded_width,
        encoded_height: b.encoded_height,
        has_alpha: b.has_alpha,
        chroma: b.chroma.as_str().to_string(),
        codec: b.codec.as_str().to_string(),
        lossless: b.lossless,
        bit_depth: b.bit_depth as u32,
    }
}

fn from_core_chunk(c: &CoreChunkInfo) -> ChunkInfo {
    ChunkInfo {
        id: c.id,
        bucket_id: c.bucket_id,
        offset: c.offset as f64,
        byte_len: c.byte_len as f64,
        frame_count: c.frame_count,
        has_alpha_stream: c.alpha_offset.is_some(),
    }
}

fn from_core_stats(s: CoreArchiveStats) -> ArchiveStats {
    ArchiveStats {
        version: s.version as u32,
        generator: s.generator,
        preset: s.preset,
        created_at_unix_ms: s.created_at_unix_ms as f64,
        photo_count: s.photo_count as u32,
        bucket_count: s.bucket_count as u32,
        chunk_count: s.chunk_count as u32,
        original_total_bytes: s.original_total_bytes as f64,
        archive_total_bytes: s.archive_total_bytes as f64,
        payload_bytes: s.payload_bytes as f64,
        metadata_bytes: s.metadata_bytes as f64,
        index_bytes: s.index_bytes as f64,
        compression_ratio: s.compression_ratio,
        space_savings_percent: s.space_savings_percent,
    }
}

fn from_core_pixels(p: CoreDecodedPixels) -> DecodedPixels {
    DecodedPixels {
        width: p.width,
        height: p.height,
        has_alpha: p.has_alpha,
        pixels: Buffer::from(p.pixels),
    }
}

// ============================================================================
// Async Tasks (Non-blocking on libuv worker thread pool)
// ============================================================================

pub struct PackDirectoryTask {
    input_dir: PathBuf,
    output_archive: PathBuf,
    options: Option<PackOptions>,
}

#[napi]
impl Task for PackDirectoryTask {
    type Output = CorePackReport;
    type JsValue = PackReport;

    fn compute(&mut self) -> Result<Self::Output> {
        let (core_opts, recursive) = to_core_pack_options(self.options.as_ref())?;
        core_pack_directory(
            &self.input_dir,
            &self.output_archive,
            core_opts,
            recursive,
            None,
        )
        .map_err(map_err)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_core_pack_report(output))
    }
}

pub struct PackFilesTask {
    files: Vec<PackFileInput>,
    output_archive: PathBuf,
    options: Option<PackOptions>,
}

#[napi]
impl Task for PackFilesTask {
    type Output = CorePackReport;
    type JsValue = PackReport;

    fn compute(&mut self) -> Result<Self::Output> {
        let (core_opts, _) = to_core_pack_options(self.options.as_ref())?;
        let mut pairs = Vec::with_capacity(self.files.len());
        for f in &self.files {
            let path = PathBuf::from(&f.path);
            let name = match &f.name {
                Some(n) => n.clone(),
                None => path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string())
                    .ok_or_else(|| {
                        Error::from_reason(format!("invalid file name in path '{}'", f.path))
                    })?,
            };
            pairs.push((path, name));
        }
        core_pack_files(&pairs, &self.output_archive, core_opts, None).map_err(map_err)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_core_pack_report(output))
    }
}

pub struct PackBuffersTask {
    items: Vec<(String, Vec<u8>)>,
    options: Option<PackOptions>,
}

#[napi]
impl Task for PackBuffersTask {
    type Output = (Vec<u8>, CorePackReport);
    type JsValue = PackBufferResult;

    fn compute(&mut self) -> Result<Self::Output> {
        let (core_opts, _) = to_core_pack_options(self.options.as_ref())?;
        core_pack_buffers(&self.items, core_opts).map_err(map_err)
    }

    fn resolve(&mut self, _env: Env, (bytes, report): Self::Output) -> Result<Self::JsValue> {
        Ok(PackBufferResult {
            data: Buffer::from(bytes),
            report: from_core_pack_report(report),
        })
    }
}

pub struct UnpackArchiveTask {
    archive_path: PathBuf,
    output_dir: PathBuf,
    options: Option<ExtractOptions>,
}

#[napi]
impl Task for UnpackArchiveTask {
    type Output = CoreExtractReport;
    type JsValue = ExtractReport;

    fn compute(&mut self) -> Result<Self::Output> {
        let core_opts = to_core_extract_options(self.options.as_ref())?;
        let reader = CoreArchiveReader::open(&self.archive_path).map_err(map_err)?;
        reader
            .extract_all(&self.output_dir, &core_opts, None)
            .map_err(map_err)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_core_extract_report(output))
    }
}

pub struct VerifyPathTask {
    archive_path: PathBuf,
}

#[napi]
impl Task for VerifyPathTask {
    type Output = CoreVerifyReport;
    type JsValue = VerifyReport;

    fn compute(&mut self) -> Result<Self::Output> {
        let reader = CoreArchiveReader::open(&self.archive_path).map_err(map_err)?;
        reader.verify().map_err(map_err)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_core_verify_report(output))
    }
}

pub struct VerifyBufferTask {
    bytes: Vec<u8>,
}

#[napi]
impl Task for VerifyBufferTask {
    type Output = CoreVerifyReport;
    type JsValue = VerifyReport;

    fn compute(&mut self) -> Result<Self::Output> {
        let bytes = std::mem::take(&mut self.bytes);
        let reader = CoreArchiveReader::from_bytes(bytes).map_err(map_err)?;
        reader.verify().map_err(map_err)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_core_verify_report(output))
    }
}

// ============================================================================
// Top-Level Convenience Functions
// ============================================================================

/// Compress all supported photos in `inputDir` into an `.imgz` archive file asynchronously.
#[napi]
pub fn pack_directory(
    input_dir: String,
    output_archive: String,
    options: Option<PackOptions>,
) -> AsyncTask<PackDirectoryTask> {
    AsyncTask::new(PackDirectoryTask {
        input_dir: PathBuf::from(input_dir),
        output_archive: PathBuf::from(output_archive),
        options,
    })
}

/// Compress an explicit list of photo files into an `.imgz` archive file asynchronously.
#[napi]
pub fn pack_files(
    files: Vec<PackFileInput>,
    output_archive: String,
    options: Option<PackOptions>,
) -> AsyncTask<PackFilesTask> {
    AsyncTask::new(PackFilesTask {
        files,
        output_archive: PathBuf::from(output_archive),
        options,
    })
}

/// Compress in-memory image buffers directly into an in-memory `.imgz` Buffer asynchronously.
#[napi]
pub fn pack_buffers(
    items: Vec<BufferItem>,
    options: Option<PackOptions>,
) -> AsyncTask<PackBuffersTask> {
    let owned: Vec<(String, Vec<u8>)> = items
        .into_iter()
        .map(|it| (it.name, it.data.to_vec()))
        .collect();
    AsyncTask::new(PackBuffersTask {
        items: owned,
        options,
    })
}

/// Extract all photos from an `.imgz` archive file on disk to `outputDir` asynchronously.
#[napi]
pub fn unpack_archive(
    archive_path: String,
    output_dir: String,
    options: Option<ExtractOptions>,
) -> AsyncTask<UnpackArchiveTask> {
    AsyncTask::new(UnpackArchiveTask {
        archive_path: PathBuf::from(archive_path),
        output_dir: PathBuf::from(output_dir),
        options,
    })
}

/// Verify CRC32 integrity of an `.imgz` archive file on disk asynchronously.
#[napi]
pub fn verify_archive(archive_path: String) -> AsyncTask<VerifyPathTask> {
    AsyncTask::new(VerifyPathTask {
        archive_path: PathBuf::from(archive_path),
    })
}

/// Verify CRC32 integrity of an in-memory `.imgz` Buffer asynchronously.
#[napi]
pub fn verify_archive_buffer(archive_buffer: Buffer) -> AsyncTask<VerifyBufferTask> {
    AsyncTask::new(VerifyBufferTask {
        bytes: archive_buffer.to_vec(),
    })
}

// ============================================================================
// ArchiveWriter (Streaming / Incremental Builder)
// ============================================================================

enum WriterInner {
    File(CoreArchiveWriter<BufWriter<File>>),
    Memory(CoreArchiveWriter<Cursor<Vec<u8>>>),
}

pub struct WriterAddFileTask {
    inner: Arc<Mutex<Option<WriterInner>>>,
    file_path: PathBuf,
    entry_name: Option<String>,
}

#[napi]
impl Task for WriterAddFileTask {
    type Output = ();
    type JsValue = ();

    fn compute(&mut self) -> Result<Self::Output> {
        let entry_name = match &self.entry_name {
            Some(n) => n.clone(),
            None => self
                .file_path
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
                .ok_or_else(|| {
                    Error::from_reason(format!(
                        "invalid file name in path '{}'",
                        self.file_path.display()
                    ))
                })?,
        };
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| Error::from_reason("writer lock poisoned"))?;
        let writer = guard
            .as_mut()
            .ok_or_else(|| Error::from_reason("archive writer has already been finished"))?;
        match writer {
            WriterInner::File(w) => w.add_file(&self.file_path, &entry_name).map_err(map_err),
            WriterInner::Memory(w) => w.add_file(&self.file_path, &entry_name).map_err(map_err),
        }
    }

    fn resolve(&mut self, _env: Env, _output: Self::Output) -> Result<Self::JsValue> {
        Ok(())
    }
}

pub struct WriterAddBufferTask {
    inner: Arc<Mutex<Option<WriterInner>>>,
    entry_name: String,
    bytes: Vec<u8>,
    mtime_unix_ms: Option<i64>,
}

#[napi]
impl Task for WriterAddBufferTask {
    type Output = ();
    type JsValue = ();

    fn compute(&mut self) -> Result<Self::Output> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| Error::from_reason("writer lock poisoned"))?;
        let writer = guard
            .as_mut()
            .ok_or_else(|| Error::from_reason("archive writer has already been finished"))?;
        match writer {
            WriterInner::File(w) => w
                .add_bytes(&self.entry_name, &self.bytes, self.mtime_unix_ms)
                .map_err(map_err),
            WriterInner::Memory(w) => w
                .add_bytes(&self.entry_name, &self.bytes, self.mtime_unix_ms)
                .map_err(map_err),
        }
    }

    fn resolve(&mut self, _env: Env, _output: Self::Output) -> Result<Self::JsValue> {
        Ok(())
    }
}

pub struct WriterAddRawPixelsTask {
    inner: Arc<Mutex<Option<WriterInner>>>,
    entry_name: String,
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    has_alpha: bool,
    format_str: Option<String>,
    exif: Option<Vec<u8>>,
    icc: Option<Vec<u8>>,
    mtime_unix_ms: Option<i64>,
}

#[napi]
impl Task for WriterAddRawPixelsTask {
    type Output = ();
    type JsValue = ();

    fn compute(&mut self) -> Result<Self::Output> {
        let format = match self.format_str.as_deref() {
            None => ImageFormatKind::Png,
            Some(s) => ImageFormatKind::from_extension(s).ok_or_else(|| {
                Error::from_reason(format!(
                    "unsupported image format '{s}', expected jpeg, png, webp, bmp, or tiff"
                ))
            })?,
        };
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| Error::from_reason("writer lock poisoned"))?;
        let writer = guard
            .as_mut()
            .ok_or_else(|| Error::from_reason("archive writer has already been finished"))?;
        let pixels = std::mem::take(&mut self.pixels);
        let exif = self.exif.take();
        let icc = self.icc.take();
        match writer {
            WriterInner::File(w) => w
                .add_raw_pixels(
                    &self.entry_name,
                    pixels,
                    self.width,
                    self.height,
                    self.has_alpha,
                    format,
                    exif,
                    icc,
                    self.mtime_unix_ms,
                )
                .map_err(map_err),
            WriterInner::Memory(w) => w
                .add_raw_pixels(
                    &self.entry_name,
                    pixels,
                    self.width,
                    self.height,
                    self.has_alpha,
                    format,
                    exif,
                    icc,
                    self.mtime_unix_ms,
                )
                .map_err(map_err),
        }
    }

    fn resolve(&mut self, _env: Env, _output: Self::Output) -> Result<Self::JsValue> {
        Ok(())
    }
}

pub struct WriterFinishTask {
    inner: Arc<Mutex<Option<WriterInner>>>,
}

#[napi]
impl Task for WriterFinishTask {
    type Output = CorePackReport;
    type JsValue = PackReport;

    fn compute(&mut self) -> Result<Self::Output> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| Error::from_reason("writer lock poisoned"))?;
        let writer = guard
            .take()
            .ok_or_else(|| Error::from_reason("archive writer has already been finished"))?;
        match writer {
            WriterInner::File(mut w) => w.finish().map_err(map_err),
            WriterInner::Memory(mut w) => w.finish().map_err(map_err),
        }
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_core_pack_report(output))
    }
}

pub struct WriterFinishToBufferTask {
    inner: Arc<Mutex<Option<WriterInner>>>,
}

#[napi]
impl Task for WriterFinishToBufferTask {
    type Output = (Vec<u8>, CorePackReport);
    type JsValue = PackBufferResult;

    fn compute(&mut self) -> Result<Self::Output> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| Error::from_reason("writer lock poisoned"))?;
        let writer = guard
            .take()
            .ok_or_else(|| Error::from_reason("archive writer has already been finished"))?;
        match writer {
            WriterInner::Memory(w) => w.finish_into_bytes().map_err(map_err),
            WriterInner::File(_) => Err(Error::from_reason(
                "finishToBuffer() is only valid for ArchiveWriter.inMemory(); use finish() for file writers",
            )),
        }
    }

    fn resolve(&mut self, _env: Env, (bytes, report): Self::Output) -> Result<Self::JsValue> {
        Ok(PackBufferResult {
            data: Buffer::from(bytes),
            report: from_core_pack_report(report),
        })
    }
}

/// Incremental, streaming `.imgz` archive builder (file-backed or in-memory).
#[napi]
pub struct ArchiveWriter {
    inner: Arc<Mutex<Option<WriterInner>>>,
}

#[napi]
impl ArchiveWriter {
    /// Create a new file-backed `.imgz` archive writer on disk.
    #[napi(factory)]
    pub fn create(output_path: String, options: Option<PackOptions>) -> Result<Self> {
        let (core_opts, _) = to_core_pack_options(options.as_ref())?;
        let writer = CoreArchiveWriter::create(output_path, core_opts).map_err(map_err)?;
        Ok(Self {
            inner: Arc::new(Mutex::new(Some(WriterInner::File(writer)))),
        })
    }

    /// Create a new in-memory `.imgz` archive writer. Call `finishToBuffer()` to retrieve bytes.
    #[napi(factory)]
    pub fn in_memory(options: Option<PackOptions>) -> Result<Self> {
        let (core_opts, _) = to_core_pack_options(options.as_ref())?;
        let writer = CoreArchiveWriter::in_memory(core_opts).map_err(map_err)?;
        Ok(Self {
            inner: Arc::new(Mutex::new(Some(WriterInner::Memory(writer)))),
        })
    }

    /// Add an image file from disk asynchronously.
    #[napi]
    pub fn add_file(
        &self,
        file_path: String,
        entry_name: Option<String>,
    ) -> AsyncTask<WriterAddFileTask> {
        AsyncTask::new(WriterAddFileTask {
            inner: Arc::clone(&self.inner),
            file_path: PathBuf::from(file_path),
            entry_name,
        })
    }

    /// Add an encoded image Buffer (JPEG/PNG/WebP/BMP/TIFF) asynchronously.
    #[napi]
    pub fn add_buffer(
        &self,
        entry_name: String,
        data: Buffer,
        mtime_unix_ms: Option<i64>,
    ) -> AsyncTask<WriterAddBufferTask> {
        AsyncTask::new(WriterAddBufferTask {
            inner: Arc::clone(&self.inner),
            entry_name,
            bytes: data.to_vec(),
            mtime_unix_ms,
        })
    }

    /// Add raw RGB8 or RGBA8 pixels directly asynchronously.
    #[napi]
    pub fn add_raw_pixels(
        &self,
        entry_name: String,
        pixels: Buffer,
        width: u32,
        height: u32,
        options: Option<RawPixelOptions>,
    ) -> AsyncTask<WriterAddRawPixelsTask> {
        let opts = options.unwrap_or_default();
        AsyncTask::new(WriterAddRawPixelsTask {
            inner: Arc::clone(&self.inner),
            entry_name,
            pixels: pixels.to_vec(),
            width,
            height,
            has_alpha: opts.has_alpha.unwrap_or(false),
            format_str: opts.format,
            exif: opts.exif.map(|b| b.to_vec()),
            icc: opts.icc.map(|b| b.to_vec()),
            mtime_unix_ms: opts.mtime_unix_ms,
        })
    }

    /// Finalize a file-backed archive writer and flush all remaining chunks to disk.
    #[napi]
    pub fn finish(&self) -> AsyncTask<WriterFinishTask> {
        AsyncTask::new(WriterFinishTask {
            inner: Arc::clone(&self.inner),
        })
    }

    /// Finalize an in-memory archive writer and return `{ data: Buffer, report }`.
    #[napi]
    pub fn finish_to_buffer(&self) -> AsyncTask<WriterFinishToBufferTask> {
        AsyncTask::new(WriterFinishToBufferTask {
            inner: Arc::clone(&self.inner),
        })
    }
}

// ============================================================================
// ArchiveReader (Random-Access Reader)
// ============================================================================

pub struct ReaderOpenTask {
    path: PathBuf,
}

#[napi]
impl Task for ReaderOpenTask {
    type Output = Arc<CoreArchiveReader>;
    type JsValue = ArchiveReader;

    fn compute(&mut self) -> Result<Self::Output> {
        let reader = CoreArchiveReader::open(&self.path).map_err(map_err)?;
        Ok(Arc::new(reader))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(ArchiveReader { inner: output })
    }
}

pub struct ReaderVerifyTask {
    inner: Arc<CoreArchiveReader>,
}

#[napi]
impl Task for ReaderVerifyTask {
    type Output = CoreVerifyReport;
    type JsValue = VerifyReport;

    fn compute(&mut self) -> Result<Self::Output> {
        self.inner.verify().map_err(map_err)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_core_verify_report(output))
    }
}

pub struct ReaderExtractBufferTask {
    inner: Arc<CoreArchiveReader>,
    name: String,
    options: Option<ExtractOptions>,
}

#[napi]
impl Task for ReaderExtractBufferTask {
    type Output = Vec<u8>;
    type JsValue = Buffer;

    fn compute(&mut self) -> Result<Self::Output> {
        let core_opts = to_core_extract_options(self.options.as_ref())?;
        self.inner
            .extract_entry_bytes(&self.name, &core_opts)
            .map_err(map_err)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(Buffer::from(output))
    }
}

pub struct ReaderExtractPixelsTask {
    inner: Arc<CoreArchiveReader>,
    name: String,
}

#[napi]
impl Task for ReaderExtractPixelsTask {
    type Output = CoreDecodedPixels;
    type JsValue = DecodedPixels;

    fn compute(&mut self) -> Result<Self::Output> {
        self.inner.extract_pixels(&self.name).map_err(map_err)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_core_pixels(output))
    }
}

pub struct ReaderExtractToFileTask {
    inner: Arc<CoreArchiveReader>,
    name: String,
    output_path: PathBuf,
    options: Option<ExtractOptions>,
}

#[napi]
impl Task for ReaderExtractToFileTask {
    type Output = usize;
    type JsValue = f64;

    fn compute(&mut self) -> Result<Self::Output> {
        let core_opts = to_core_extract_options(self.options.as_ref())?;
        self.inner
            .extract_entry_to_file(&self.name, &self.output_path, &core_opts)
            .map_err(map_err)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output as f64)
    }
}

pub struct ReaderExtractAllTask {
    inner: Arc<CoreArchiveReader>,
    output_dir: PathBuf,
    options: Option<ExtractOptions>,
}

#[napi]
impl Task for ReaderExtractAllTask {
    type Output = CoreExtractReport;
    type JsValue = ExtractReport;

    fn compute(&mut self) -> Result<Self::Output> {
        let core_opts = to_core_extract_options(self.options.as_ref())?;
        self.inner
            .extract_all(&self.output_dir, &core_opts, None)
            .map_err(map_err)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_core_extract_report(output))
    }
}

/// Random-access reader for `.imgz` archives (supports files on disk and in-memory Buffers).
#[napi]
pub struct ArchiveReader {
    inner: Arc<CoreArchiveReader>,
}

#[napi]
impl ArchiveReader {
    /// Open an `.imgz` archive file on disk asynchronously.
    #[napi]
    pub fn open(archive_path: String) -> AsyncTask<ReaderOpenTask> {
        AsyncTask::new(ReaderOpenTask {
            path: PathBuf::from(archive_path),
        })
    }

    /// Open an `.imgz` archive file on disk synchronously.
    #[napi(factory)]
    pub fn open_sync(archive_path: String) -> Result<Self> {
        let reader = CoreArchiveReader::open(archive_path).map_err(map_err)?;
        Ok(Self {
            inner: Arc::new(reader),
        })
    }

    /// Open an `.imgz` archive directly from an in-memory Buffer.
    #[napi(factory)]
    pub fn from_buffer(buffer: Buffer) -> Result<Self> {
        let reader = CoreArchiveReader::from_bytes(buffer.to_vec()).map_err(map_err)?;
        Ok(Self {
            inner: Arc::new(reader),
        })
    }

    /// List all photo entries in the archive without decoding video frames.
    #[napi]
    pub fn list(&self) -> Vec<PhotoEntry> {
        self.inner.entries().iter().map(from_core_entry).collect()
    }

    /// Return all resolution/codec buckets stored in the archive.
    #[napi]
    pub fn buckets(&self) -> Vec<BucketInfo> {
        self.inner.buckets().iter().map(from_core_bucket).collect()
    }

    /// Return all independently decodable GOP chunks stored in the archive.
    #[napi]
    pub fn chunks(&self) -> Vec<ChunkInfo> {
        self.inner.chunks().iter().map(from_core_chunk).collect()
    }

    /// Return archive-level size and compression statistics.
    #[napi]
    pub fn stats(&self) -> ArchiveStats {
        from_core_stats(self.inner.stats())
    }

    /// Look up a single photo entry by name (`\` is automatically normalized to `/`).
    #[napi]
    pub fn get_entry(&self, name: String) -> Option<PhotoEntry> {
        self.inner.get_entry(&name).map(from_core_entry)
    }

    /// Check whether a photo entry exists in the archive.
    #[napi]
    pub fn has(&self, name: String) -> bool {
        self.inner.get_entry(&name).is_some()
    }

    /// Retrieve raw EXIF bytes for a photo entry, or `null` if none was stored.
    #[napi]
    pub fn get_exif(&self, name: String) -> Result<Option<Buffer>> {
        self.inner
            .get_exif(&name)
            .map(|opt| opt.map(Buffer::from))
            .map_err(map_err)
    }

    /// Retrieve raw ICC color profile bytes for a photo entry, or `null` if none was stored.
    #[napi]
    pub fn get_icc(&self, name: String) -> Result<Option<Buffer>> {
        self.inner
            .get_icc(&name)
            .map(|opt| opt.map(Buffer::from))
            .map_err(map_err)
    }

    /// Verify CRC32 checksums across all chunks, alpha streams, and metadata asynchronously.
    #[napi]
    pub fn verify(&self) -> AsyncTask<ReaderVerifyTask> {
        AsyncTask::new(ReaderVerifyTask {
            inner: Arc::clone(&self.inner),
        })
    }

    /// Verify CRC32 checksums synchronously.
    #[napi]
    pub fn verify_sync(&self) -> Result<VerifyReport> {
        self.inner
            .verify()
            .map(from_core_verify_report)
            .map_err(map_err)
    }

    /// Extract a single photo as an encoded image Buffer (with EXIF/ICC restored) asynchronously.
    #[napi]
    pub fn extract_buffer(
        &self,
        name: String,
        options: Option<ExtractOptions>,
    ) -> AsyncTask<ReaderExtractBufferTask> {
        AsyncTask::new(ReaderExtractBufferTask {
            inner: Arc::clone(&self.inner),
            name,
            options,
        })
    }

    /// Extract a single photo as an encoded image Buffer synchronously.
    #[napi]
    pub fn extract_buffer_sync(
        &self,
        name: String,
        options: Option<ExtractOptions>,
    ) -> Result<Buffer> {
        let core_opts = to_core_extract_options(options.as_ref())?;
        self.inner
            .extract_entry_bytes(&name, &core_opts)
            .map(Buffer::from)
            .map_err(map_err)
    }

    /// Decode a single photo to raw RGB8/RGBA8 pixels asynchronously.
    #[napi]
    pub fn extract_pixels(&self, name: String) -> AsyncTask<ReaderExtractPixelsTask> {
        AsyncTask::new(ReaderExtractPixelsTask {
            inner: Arc::clone(&self.inner),
            name,
        })
    }

    /// Decode a single photo to raw RGB8/RGBA8 pixels synchronously.
    #[napi]
    pub fn extract_pixels_sync(&self, name: String) -> Result<DecodedPixels> {
        self.inner
            .extract_pixels(&name)
            .map(from_core_pixels)
            .map_err(map_err)
    }

    /// Extract a single photo directly to a destination file on disk asynchronously.
    #[napi]
    pub fn extract_to_file(
        &self,
        name: String,
        output_path: String,
        options: Option<ExtractOptions>,
    ) -> AsyncTask<ReaderExtractToFileTask> {
        AsyncTask::new(ReaderExtractToFileTask {
            inner: Arc::clone(&self.inner),
            name,
            output_path: PathBuf::from(output_path),
            options,
        })
    }

    /// Extract all photos in the archive to `outputDir` in parallel asynchronously.
    #[napi]
    pub fn extract_all(
        &self,
        output_dir: String,
        options: Option<ExtractOptions>,
    ) -> AsyncTask<ReaderExtractAllTask> {
        AsyncTask::new(ReaderExtractAllTask {
            inner: Arc::clone(&self.inner),
            output_dir: PathBuf::from(output_dir),
            options,
        })
    }
}
