use chrono::{DateTime, Local, Utc};
use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use imgzip_core::sort::natural_cmp;
use imgzip_core::{
    ArchiveWriter, ChromaMode, DecodedPixels, ExtractOptions, ImageFormatKind, OutputImageFormat,
    PackOptions, PackReport, PhotoEntry, ProgressPhase, QualityPreset,
};
use smallvec::smallvec;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceTab {
    Archive,
    PackStudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftPanelMode {
    Tree,
    Buckets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightPanelMode {
    Preview,
    Stats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    List,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Natural,
    Dimensions,
    Format,
    OrigSize,
    Chunk,
    Modified,
}

impl SortColumn {
    pub fn label(self) -> &'static str {
        match self {
            Self::Natural => "名称",
            Self::Dimensions => "分辨率",
            Self::Format => "格式",
            Self::OrigSize => "原始大小",
            Self::Chunk => "分块",
            Self::Modified => "修改时间",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    Asc,
    Desc,
}

impl SortOrder {
    pub fn toggle(self) -> Self {
        match self {
            Self::Asc => Self::Desc,
            Self::Desc => Self::Asc,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: LogLevel,
    pub message: String,
}

impl LogEntry {
    pub fn new(level: LogLevel, message: impl Into<String>) -> Self {
        Self {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            level,
            message: message.into(),
        }
    }
}

/// Shared progress payload updated by background Rayon / IO worker threads.
#[derive(Debug, Clone, Default)]
pub struct TaskProgress {
    pub active: bool,
    pub title: String,
    pub phase_label: String,
    pub completed: usize,
    pub total: usize,
    pub current_item: String,
}

impl TaskProgress {
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.completed as f32 / self.total as f32).clamp(0.0, 1.0)
        }
    }
}

/// One staged source image queued in Pack Studio.
#[derive(Debug, Clone)]
pub struct StagingItem {
    pub disk_path: PathBuf,
    pub entry_name: String,
    pub size_bytes: u64,
    pub format: ImageFormatKind,
}

/// User-configurable pack settings for Pack Studio.
#[derive(Debug, Clone)]
pub struct PackConfig {
    pub preset: QualityPreset,
    pub use_custom_quality: bool,
    pub quality: u8,
    pub use_custom_speed: bool,
    pub speed: u8,
    pub chroma: Option<ChromaMode>,
    pub gop_size: u32,
    pub smart_sort: bool,
    pub preserve_metadata: bool,
    pub zstd_level: i32,
    pub output_path: Option<PathBuf>,
}

impl Default for PackConfig {
    fn default() -> Self {
        Self {
            preset: QualityPreset::Balanced,
            use_custom_quality: false,
            quality: 80,
            use_custom_speed: false,
            speed: 8,
            chroma: None,
            gop_size: 48,
            smart_sort: false,
            preserve_metadata: true,
            zstd_level: 6,
            output_path: None,
        }
    }
}

impl PackConfig {
    pub fn to_pack_options(&self) -> PackOptions {
        PackOptions {
            preset: self.preset,
            quality: if self.use_custom_quality && !self.preset.is_lossless() {
                Some(self.quality.clamp(1, 100))
            } else {
                None
            },
            speed: if self.use_custom_speed {
                Some(self.speed.min(10))
            } else {
                None
            },
            chroma: if self.preset.is_lossless() {
                None
            } else {
                self.chroma
            },
            gop_size: self.gop_size.clamp(1, 512),
            smart_sort: self.smart_sort,
            preserve_metadata: self.preserve_metadata,
            threads: None,
            zstd_level: self.zstd_level.clamp(1, 19),
        }
    }
}

/// User-configurable extract / unpack settings.
#[derive(Debug, Clone)]
pub struct ExtractConfig {
    pub format: OutputImageFormat,
    pub jpeg_quality: u8,
    pub preserve_metadata: bool,
    pub preserve_mtime: bool,
    pub overwrite: bool,
}

impl Default for ExtractConfig {
    fn default() -> Self {
        Self {
            format: OutputImageFormat::Original,
            jpeg_quality: 92,
            preserve_metadata: true,
            preserve_mtime: true,
            overwrite: true,
        }
    }
}

impl ExtractConfig {
    pub fn to_extract_options(&self) -> ExtractOptions {
        ExtractOptions {
            format: self.format,
            jpeg_quality: self.jpeg_quality.clamp(1, 100),
            preserve_metadata: self.preserve_metadata,
            preserve_mtime: self.preserve_mtime,
            overwrite: self.overwrite,
            threads: None,
        }
    }
}

/// Virtual directory node extracted from archive POSIX paths.
#[derive(Debug, Clone)]
pub struct FolderNode {
    /// Normalized folder prefix without trailing slash (`""` for archive root).
    pub path: String,
    pub name: String,
    pub photo_count: usize,
    pub total_orig_bytes: u64,
    pub children: Vec<FolderNode>,
}

/// Flattened visible folder row for rendering in the left Project Tree Island.
#[derive(Debug, Clone)]
pub struct FlatFolderRow {
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
    pub photo_count: usize,
    pub total_orig_bytes: u64,
}

/// Build a hierarchical folder tree from archive entries.
pub fn build_folder_tree(archive_name: &str, entries: &[PhotoEntry]) -> FolderNode {
    #[derive(Default)]
    struct Acc {
        photo_count: usize,
        total_bytes: u64,
        children: BTreeMap<String, Acc>,
    }

    let mut root_acc = Acc::default();
    for entry in entries {
        root_acc.photo_count += 1;
        root_acc.total_bytes += entry.orig_size_bytes;

        let parts: Vec<&str> = entry.name.split('/').collect();
        if parts.len() > 1 {
            let mut cursor = &mut root_acc;
            for dir in &parts[..parts.len() - 1] {
                cursor = cursor.children.entry((*dir).to_string()).or_default();
                cursor.photo_count += 1;
                cursor.total_bytes += entry.orig_size_bytes;
            }
        }
    }

    fn materialize(prefix: &str, name: String, acc: Acc) -> FolderNode {
        let mut child_pairs: Vec<(String, Acc)> = acc.children.into_iter().collect();
        child_pairs.sort_by(|a, b| natural_cmp(&a.0, &b.0));

        let children = child_pairs
            .into_iter()
            .map(|(child_name, child_acc)| {
                let child_path = if prefix.is_empty() {
                    child_name.clone()
                } else {
                    format!("{prefix}/{child_name}")
                };
                materialize(&child_path, child_name, child_acc)
            })
            .collect();

        FolderNode {
            path: prefix.to_string(),
            name,
            photo_count: acc.photo_count,
            total_orig_bytes: acc.total_bytes,
            children,
        }
    }

    materialize("", archive_name.to_string(), root_acc)
}

/// Flatten the virtual folder tree respecting `expanded_folders`.
pub fn flatten_folder_tree(
    root: &FolderNode,
    expanded_folders: &HashSet<String>,
) -> Vec<FlatFolderRow> {
    fn walk(
        node: &FolderNode,
        depth: usize,
        expanded_folders: &HashSet<String>,
        out: &mut Vec<FlatFolderRow>,
    ) {
        let has_children = !node.children.is_empty();
        let expanded = node.path.is_empty() || expanded_folders.contains(&node.path);
        out.push(FlatFolderRow {
            path: node.path.clone(),
            name: node.name.clone(),
            depth,
            has_children,
            expanded,
            photo_count: node.photo_count,
            total_orig_bytes: node.total_orig_bytes,
        });
        if expanded {
            for child in &node.children {
                walk(child, depth + 1, expanded_folders, out);
            }
        }
    }

    let mut rows = Vec::new();
    walk(root, 0, expanded_folders, &mut rows);
    rows
}

/// Return entry indices matching current folder scope, optional bucket filter, and search query.
pub fn filter_and_sort_entries(
    entries: &[PhotoEntry],
    folder_filter: &str,
    bucket_filter: Option<u32>,
    search_query: &str,
    sort_col: SortColumn,
    sort_order: SortOrder,
) -> Vec<usize> {
    let query_lower = search_query.trim().to_ascii_lowercase();
    let folder_prefix = if folder_filter.is_empty() {
        None
    } else {
        Some(format!("{folder_filter}/"))
    };

    let mut indices: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            if let Some(bucket_id) = bucket_filter {
                if e.bucket_id != bucket_id {
                    return false;
                }
            }
            if let Some(ref prefix) = folder_prefix {
                if !e.name.starts_with(prefix) {
                    return false;
                }
            }
            if !query_lower.is_empty() {
                let name_match = e.name.to_ascii_lowercase().contains(&query_lower);
                let fmt_match = e.orig_format.as_str().contains(&query_lower);
                let dim_str = format!("{}x{}", e.orig_width, e.orig_height);
                let dim_match = dim_str.contains(&query_lower);
                if !name_match && !fmt_match && !dim_match {
                    return false;
                }
            }
            true
        })
        .map(|(i, _)| i)
        .collect();

    indices.sort_by(|&a_idx, &b_idx| {
        let a = &entries[a_idx];
        let b = &entries[b_idx];
        let ord = match sort_col {
            SortColumn::Natural => natural_cmp(&a.name, &b.name),
            SortColumn::Dimensions => (a.orig_width as u64 * a.orig_height as u64)
                .cmp(&(b.orig_width as u64 * b.orig_height as u64))
                .then_with(|| natural_cmp(&a.name, &b.name)),
            SortColumn::Format => a
                .orig_format
                .as_str()
                .cmp(b.orig_format.as_str())
                .then_with(|| natural_cmp(&a.name, &b.name)),
            SortColumn::OrigSize => a
                .orig_size_bytes
                .cmp(&b.orig_size_bytes)
                .then_with(|| natural_cmp(&a.name, &b.name)),
            SortColumn::Chunk => (a.chunk_id, a.frame_index).cmp(&(b.chunk_id, b.frame_index)),
            SortColumn::Modified => a
                .mtime_unix_ms
                .unwrap_or(0)
                .cmp(&b.mtime_unix_ms.unwrap_or(0))
                .then_with(|| natural_cmp(&a.name, &b.name)),
        };

        match sort_order {
            SortOrder::Asc => ord,
            SortOrder::Desc => ord.reverse(),
        }
    });

    indices
}

/// Extract display filename from a POSIX entry path.
pub fn entry_basename(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// Extract parent folder path from a POSIX entry path (empty string if top-level).
pub fn entry_parent(name: &str) -> &str {
    name.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Format byte sizes cleanly (e.g. `64.2 KB`, `3.56 MB`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;

    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Format compression multiplier (e.g. `33.5x`).
pub fn format_multiplier(orig: u64, compressed: u64) -> String {
    if compressed == 0 || orig == 0 {
        return "—".to_string();
    }
    let mult = orig as f64 / compressed as f64;
    if mult >= 100.0 {
        format!("{mult:.0}x")
    } else {
        format!("{mult:.1}x")
    }
}

/// Format a millisecond Unix timestamp as local `YYYY-MM-DD HH:MM`.
pub fn format_timestamp_ms(ms: Option<i64>) -> String {
    let Some(ms) = ms else {
        return "—".to_string();
    };
    DateTime::<Utc>::from_timestamp_millis(ms)
        .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "—".to_string())
}

pub fn format_phase(phase: ProgressPhase) -> &'static str {
    match phase {
        ProgressPhase::Scanning => "扫描照片目录",
        ProgressPhase::Decoding => "并行解码图像",
        ProgressPhase::Sorting => "感知相似度重排",
        ProgressPhase::Encoding => "AV1 / 无损帧间编码",
        ProgressPhase::Writing => "写入归档索引",
        ProgressPhase::Extracting => "并行解包还原",
        ProgressPhase::Verifying => "CRC32 完整性校验",
    }
}

pub fn preset_title(preset: QualityPreset) -> &'static str {
    match preset {
        QualityPreset::Fast => "Fast · 极速",
        QualityPreset::Balanced => "Balanced · 推荐",
        QualityPreset::High => "High · 高画质",
        QualityPreset::Ultra => "Ultra · 典藏",
        QualityPreset::Lossless => "Lossless · 无损",
    }
}

pub fn preset_desc(preset: QualityPreset) -> &'static str {
    match preset {
        QualityPreset::Fast => "AV1 4:2:0 · 速度优先，超高压缩比",
        QualityPreset::Balanced => "AV1 4:2:0 · 画质与体积最佳平衡",
        QualityPreset::High => "AV1 4:4:4 · 无色度抽样，锐利细节",
        QualityPreset::Ultra => "AV1 4:4:4 · 近无损档案级画质",
        QualityPreset::Lossless => "Delta + Zstd · 像素级数学完全无损",
    }
}

pub fn output_format_label(fmt: OutputImageFormat) -> &'static str {
    match fmt {
        OutputImageFormat::Original => "保持原格式",
        OutputImageFormat::Jpeg => "JPEG (.jpg)",
        OutputImageFormat::Png => "PNG (.png)",
        OutputImageFormat::Webp => "WebP (.webp)",
        OutputImageFormat::Bmp => "BMP (.bmp)",
        OutputImageFormat::Tiff => "TIFF (.tiff)",
    }
}

/// Convert `imgzip_core::DecodedPixels` (RGB8 or RGBA8) into GPUI's BGRA `RenderImage`.
///
/// For large photos or ultra-tall scrolling screenshots (e.g. `1080x9640`), downsamples directly
/// into the compact target BGRA buffer in a single pass with zero giant intermediate allocations.
pub fn decoded_pixels_to_render_image(
    decoded: &DecodedPixels,
    max_edge: u32,
) -> Option<Arc<RenderImage>> {
    let src_w = decoded.width as usize;
    let src_h = decoded.height as usize;
    if src_w == 0 || src_h == 0 {
        return None;
    }

    let bpp = if decoded.has_alpha { 4usize } else { 3usize };
    if decoded.pixels.len() < src_w.saturating_mul(src_h).saturating_mul(bpp) {
        return None;
    }

    let max_dim = src_w.max(src_h);
    let (dst_w, dst_h) = if max_dim > max_edge as usize {
        let scale = max_edge as f64 / max_dim as f64;
        (
            ((src_w as f64 * scale).round() as usize).max(1),
            ((src_h as f64 * scale).round() as usize).max(1),
        )
    } else {
        (src_w, src_h)
    };

    let mut bgra = vec![0u8; dst_w * dst_h * 4];
    let src = &decoded.pixels;

    if dst_w == src_w && dst_h == src_h {
        if decoded.has_alpha {
            for (dst_px, src_px) in bgra
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(src.as_chunks::<4>().0.iter())
            {
                dst_px[0] = src_px[2];
                dst_px[1] = src_px[1];
                dst_px[2] = src_px[0];
                dst_px[3] = src_px[3];
            }
        } else {
            for (dst_px, src_px) in bgra
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(src.as_chunks::<3>().0.iter())
            {
                dst_px[0] = src_px[2];
                dst_px[1] = src_px[1];
                dst_px[2] = src_px[0];
                dst_px[3] = 255;
            }
        }
    } else {
        // Fast bilinear/area-friendly downscale directly into BGRA without allocating full-res RGBA.
        let x_ratio = src_w as f64 / dst_w as f64;
        let y_ratio = src_h as f64 / dst_h as f64;
        let mut x_map = Vec::with_capacity(dst_w);
        for dx in 0..dst_w {
            let sx = (((dx as f64 + 0.5) * x_ratio) as usize).min(src_w - 1);
            x_map.push(sx * bpp);
        }

        for dy in 0..dst_h {
            let sy = (((dy as f64 + 0.5) * y_ratio) as usize).min(src_h - 1);
            let src_row_base = sy * src_w * bpp;
            let dst_row_base = dy * dst_w * 4;

            for (dx, &sx_off) in x_map.iter().enumerate() {
                let s_off = src_row_base + sx_off;
                let d_off = dst_row_base + dx * 4;
                bgra[d_off] = src[s_off + 2];
                bgra[d_off + 1] = src[s_off + 1];
                bgra[d_off + 2] = src[s_off];
                bgra[d_off + 3] = if decoded.has_alpha { src[s_off + 3] } else { 255 };
            }
        }
    }

    let img = RgbaImage::from_raw(dst_w as u32, dst_h as u32, bgra)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(img)])))
}

/// Generate a rich multi-folder, multi-bucket sample `.imgz` archive on disk so the user can
/// immediately explore compression ratio analytics, tree navigation, GPU image preview, alpha
/// channels, CRC32 verification, and extraction without hunting for test files.
pub fn generate_demo_archive(output_path: &Path) -> imgzip_core::Result<PackReport> {
    let options = PackOptions {
        preset: QualityPreset::Fast,
        gop_size: 24,
        preserve_metadata: true,
        ..PackOptions::default()
    };
    let mut writer = ArchiveWriter::create(output_path, options)?;

    let now_ms = Utc::now().timestamp_millis();

    // Bucket 1: 12 continuous 640x360 sunset timelapse burst frames (JPEG, RGB)
    let (w, h) = (640u32, 360u32);
    for idx in 0..12u32 {
        let t = idx as f32 / 11.0;
        let mut pixels = vec![0u8; (w * h * 3) as usize];
        let sun_cx = 160.0 + t * 320.0;
        let sun_cy = 185.0 - (t * std::f32::consts::PI).sin() * 68.0;

        for y in 0..h {
            let fy = y as f32 / h as f32;
            // Twilight sky gradient transitioning subtly over the burst sequence
            let sky_r = (24.0 + fy * (185.0 + 30.0 * t)).min(255.0);
            let sky_g = (32.0 + fy * (95.0 + 25.0 * (1.0 - t))).min(255.0);
            let sky_b = (78.0 + (1.0 - fy) * (110.0 - 20.0 * t)).min(255.0);

            for x in 0..w {
                let fx = x as f32;
                let mut r = sky_r;
                let mut g = sky_g;
                let mut b = sky_b;

                // Glowing sun disc
                let dx = fx - sun_cx;
                let dy = y as f32 - sun_cy;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist < 34.0 {
                    r = 255.0;
                    g = 232.0;
                    b = 158.0;
                } else if dist < 96.0 {
                    let glow = ((96.0 - dist) / 62.0).powi(2);
                    r = (r + glow * 130.0).min(255.0);
                    g = (g + glow * 90.0).min(255.0);
                    b = (b + glow * 40.0).min(255.0);
                }

                // Layered mountain ridges with subtle camera parallax
                let ridge1 = 230.0
                    + ((fx + t * 28.0) * 0.012).sin() * 28.0
                    + ((fx + t * 28.0) * 0.031).cos() * 11.0;
                let ridge2 = 278.0
                    + ((fx + t * 56.0) * 0.017).cos() * 22.0
                    + ((fx + t * 56.0) * 0.043).sin() * 8.0;

                if y as f32 > ridge2 {
                    r = 22.0;
                    g = 26.0;
                    b = 38.0;
                } else if y as f32 > ridge1 {
                    r = 38.0;
                    g = 46.0;
                    b = 68.0;
                }

                let off = ((y * w + x) * 3) as usize;
                pixels[off] = r as u8;
                pixels[off + 1] = g as u8;
                pixels[off + 2] = b as u8;
            }
        }

        let name = format!("sunset_timelapse/DSC_{:04}.jpg", idx + 1);
        let fake_exif = Some(b"Exif\0\0IMGZIP_DEMO_CAMERA_SONY_A7RV_50MM_F1.4".to_vec());
        writer.add_raw_pixels(
            &name,
            pixels,
            w,
            h,
            false,
            ImageFormatKind::Jpeg,
            fake_exif,
            None,
            Some(now_ms - ((12 - idx) as i64 * 1500)),
        )?;
    }

    // Bucket 2: 6 continuous 320x320 transparent PNG badge frames (RGBA, Alpha preserved losslessly)
    let (aw, ah) = (320u32, 320u32);
    for idx in 0..6u32 {
        let phase = idx as f32 / 6.0 * std::f32::consts::TAU;
        let mut pixels = vec![0u8; (aw * ah * 4) as usize];
        let cx = aw as f32 * 0.5;
        let cy = ah as f32 * 0.5;

        for y in 0..ah {
            for x in 0..aw {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let r_dist = (dx * dx + dy * dy).sqrt();
                let angle = dy.atan2(dx) + phase;

                let off = ((y * aw + x) * 4) as usize;
                if r_dist < 124.0 {
                    let ring = (r_dist - 88.0).abs() < 16.0;
                    let wave = (angle * 3.0).sin() * 0.5 + 0.5;
                    if ring {
                        pixels[off] = (53.0 + wave * 60.0) as u8;
                        pixels[off + 1] = (116.0 + wave * 95.0) as u8;
                        pixels[off + 2] = 240;
                        pixels[off + 3] = 245;
                    } else if r_dist < 62.0 {
                        pixels[off] = (89.0 + wave * 40.0) as u8;
                        pixels[off + 1] = (168.0 + wave * 50.0) as u8;
                        pixels[off + 2] = (105.0 + wave * 70.0) as u8;
                        pixels[off + 3] = 235;
                    } else {
                        // Soft translucent glass halo
                        pixels[off] = 43;
                        pixels[off + 1] = 45;
                        pixels[off + 2] = 48;
                        pixels[off + 3] = 140;
                    }
                }
            }
        }

        let name = format!("ui_sprites/badge_alpha_{:02}.png", idx + 1);
        writer.add_raw_pixels(
            &name,
            pixels,
            aw,
            ah,
            true,
            ImageFormatKind::Png,
            None,
            Some(b"sRGB_ICC_DEMO_PROFILE".to_vec()),
            Some(now_ms - ((6 - idx) as i64 * 1000)),
        )?;
    }

    writer.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entry(name: &str, size: u64, bucket: u32, chunk: u32, frame: u32) -> PhotoEntry {
        PhotoEntry {
            name: name.to_string(),
            bucket_id: bucket,
            chunk_id: chunk,
            frame_index: frame,
            orig_width: 1920,
            orig_height: 1080,
            orig_format: ImageFormatKind::Jpeg,
            orig_size_bytes: size,
            has_alpha: false,
            exif_blob_id: None,
            icc_blob_id: None,
            mtime_unix_ms: None,
        }
    }

    #[test]
    fn folder_tree_groups_and_sorts_naturally() {
        let entries = vec![
            sample_entry("day10/img_1.jpg", 100, 0, 0, 0),
            sample_entry("day2/sub/img_2.jpg", 200, 0, 0, 1),
            sample_entry("day2/img_1.jpg", 300, 0, 0, 2),
            sample_entry("root_photo.jpg", 50, 0, 0, 3),
        ];

        let tree = build_folder_tree("burst.imgz", &entries);
        assert_eq!(tree.photo_count, 4);
        assert_eq!(tree.total_orig_bytes, 650);
        assert_eq!(tree.children.len(), 2);
        assert_eq!(tree.children[0].name, "day2");
        assert_eq!(tree.children[0].photo_count, 2);
        assert_eq!(tree.children[1].name, "day10");
        assert_eq!(tree.children[0].children[0].path, "day2/sub");
    }

    #[test]
    fn filter_and_sort_respects_folder_and_query() {
        let entries = vec![
            sample_entry("day1/IMG_10.jpg", 500, 0, 0, 0),
            sample_entry("day1/IMG_2.jpg", 200, 0, 0, 1),
            sample_entry("day2/IMG_1.png", 900, 1, 1, 0),
        ];

        let res = filter_and_sort_entries(
            &entries,
            "day1",
            None,
            "img",
            SortColumn::Natural,
            SortOrder::Asc,
        );
        assert_eq!(res, vec![1, 0]);

        let by_bucket = filter_and_sort_entries(
            &entries,
            "",
            Some(1),
            "",
            SortColumn::OrigSize,
            SortOrder::Desc,
        );
        assert_eq!(by_bucket, vec![2]);
    }

    #[test]
    fn format_bytes_and_multiplier_work() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(3 * 1024 * 1024), "3.00 MB");
        assert_eq!(format_multiplier(1000, 50), "20.0x");
    }
}
