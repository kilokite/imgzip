use crate::error::{ImgzipError, Result};
use crate::format::{ImageFormatKind, MetaBlobHeader, MetaBlobSlice};
use img_parts::{jpeg::Jpeg, png::Png, webp::WebP, Bytes, ImageEXIF, ImageICC};
use std::collections::HashMap;

/// Raw metadata extracted losslessly from an input image container.
#[derive(Debug, Clone, Default)]
pub struct ExtractedMetadata {
    pub exif: Option<Vec<u8>>,
    pub icc: Option<Vec<u8>>,
}

/// Extract raw EXIF and ICC profile bytes without decoding pixels.
///
/// Any malformed container metadata is safely ignored rather than failing the whole batch.
pub fn extract_metadata(bytes: &[u8], format: ImageFormatKind) -> ExtractedMetadata {
    match format {
        ImageFormatKind::Jpeg => {
            if let Ok(jpeg) = Jpeg::from_bytes(Bytes::copy_from_slice(bytes)) {
                return ExtractedMetadata {
                    exif: jpeg.exif().map(|b| b.to_vec()),
                    icc: jpeg.icc_profile().map(|b| b.to_vec()),
                };
            }
        }
        ImageFormatKind::Png => {
            if let Ok(png) = Png::from_bytes(Bytes::copy_from_slice(bytes)) {
                return ExtractedMetadata {
                    exif: png.exif().map(|b| b.to_vec()),
                    icc: png.icc_profile().map(|b| b.to_vec()),
                };
            }
        }
        ImageFormatKind::Webp => {
            if let Ok(webp) = WebP::from_bytes(Bytes::copy_from_slice(bytes)) {
                return ExtractedMetadata {
                    exif: webp.exif().map(|b| b.to_vec()),
                    icc: webp.icc_profile().map(|b| b.to_vec()),
                };
            }
        }
        ImageFormatKind::Bmp | ImageFormatKind::Tiff => {}
    }
    ExtractedMetadata::default()
}

/// Re-inject raw EXIF and ICC profile bytes into an encoded image container.
pub fn inject_metadata(
    encoded: Vec<u8>,
    format: ImageFormatKind,
    exif: Option<&[u8]>,
    icc: Option<&[u8]>,
) -> Vec<u8> {
    if exif.is_none() && icc.is_none() {
        return encoded;
    }

    match format {
        ImageFormatKind::Jpeg => {
            if let Ok(mut jpeg) = Jpeg::from_bytes(Bytes::from(encoded.clone())) {
                if let Some(exif_bytes) = exif {
                    jpeg.set_exif(Some(Bytes::copy_from_slice(exif_bytes)));
                }
                if let Some(icc_bytes) = icc {
                    jpeg.set_icc_profile(Some(Bytes::copy_from_slice(icc_bytes)));
                }
                let mut out = Vec::with_capacity(
                    encoded.len()
                        + exif.map_or(0, |b| b.len() + 16)
                        + icc.map_or(0, |b| b.len() + 32),
                );
                if jpeg.encoder().write_to(&mut out).is_ok() {
                    return out;
                }
            }
        }
        ImageFormatKind::Png => {
            if let Ok(mut png) = Png::from_bytes(Bytes::from(encoded.clone())) {
                if let Some(exif_bytes) = exif {
                    png.set_exif(Some(Bytes::copy_from_slice(exif_bytes)));
                }
                if let Some(icc_bytes) = icc {
                    png.set_icc_profile(Some(Bytes::copy_from_slice(icc_bytes)));
                }
                let mut out = Vec::with_capacity(
                    encoded.len()
                        + exif.map_or(0, |b| b.len() + 16)
                        + icc.map_or(0, |b| b.len() + 32),
                );
                if png.encoder().write_to(&mut out).is_ok() {
                    return out;
                }
            }
        }
        ImageFormatKind::Webp => {
            if let Ok(mut webp) = WebP::from_bytes(Bytes::from(encoded.clone())) {
                if let Some(exif_bytes) = exif {
                    webp.set_exif(Some(Bytes::copy_from_slice(exif_bytes)));
                }
                if let Some(icc_bytes) = icc {
                    webp.set_icc_profile(Some(Bytes::copy_from_slice(icc_bytes)));
                }
                let mut out = Vec::with_capacity(
                    encoded.len()
                        + exif.map_or(0, |b| b.len() + 16)
                        + icc.map_or(0, |b| b.len() + 32),
                );
                if webp.encoder().write_to(&mut out).is_ok() {
                    return out;
                }
            }
        }
        ImageFormatKind::Bmp | ImageFormatKind::Tiff => {}
    }

    encoded
}

/// Content-addressed deduplicating store for raw EXIF and ICC blobs.
///
/// Continuous photos from the same camera usually share identical ICC profiles;
/// deduplicating via BLAKE3 avoids storing thousands of redundant copies.
#[derive(Debug, Default)]
pub struct MetaBlobBuilder {
    hash_to_id: HashMap<[u8; 32], u32>,
    slices: Vec<MetaBlobSlice>,
    buffer: Vec<u8>,
}

impl MetaBlobBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert a metadata byte slice and return its deduplicated blob ID.
    pub fn intern(&mut self, data: &[u8]) -> u32 {
        let hash = *blake3::hash(data).as_bytes();
        if let Some(&id) = self.hash_to_id.get(&hash) {
            return id;
        }
        let id = self.slices.len() as u32;
        let offset = self.buffer.len() as u64;
        let len = data.len() as u32;
        self.buffer.extend_from_slice(data);
        self.slices.push(MetaBlobSlice { offset, len });
        self.hash_to_id.insert(hash, id);
        id
    }

    pub fn is_empty(&self) -> bool {
        self.slices.is_empty()
    }

    /// Compress the accumulated metadata buffer with Zstd and return `(compressed_bytes, header)`.
    pub fn finish(
        self,
        write_offset: u64,
        zstd_level: i32,
    ) -> Result<Option<(Vec<u8>, MetaBlobHeader)>> {
        if self.slices.is_empty() {
            return Ok(None);
        }
        let uncompressed_len = self.buffer.len() as u64;
        let compressed = zstd::bulk::compress(&self.buffer, zstd_level).map_err(|e| {
            ImgzipError::Serialization(format!("failed to compress metadata blob: {e}"))
        })?;
        let crc32 = crc32fast::hash(&compressed);
        let header = MetaBlobHeader {
            offset: write_offset,
            compressed_len: compressed.len() as u64,
            uncompressed_len,
            crc32,
            slices: self.slices,
        };
        Ok(Some((compressed, header)))
    }
}

/// Decompressed metadata table for zero-copy slicing by blob ID.
#[derive(Debug)]
pub struct MetaBlobTable {
    raw: Vec<u8>,
    slices: Vec<MetaBlobSlice>,
}

impl MetaBlobTable {
    pub fn from_compressed(compressed: &[u8], header: &MetaBlobHeader) -> Result<Self> {
        let actual_crc = crc32fast::hash(compressed);
        if actual_crc != header.crc32 {
            return Err(ImgzipError::ChecksumMismatch {
                context: "metadata blob".to_string(),
                expected: header.crc32,
                actual: actual_crc,
            });
        }
        let raw = zstd::stream::decode_all(compressed).map_err(|e| {
            ImgzipError::CorruptedArchive(format!("failed to decompress metadata blob: {e}"))
        })?;
        if raw.len() as u64 != header.uncompressed_len {
            return Err(ImgzipError::CorruptedArchive(format!(
                "metadata blob size mismatch: expected {}, got {}",
                header.uncompressed_len,
                raw.len()
            )));
        }
        Ok(Self {
            raw,
            slices: header.slices.clone(),
        })
    }

    pub fn get(&self, id: u32) -> Result<&[u8]> {
        let slice = self.slices.get(id as usize).ok_or_else(|| {
            ImgzipError::CorruptedArchive(format!("invalid metadata blob id: {id}"))
        })?;
        let start = slice.offset as usize;
        let end = start.saturating_add(slice.len as usize);
        self.raw.get(start..end).ok_or_else(|| {
            ImgzipError::CorruptedArchive(format!("metadata blob slice out of bounds: {id}"))
        })
    }
}
