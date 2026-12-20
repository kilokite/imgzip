use crate::error::{ImgzipError, Result};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

pub const HEADER_MAGIC: [u8; 8] = *b"IMGZARCH";
pub const TRAILER_MAGIC: [u8; 4] = *b"IMGZ";
pub const FORMAT_VERSION: u16 = 1;
pub const HEADER_LEN: usize = 16;
pub const TRAILER_LEN: usize = 24;

/// Supported image container formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormatKind {
    Jpeg,
    Png,
    Webp,
    Bmp,
    Tiff,
}

impl ImageFormatKind {
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "jpg" | "jpeg" | "jpe" => Some(Self::Jpeg),
            "png" => Some(Self::Png),
            "webp" => Some(Self::Webp),
            "bmp" => Some(Self::Bmp),
            "tif" | "tiff" => Some(Self::Tiff),
            _ => None,
        }
    }

    pub fn from_image_format(fmt: image::ImageFormat) -> Option<Self> {
        match fmt {
            image::ImageFormat::Jpeg => Some(Self::Jpeg),
            image::ImageFormat::Png => Some(Self::Png),
            image::ImageFormat::WebP => Some(Self::Webp),
            image::ImageFormat::Bmp => Some(Self::Bmp),
            image::ImageFormat::Tiff => Some(Self::Tiff),
            _ => None,
        }
    }

    pub fn to_image_format(self) -> image::ImageFormat {
        match self {
            Self::Jpeg => image::ImageFormat::Jpeg,
            Self::Png => image::ImageFormat::Png,
            Self::Webp => image::ImageFormat::WebP,
            Self::Bmp => image::ImageFormat::Bmp,
            Self::Tiff => image::ImageFormat::Tiff,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Jpeg => "jpeg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
            Self::Bmp => "image/bmp",
            Self::Tiff => "image/tiff",
        }
    }
}

/// Chroma subsampling / color storage mode for a bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChromaMode {
    Yuv420,
    Yuv444,
    Rgb,
}

impl ChromaMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Yuv420 => "yuv420",
            Self::Yuv444 => "yuv444",
            Self::Rgb => "rgb",
        }
    }
}

/// Codec used to compress a bucket's chunk payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CodecKind {
    Av1,
    LosslessDeltaZstd,
}

impl CodecKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Av1 => "av1",
            Self::LosslessDeltaZstd => "lossless-delta-zstd",
        }
    }
}

/// Metadata for a homogeneous resolution + alpha + codec bucket.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BucketInfo {
    pub id: u32,
    pub orig_width: u32,
    pub orig_height: u32,
    pub encoded_width: u32,
    pub encoded_height: u32,
    pub has_alpha: bool,
    pub chroma: ChromaMode,
    pub codec: CodecKind,
    pub lossless: bool,
    pub bit_depth: u8,
}

/// Metadata for one independently decodable Closed-GOP chunk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkInfo {
    pub id: u32,
    pub bucket_id: u32,
    pub offset: u64,
    pub byte_len: u64,
    pub crc32: u32,
    pub frame_count: u32,
    #[serde(default)]
    pub alpha_offset: Option<u64>,
    #[serde(default)]
    pub alpha_byte_len: Option<u64>,
    #[serde(default)]
    pub alpha_crc32: Option<u32>,
}

/// Location of a deduplicated raw metadata slice (EXIF or ICC) inside the uncompressed MetaBlob.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MetaBlobSlice {
    pub offset: u64,
    pub len: u32,
}

/// Header describing the Zstd-compressed deduplicated metadata blob.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetaBlobHeader {
    pub offset: u64,
    pub compressed_len: u64,
    pub uncompressed_len: u64,
    pub crc32: u32,
    pub slices: Vec<MetaBlobSlice>,
}

/// Metadata for a single photo entry stored inside an `.imgz` archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoEntry {
    pub name: String,
    pub bucket_id: u32,
    pub chunk_id: u32,
    pub frame_index: u32,
    pub orig_width: u32,
    pub orig_height: u32,
    pub orig_format: ImageFormatKind,
    pub orig_size_bytes: u64,
    pub has_alpha: bool,
    #[serde(default)]
    pub exif_blob_id: Option<u32>,
    #[serde(default)]
    pub icc_blob_id: Option<u32>,
    #[serde(default)]
    pub mtime_unix_ms: Option<i64>,
}

/// Full footer index stored at the end of an `.imgz` archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveIndex {
    pub version: u16,
    pub created_at_unix_ms: u64,
    pub generator: String,
    pub preset: String,
    pub buckets: Vec<BucketInfo>,
    pub chunks: Vec<ChunkInfo>,
    #[serde(default)]
    pub meta_blob: Option<MetaBlobHeader>,
    pub entries: Vec<PhotoEntry>,
}

/// High-level archive statistics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveStats {
    pub version: u16,
    pub generator: String,
    pub preset: String,
    pub created_at_unix_ms: u64,
    pub photo_count: usize,
    pub bucket_count: usize,
    pub chunk_count: usize,
    pub original_total_bytes: u64,
    pub archive_total_bytes: u64,
    pub payload_bytes: u64,
    pub metadata_bytes: u64,
    pub index_bytes: u64,
    /// `archive_total_bytes / original_total_bytes` (e.g., 0.15 means 15% of original size).
    pub compression_ratio: f64,
    /// Space savings percentage (e.g., 85.0 means 85% smaller than original).
    pub space_savings_percent: f64,
}

/// Summary returned after packing an archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackReport {
    pub photo_count: usize,
    pub bucket_count: usize,
    pub chunk_count: usize,
    pub original_total_bytes: u64,
    pub archive_total_bytes: u64,
    pub compression_ratio: f64,
    pub space_savings_percent: f64,
    pub elapsed_ms: u64,
}

/// Summary returned after batch extracting an archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractReport {
    pub extracted_count: usize,
    pub total_output_bytes: u64,
    pub elapsed_ms: u64,
}

/// Summary returned by `ArchiveReader::verify`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyReport {
    pub valid: bool,
    pub photo_count: usize,
    pub chunk_count: usize,
    pub verified_chunks: usize,
    pub verified_alpha_chunks: usize,
    pub verified_metadata_blob: bool,
}

/// Parsed 16-byte archive header.
#[derive(Debug, Clone, Copy)]
pub struct FileHeader {
    pub version: u16,
    pub flags: u16,
}

/// Parsed 24-byte archive trailer.
#[derive(Debug, Clone, Copy)]
pub struct FileTrailer {
    pub footer_offset: u64,
    pub footer_len: u64,
    pub footer_crc32: u32,
}

pub fn write_header<W: Write>(mut writer: W) -> Result<()> {
    let mut buf = [0u8; HEADER_LEN];
    buf[0..8].copy_from_slice(&HEADER_MAGIC);
    buf[8..10].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
    buf[10..12].copy_from_slice(&0u16.to_le_bytes());
    buf[12..16].copy_from_slice(&0u32.to_le_bytes());
    writer.write_all(&buf)?;
    Ok(())
}

pub fn read_header<R: Read>(mut reader: R) -> Result<FileHeader> {
    let mut buf = [0u8; HEADER_LEN];
    reader
        .read_exact(&mut buf)
        .map_err(|_| ImgzipError::InvalidHeader)?;
    if buf[0..8] != HEADER_MAGIC {
        return Err(ImgzipError::InvalidHeader);
    }
    let version = u16::from_le_bytes([buf[8], buf[9]]);
    if version != FORMAT_VERSION {
        return Err(ImgzipError::UnsupportedVersion(version));
    }
    let flags = u16::from_le_bytes([buf[10], buf[11]]);
    Ok(FileHeader { version, flags })
}

pub fn write_trailer<W: Write>(mut writer: W, trailer: FileTrailer) -> Result<()> {
    let mut buf = [0u8; TRAILER_LEN];
    buf[0..8].copy_from_slice(&trailer.footer_offset.to_le_bytes());
    buf[8..16].copy_from_slice(&trailer.footer_len.to_le_bytes());
    buf[16..20].copy_from_slice(&trailer.footer_crc32.to_le_bytes());
    buf[20..24].copy_from_slice(&TRAILER_MAGIC);
    writer.write_all(&buf)?;
    Ok(())
}

pub fn parse_trailer(buf: &[u8; TRAILER_LEN]) -> Result<FileTrailer> {
    if buf[20..24] != TRAILER_MAGIC {
        return Err(ImgzipError::InvalidTrailer);
    }
    Ok(FileTrailer {
        footer_offset: u64::from_le_bytes(buf[0..8].try_into().unwrap()),
        footer_len: u64::from_le_bytes(buf[8..16].try_into().unwrap()),
        footer_crc32: u32::from_le_bytes(buf[16..20].try_into().unwrap()),
    })
}

pub fn encode_footer(index: &ArchiveIndex, zstd_level: i32) -> Result<(Vec<u8>, u32)> {
    let msgpack = rmp_serde::to_vec_named(index).map_err(|e| {
        ImgzipError::Serialization(format!("failed to serialize footer index: {e}"))
    })?;
    let compressed = zstd::bulk::compress(&msgpack, zstd_level)
        .map_err(|e| ImgzipError::Serialization(format!("failed to compress footer index: {e}")))?;
    let crc = crc32fast::hash(&compressed);
    Ok((compressed, crc))
}

pub fn decode_footer(compressed: &[u8], expected_crc: u32) -> Result<ArchiveIndex> {
    let actual_crc = crc32fast::hash(compressed);
    if actual_crc != expected_crc {
        return Err(ImgzipError::ChecksumMismatch {
            context: "footer index".to_string(),
            expected: expected_crc,
            actual: actual_crc,
        });
    }
    let raw = zstd::stream::decode_all(compressed).map_err(|e| {
        ImgzipError::CorruptedArchive(format!("failed to decompress footer index: {e}"))
    })?;
    let index: ArchiveIndex = rmp_serde::from_slice(&raw).map_err(|e| {
        ImgzipError::CorruptedArchive(format!("failed to deserialize footer index: {e}"))
    })?;
    if index.version != FORMAT_VERSION {
        return Err(ImgzipError::UnsupportedVersion(index.version));
    }
    Ok(index)
}

/// Validate and normalize an archive entry path to a safe relative POSIX path.
///
/// Rejects absolute paths, Windows drive prefixes, `..`, `.`, empty segments, and control chars.
pub fn sanitize_entry_name(raw: &str) -> Result<String> {
    if raw.is_empty() || raw.bytes().any(|b| b == 0 || b < 0x20) {
        return Err(ImgzipError::InvalidPath(raw.to_string()));
    }

    let replaced = raw.replace('\\', "/");
    let trimmed = replaced.strip_prefix("./").unwrap_or(&replaced);

    if trimmed.is_empty() || trimmed.starts_with('/') {
        return Err(ImgzipError::InvalidPath(raw.to_string()));
    }

    let mut parts = Vec::new();
    for (idx, seg) in trimmed.split('/').enumerate() {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(ImgzipError::InvalidPath(raw.to_string()));
        }
        // Reject Windows drive letters like "C:" or UNC prefixes
        if idx == 0 && seg.contains(':') {
            return Err(ImgzipError::InvalidPath(raw.to_string()));
        }
        parts.push(seg);
    }

    if parts.is_empty() {
        return Err(ImgzipError::InvalidPath(raw.to_string()));
    }

    Ok(parts.join("/"))
}

pub fn unix_time_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_accepts_valid_relative_paths() {
        assert_eq!(sanitize_entry_name("IMG_0001.jpg").unwrap(), "IMG_0001.jpg");
        assert_eq!(
            sanitize_entry_name("day1\\sub\\frame_01.png").unwrap(),
            "day1/sub/frame_01.png"
        );
        assert_eq!(
            sanitize_entry_name("./burst/001.webp").unwrap(),
            "burst/001.webp"
        );
    }

    #[test]
    fn sanitize_rejects_traversal_and_absolute_paths() {
        assert!(sanitize_entry_name("").is_err());
        assert!(sanitize_entry_name("/etc/passwd").is_err());
        assert!(sanitize_entry_name("C:\\Windows\\a.jpg").is_err());
        assert!(sanitize_entry_name("../evil.jpg").is_err());
        assert!(sanitize_entry_name("a/../../evil.jpg").is_err());
        assert!(sanitize_entry_name("a//b.jpg").is_err());
        assert!(sanitize_entry_name("a/./b.jpg").is_err());
        assert!(sanitize_entry_name("a\0b.jpg").is_err());
    }
}
