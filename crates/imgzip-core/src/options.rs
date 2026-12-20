use crate::error::{ImgzipError, Result};
use crate::format::{ChromaMode, ImageFormatKind};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// Built-in compression presets trading off size, quality, and encoding speed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum QualityPreset {
    /// Fast AV1 YUV420 encoding with strong compression ratio.
    Fast,
    /// Recommended default: AV1 YUV420 with high visual fidelity and great compression.
    #[default]
    Balanced,
    /// High-fidelity AV1 YUV444 (no chroma subsampling) for crisp edges and text.
    High,
    /// Near-transparent archival AV1 YUV444.
    Ultra,
    /// Mathematically bit-exact pixel lossless inter-frame delta + Zstd compression.
    Lossless,
}

impl QualityPreset {
    pub fn as_str(self) -> &'static str {
        match self {
            QualityPreset::Fast => "fast",
            QualityPreset::Balanced => "balanced",
            QualityPreset::High => "high",
            QualityPreset::Ultra => "ultra",
            QualityPreset::Lossless => "lossless",
        }
    }

    /// Default rav1e quantizer (0..=255, lower is higher quality).
    pub fn default_quantizer(self) -> usize {
        match self {
            QualityPreset::Fast => 96,
            QualityPreset::Balanced => 68,
            QualityPreset::High => 46,
            QualityPreset::Ultra => 26,
            QualityPreset::Lossless => 0,
        }
    }

    /// Default rav1e speed preset (0..=10, higher is faster).
    pub fn default_speed(self) -> u8 {
        match self {
            QualityPreset::Fast => 10,
            QualityPreset::Balanced => 8,
            QualityPreset::High => 7,
            QualityPreset::Ultra => 5,
            QualityPreset::Lossless => 6,
        }
    }

    pub fn default_chroma(self) -> ChromaMode {
        match self {
            QualityPreset::Fast | QualityPreset::Balanced => ChromaMode::Yuv420,
            QualityPreset::High | QualityPreset::Ultra => ChromaMode::Yuv444,
            QualityPreset::Lossless => ChromaMode::Rgb,
        }
    }

    pub fn is_lossless(self) -> bool {
        matches!(self, QualityPreset::Lossless)
    }
}

impl FromStr for QualityPreset {
    type Err = ImgzipError;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "fast" => Ok(QualityPreset::Fast),
            "balanced" | "default" => Ok(QualityPreset::Balanced),
            "high" => Ok(QualityPreset::High),
            "ultra" => Ok(QualityPreset::Ultra),
            "lossless" => Ok(QualityPreset::Lossless),
            other => Err(ImgzipError::InvalidOption(format!(
                "unknown preset '{other}', expected one of: fast, balanced, high, ultra, lossless"
            ))),
        }
    }
}

/// Convert a user-friendly 1..=100 quality score (higher = better) to rav1e's quantizer (12..=220).
pub fn quality_to_quantizer(quality: u8) -> usize {
    let q = quality.clamp(1, 100) as f64;
    // Smooth perceptual mapping:
    // 100 -> 12 (near lossless), 85 -> 48, 75 -> 72, 60 -> 108, 40 -> 152, 1 -> 220
    let inv = (100.0 - q) / 99.0;
    let quant = 12.0 + inv.powf(1.08) * 208.0;
    (quant.round() as usize).clamp(8, 220)
}

/// Options controlling archive creation (`pack`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackOptions {
    /// Quality preset (default: `Balanced`).
    pub preset: QualityPreset,
    /// Optional quality override on a 1..=100 scale (higher = better quality, larger file).
    /// Ignored when `preset == QualityPreset::Lossless`.
    pub quality: Option<u8>,
    /// Optional encoder speed override (0..=10, higher = faster encoding).
    pub speed: Option<u8>,
    /// Optional chroma subsampling override (`Yuv420` or `Yuv444`).
    pub chroma: Option<ChromaMode>,
    /// Maximum frames per independent closed-GOP chunk (default: 48, range: 1..=512).
    /// Smaller values speed up random single-photo extraction; larger values improve compression.
    pub gop_size: u32,
    /// Reorder photos inside each dimension bucket by visual similarity before encoding.
    /// Useful when photos are not already in continuous chronological order.
    pub smart_sort: bool,
    /// Preserve original EXIF and ICC color profiles losslessly (default: true).
    pub preserve_metadata: bool,
    /// Number of worker threads (None = automatic based on available CPU cores).
    pub threads: Option<usize>,
    /// Zstd compression level (1..=19) for metadata and lossless chunks (default: 6).
    pub zstd_level: i32,
}

impl Default for PackOptions {
    fn default() -> Self {
        Self {
            preset: QualityPreset::Balanced,
            quality: None,
            speed: None,
            chroma: None,
            gop_size: 48,
            smart_sort: false,
            preserve_metadata: true,
            threads: None,
            zstd_level: 6,
        }
    }
}

impl PackOptions {
    pub fn validate(&self) -> Result<()> {
        if self.gop_size == 0 || self.gop_size > 512 {
            return Err(ImgzipError::InvalidOption(format!(
                "gop_size must be between 1 and 512, got {}",
                self.gop_size
            )));
        }
        if let Some(q) = self.quality {
            if q == 0 || q > 100 {
                return Err(ImgzipError::InvalidOption(format!(
                    "quality must be between 1 and 100, got {q}"
                )));
            }
        }
        if let Some(s) = self.speed {
            if s > 10 {
                return Err(ImgzipError::InvalidOption(format!(
                    "speed must be between 0 and 10, got {s}"
                )));
            }
        }
        if !(1..=19).contains(&self.zstd_level) {
            return Err(ImgzipError::InvalidOption(format!(
                "zstd_level must be between 1 and 19, got {}",
                self.zstd_level
            )));
        }
        Ok(())
    }

    pub fn effective_quantizer(&self) -> usize {
        if self.preset.is_lossless() {
            0
        } else if let Some(q) = self.quality {
            quality_to_quantizer(q)
        } else {
            self.preset.default_quantizer()
        }
    }

    pub fn effective_speed(&self) -> u8 {
        self.speed.unwrap_or_else(|| self.preset.default_speed())
    }

    pub fn effective_chroma(&self) -> ChromaMode {
        if self.preset.is_lossless() {
            ChromaMode::Rgb
        } else {
            match self.chroma {
                Some(ChromaMode::Yuv420) => ChromaMode::Yuv420,
                Some(ChromaMode::Yuv444) => ChromaMode::Yuv444,
                _ => self.preset.default_chroma(),
            }
        }
    }

    pub fn effective_threads(&self) -> usize {
        self.threads.filter(|&n| n > 0).unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
        })
    }
}

/// Output image format selector during extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutputImageFormat {
    /// Restore each photo using its original format recorded in the archive.
    #[default]
    Original,
    Jpeg,
    Png,
    Webp,
    Bmp,
    Tiff,
}

impl OutputImageFormat {
    pub fn resolve(self, original: ImageFormatKind) -> ImageFormatKind {
        match self {
            OutputImageFormat::Original => original,
            OutputImageFormat::Jpeg => ImageFormatKind::Jpeg,
            OutputImageFormat::Png => ImageFormatKind::Png,
            OutputImageFormat::Webp => ImageFormatKind::Webp,
            OutputImageFormat::Bmp => ImageFormatKind::Bmp,
            OutputImageFormat::Tiff => ImageFormatKind::Tiff,
        }
    }
}

impl FromStr for OutputImageFormat {
    type Err = ImgzipError;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "original" | "orig" | "auto" => Ok(OutputImageFormat::Original),
            "jpg" | "jpeg" => Ok(OutputImageFormat::Jpeg),
            "png" => Ok(OutputImageFormat::Png),
            "webp" => Ok(OutputImageFormat::Webp),
            "bmp" => Ok(OutputImageFormat::Bmp),
            "tif" | "tiff" => Ok(OutputImageFormat::Tiff),
            other => Err(ImgzipError::InvalidOption(format!(
                "unknown output format '{other}', expected one of: original, jpeg, png, webp, bmp, tiff"
            ))),
        }
    }
}

/// Options controlling archive extraction (`unpack` / `extract`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractOptions {
    /// Target image format (default: `Original`).
    pub format: OutputImageFormat,
    /// JPEG encoding quality (1..=100, default: 92) when writing JPEG files.
    pub jpeg_quality: u8,
    /// Re-inject stored EXIF and ICC metadata when supported by the output format (default: true).
    pub preserve_metadata: bool,
    /// Restore original file modification timestamps when writing to disk (default: true).
    pub preserve_mtime: bool,
    /// Overwrite existing files on disk (default: true).
    pub overwrite: bool,
    /// Number of worker threads for batch extraction (None = auto).
    pub threads: Option<usize>,
}

impl Default for ExtractOptions {
    fn default() -> Self {
        Self {
            format: OutputImageFormat::Original,
            jpeg_quality: 92,
            preserve_metadata: true,
            preserve_mtime: true,
            overwrite: true,
            threads: None,
        }
    }
}

impl ExtractOptions {
    pub fn validate(&self) -> Result<()> {
        if self.jpeg_quality == 0 || self.jpeg_quality > 100 {
            return Err(ImgzipError::InvalidOption(format!(
                "jpeg_quality must be between 1 and 100, got {}",
                self.jpeg_quality
            )));
        }
        Ok(())
    }

    pub fn effective_threads(&self) -> usize {
        self.threads.filter(|&n| n > 0).unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
        })
    }
}

/// Processing phase reported to progress callbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProgressPhase {
    Scanning,
    Decoding,
    Sorting,
    Encoding,
    Writing,
    Extracting,
    Verifying,
}

/// Progress update emitted during long-running operations.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub phase: ProgressPhase,
    pub completed: usize,
    pub total: usize,
    pub item: Option<String>,
}
