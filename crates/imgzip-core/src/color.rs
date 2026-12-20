use crate::error::{ImgzipError, Result};
use crate::format::ImageFormatKind;
use crate::metadata::{extract_metadata, inject_metadata, ExtractedMetadata};
use image::codecs::jpeg::JpegEncoder;
use image::{ColorType, DynamicImage, ImageEncoder, ImageReader};
use std::io::Cursor;
use std::path::Path;
use yuv::{
    rgb_to_yuv420, rgb_to_yuv444, yuv420_to_rgb, yuv444_to_rgb, YuvConversionMode, YuvPlanarImage,
    YuvPlanarImageMut, YuvRange, YuvStandardMatrix,
};

/// Decoded raw image ready for bucket assignment and encoding.
#[derive(Debug, Clone)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    /// Packed RGB8 (`width * height * 3`) if `!has_alpha`, or RGBA8 (`width * height * 4`) if `has_alpha`.
    pub pixels: Vec<u8>,
    pub has_alpha: bool,
    pub orig_format: ImageFormatKind,
    pub metadata: ExtractedMetadata,
}

/// Decoded raw pixel buffer returned by `ArchiveReader::extract_pixels`.
#[derive(Debug, Clone)]
pub struct DecodedPixels {
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    /// Packed RGB8 (`width * height * 3`) or RGBA8 (`width * height * 4`).
    pub pixels: Vec<u8>,
}

/// Planar 8-bit YUV image buffer.
#[derive(Debug, Clone)]
pub struct YuvPlanes8 {
    pub width: u32,
    pub height: u32,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    pub y_stride: u32,
    pub uv_stride: u32,
}

/// Decode an image from encoded bytes (JPEG, PNG, WebP, BMP, TIFF) and extract its EXIF/ICC.
pub fn decode_image_bytes(
    bytes: &[u8],
    name_hint: &str,
    extract_meta: bool,
) -> Result<DecodedImage> {
    let guessed = image::guess_format(bytes)
        .ok()
        .and_then(ImageFormatKind::from_image_format);
    let ext_guess = Path::new(name_hint)
        .extension()
        .and_then(|e| e.to_str())
        .and_then(ImageFormatKind::from_extension);

    let orig_format = guessed.or(ext_guess).ok_or_else(|| {
        ImgzipError::UnsupportedImageFormat(format!("unable to identify format for '{name_hint}'"))
    })?;

    let metadata = if extract_meta {
        extract_metadata(bytes, orig_format)
    } else {
        ExtractedMetadata::default()
    };

    let reader = ImageReader::with_format(Cursor::new(bytes), orig_format.to_image_format());
    let dyn_img = reader.decode().map_err(|e| ImgzipError::ImageDecode {
        name: name_hint.to_string(),
        message: e.to_string(),
    })?;

    let (width, height) = (dyn_img.width(), dyn_img.height());
    if width == 0 || height == 0 {
        return Err(ImgzipError::ImageDecode {
            name: name_hint.to_string(),
            message: "image has zero width or height".to_string(),
        });
    }

    let (pixels, has_alpha) = dynamic_image_to_packed(dyn_img);
    Ok(DecodedImage {
        width,
        height,
        pixels,
        has_alpha,
        orig_format,
        metadata,
    })
}

fn dynamic_image_to_packed(img: DynamicImage) -> (Vec<u8>, bool) {
    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        let raw = rgba.into_raw();
        // Check if any pixel actually uses non-opaque alpha.
        let uses_transparency = raw.as_chunks::<4>().0.iter().any(|px| px[3] < 255);
        if uses_transparency {
            return (raw, true);
        }
        // Fully opaque alpha channel: drop redundant 0xFF channel to save space & bandwidth.
        let mut rgb = Vec::with_capacity((raw.len() / 4) * 3);
        for px in raw.as_chunks::<4>().0 {
            rgb.extend_from_slice(&px[0..3]);
        }
        (rgb, false)
    } else {
        (img.to_rgb8().into_raw(), false)
    }
}

/// Encode raw RGB8 or RGBA8 pixels into the requested image container and re-inject EXIF/ICC.
#[allow(clippy::too_many_arguments)]
pub fn encode_image_bytes(
    pixels: &[u8],
    width: u32,
    height: u32,
    has_alpha: bool,
    format: ImageFormatKind,
    jpeg_quality: u8,
    exif: Option<&[u8]>,
    icc: Option<&[u8]>,
    name_hint: &str,
) -> Result<Vec<u8>> {
    let mut out = Vec::new();

    match format {
        ImageFormatKind::Jpeg => {
            let rgb_owned;
            let rgb_slice: &[u8] = if has_alpha {
                // JPEG does not support alpha; composite onto white cleanly.
                let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * 3);
                for px in pixels.as_chunks::<4>().0 {
                    let a = px[3] as u32;
                    let inv = 255 - a;
                    rgb.push(((px[0] as u32 * a + 255 * inv + 127) / 255) as u8);
                    rgb.push(((px[1] as u32 * a + 255 * inv + 127) / 255) as u8);
                    rgb.push(((px[2] as u32 * a + 255 * inv + 127) / 255) as u8);
                }
                rgb_owned = rgb;
                &rgb_owned
            } else {
                pixels
            };
            let encoder = JpegEncoder::new_with_quality(&mut out, jpeg_quality);
            encoder
                .write_image(rgb_slice, width, height, ColorType::Rgb8.into())
                .map_err(|e| ImgzipError::ImageEncode {
                    name: name_hint.to_string(),
                    message: e.to_string(),
                })?;
        }
        ImageFormatKind::Png
        | ImageFormatKind::Webp
        | ImageFormatKind::Bmp
        | ImageFormatKind::Tiff => {
            let color = if has_alpha {
                ColorType::Rgba8
            } else {
                ColorType::Rgb8
            };
            let mut cursor = Cursor::new(&mut out);
            image::write_buffer_with_format(
                &mut cursor,
                pixels,
                width,
                height,
                color,
                format.to_image_format(),
            )
            .map_err(|e| ImgzipError::ImageEncode {
                name: name_hint.to_string(),
                message: e.to_string(),
            })?;
        }
    }

    Ok(inject_metadata(out, format, exif, icc))
}

/// Split packed RGBA8 into `(rgb8, alpha8)`.
pub fn split_rgba(rgba: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let pixel_count = rgba.len() / 4;
    let mut rgb = Vec::with_capacity(pixel_count * 3);
    let mut alpha = Vec::with_capacity(pixel_count);
    for px in rgba.as_chunks::<4>().0 {
        rgb.extend_from_slice(&px[0..3]);
        alpha.push(px[3]);
    }
    (rgb, alpha)
}

/// Merge packed RGB8 and alpha8 into packed RGBA8.
pub fn merge_rgba(rgb: &[u8], alpha: &[u8]) -> Vec<u8> {
    let pixel_count = alpha.len();
    let mut rgba = Vec::with_capacity(pixel_count * 4);
    for (px, &a) in rgb.as_chunks::<3>().0.iter().zip(alpha.iter()) {
        rgba.extend_from_slice(px);
        rgba.push(a);
    }
    rgba
}

/// Compute AV1-safe encoded dimensions (even and >= 16 on each axis to satisfy all rav1e paths).
pub fn av1_encoded_dims(orig_width: u32, orig_height: u32) -> (u32, u32) {
    let ew = orig_width.max(16).next_multiple_of(2);
    let eh = orig_height.max(16).next_multiple_of(2);
    (ew, eh)
}

/// Pad packed RGB8 from `(orig_w, orig_h)` to `(enc_w, enc_h)` via edge replication.
pub fn pad_rgb_edge(rgb: &[u8], orig_w: u32, orig_h: u32, enc_w: u32, enc_h: u32) -> Vec<u8> {
    if orig_w == enc_w && orig_h == enc_h {
        return rgb.to_vec();
    }
    let ow = orig_w as usize;
    let oh = orig_h as usize;
    let ew = enc_w as usize;
    let eh = enc_h as usize;
    let mut out = vec![0u8; ew * eh * 3];

    for y in 0..eh {
        let sy = y.min(oh - 1);
        let src_row = &rgb[sy * ow * 3..(sy + 1) * ow * 3];
        let dst_row = &mut out[y * ew * 3..(y + 1) * ew * 3];
        dst_row[..ow * 3].copy_from_slice(src_row);
        if ew > ow {
            let last_px = &src_row[(ow - 1) * 3..ow * 3];
            for x in ow..ew {
                dst_row[x * 3..(x + 1) * 3].copy_from_slice(last_px);
            }
        }
    }
    out
}

/// Crop packed RGB8 from `(enc_w, _)` down to exact `(orig_w, orig_h)`.
pub fn crop_rgb(rgb: &[u8], enc_w: u32, orig_w: u32, orig_h: u32) -> Vec<u8> {
    let ow = orig_w as usize;
    let oh = orig_h as usize;
    let ew = enc_w as usize;
    if ow == ew && rgb.len() == ow * oh * 3 {
        return rgb.to_vec();
    }
    let mut out = vec![0u8; ow * oh * 3];
    for y in 0..oh {
        let src_start = y * ew * 3;
        let dst_start = y * ow * 3;
        out[dst_start..dst_start + ow * 3].copy_from_slice(&rgb[src_start..src_start + ow * 3]);
    }
    out
}

/// Convert packed RGB8 to planar YUV 4:2:0 using Full Range + BT.709 (SIMD accelerated).
pub fn rgb_to_yuv420_full_bt709(rgb: &[u8], width: u32, height: u32) -> Result<YuvPlanes8> {
    let y_stride = width;
    let uv_w = width.div_ceil(2);
    let uv_h = height.div_ceil(2);
    let mut planar = YuvPlanarImageMut {
        y_plane: yuv::BufferStoreMut::Owned(vec![0u8; (y_stride * height) as usize]),
        y_stride,
        u_plane: yuv::BufferStoreMut::Owned(vec![0u8; (uv_w * uv_h) as usize]),
        u_stride: uv_w,
        v_plane: yuv::BufferStoreMut::Owned(vec![0u8; (uv_w * uv_h) as usize]),
        v_stride: uv_w,
        width,
        height,
    };

    rgb_to_yuv420(
        &mut planar,
        rgb,
        width * 3,
        YuvRange::Full,
        YuvStandardMatrix::Bt709,
        YuvConversionMode::Balanced,
    )
    .map_err(|e| ImgzipError::Codec(format!("rgb_to_yuv420 failed: {e:?}")))?;

    Ok(YuvPlanes8 {
        width,
        height,
        y: planar.y_plane.borrow().to_vec(),
        u: planar.u_plane.borrow().to_vec(),
        v: planar.v_plane.borrow().to_vec(),
        y_stride,
        uv_stride: uv_w,
    })
}

/// Convert packed RGB8 to planar YUV 4:4:4 using Full Range + BT.709 (SIMD accelerated).
pub fn rgb_to_yuv444_full_bt709(rgb: &[u8], width: u32, height: u32) -> Result<YuvPlanes8> {
    let stride = width;
    let plane_len = (stride * height) as usize;
    let mut planar = YuvPlanarImageMut {
        y_plane: yuv::BufferStoreMut::Owned(vec![0u8; plane_len]),
        y_stride: stride,
        u_plane: yuv::BufferStoreMut::Owned(vec![0u8; plane_len]),
        u_stride: stride,
        v_plane: yuv::BufferStoreMut::Owned(vec![0u8; plane_len]),
        v_stride: stride,
        width,
        height,
    };

    rgb_to_yuv444(
        &mut planar,
        rgb,
        width * 3,
        YuvRange::Full,
        YuvStandardMatrix::Bt709,
        YuvConversionMode::Balanced,
    )
    .map_err(|e| ImgzipError::Codec(format!("rgb_to_yuv444 failed: {e:?}")))?;

    Ok(YuvPlanes8 {
        width,
        height,
        y: planar.y_plane.borrow().to_vec(),
        u: planar.u_plane.borrow().to_vec(),
        v: planar.v_plane.borrow().to_vec(),
        y_stride: stride,
        uv_stride: stride,
    })
}

/// Convert planar YUV 4:2:0 (Full Range + BT.709) back to packed RGB8.
#[allow(clippy::too_many_arguments)]
pub fn yuv420_to_rgb_full_bt709(
    y: &[u8],
    y_stride: u32,
    u: &[u8],
    u_stride: u32,
    v: &[u8],
    v_stride: u32,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    let planar = YuvPlanarImage {
        y_plane: y,
        y_stride,
        u_plane: u,
        u_stride,
        v_plane: v,
        v_stride,
        width,
        height,
    };
    let mut rgb = vec![0u8; (width * height * 3) as usize];
    yuv420_to_rgb(
        &planar,
        &mut rgb,
        width * 3,
        YuvRange::Full,
        YuvStandardMatrix::Bt709,
    )
    .map_err(|e| ImgzipError::Codec(format!("yuv420_to_rgb failed: {e:?}")))?;
    Ok(rgb)
}

/// Convert planar YUV 4:4:4 (Full Range + BT.709) back to packed RGB8.
#[allow(clippy::too_many_arguments)]
pub fn yuv444_to_rgb_full_bt709(
    y: &[u8],
    y_stride: u32,
    u: &[u8],
    u_stride: u32,
    v: &[u8],
    v_stride: u32,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    let planar = YuvPlanarImage {
        y_plane: y,
        y_stride,
        u_plane: u,
        u_stride,
        v_plane: v,
        v_stride,
        width,
        height,
    };
    let mut rgb = vec![0u8; (width * height * 3) as usize];
    yuv444_to_rgb(
        &planar,
        &mut rgb,
        width * 3,
        YuvRange::Full,
        YuvStandardMatrix::Bt709,
    )
    .map_err(|e| ImgzipError::Codec(format!("yuv444_to_rgb failed: {e:?}")))?;
    Ok(rgb)
}
