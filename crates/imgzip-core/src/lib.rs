//! `imgzip-core`: High-ratio inter-frame video compression archive library for continuous photo sequences.
//!
//! Compresses sequences of continuous or visually similar photos into a single random-access
//! `.imgz` archive using AV1 inter-frame prediction (via pure-Rust `rav1e` + `rav1d-safe`) or
//! bit-exact inter-frame lossless delta + Zstd encoding, while preserving EXIF and ICC metadata.

pub mod codec;
pub mod color;
pub mod error;
pub mod format;
pub mod metadata;
pub mod options;
pub mod reader;
pub mod sort;
pub mod writer;

pub use color::DecodedPixels;
pub use error::{ImgzipError, Result};
pub use format::{
    ArchiveIndex, ArchiveStats, BucketInfo, ChromaMode, ChunkInfo, CodecKind, ExtractReport,
    ImageFormatKind, PackReport, PhotoEntry, VerifyReport, FORMAT_VERSION,
};
pub use options::{
    quality_to_quantizer, ExtractOptions, OutputImageFormat, PackOptions, ProgressEvent,
    ProgressPhase, QualityPreset,
};
pub use reader::ArchiveReader;
pub use writer::{discover_images_in_dir, pack_buffers, pack_directory, pack_files, ArchiveWriter};
