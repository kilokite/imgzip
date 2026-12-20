use thiserror::Error;

/// Unified error type for all `imgzip-core` operations.
#[derive(Debug, Error)]
pub enum ImgzipError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("invalid archive header: expected IMGZARCH magic bytes")]
    InvalidHeader,

    #[error("invalid archive trailer: file may be truncated or not an .imgz archive")]
    InvalidTrailer,

    #[error("unsupported archive format version: {0}")]
    UnsupportedVersion(u16),

    #[error("corrupted archive: {0}")]
    CorruptedArchive(String),

    #[error("checksum mismatch in {context}: expected 0x{expected:08x}, got 0x{actual:08x}")]
    ChecksumMismatch {
        context: String,
        expected: u32,
        actual: u32,
    },

    #[error("invalid entry path '{0}': must be a safe relative path without traversal")]
    InvalidPath(String),

    #[error("duplicate entry name in archive: '{0}'")]
    DuplicateEntry(String),

    #[error("entry not found in archive: '{0}'")]
    EntryNotFound(String),

    #[error("unsupported image format: {0}")]
    UnsupportedImageFormat(String),

    #[error("failed to decode image '{name}': {message}")]
    ImageDecode { name: String, message: String },

    #[error("failed to encode image '{name}': {message}")]
    ImageEncode { name: String, message: String },

    #[error("codec error: {0}")]
    Codec(String),

    #[error("serialization error: {0}")]
    Serialization(String),

    #[error("invalid option: {0}")]
    InvalidOption(String),

    #[error("cannot finalize an empty archive with zero photos")]
    EmptyArchive,

    #[error("archive writer has already been finished")]
    WriterFinished,
}

pub type Result<T> = std::result::Result<T, ImgzipError>;
