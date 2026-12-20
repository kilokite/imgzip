use image::{ColorType, ImageEncoder, RgbImage, RgbaImage};
use img_parts::{jpeg::Jpeg, Bytes, ImageEXIF, ImageICC};
use imgzip_core::{
    pack_buffers, pack_directory, ArchiveReader, ArchiveWriter, ExtractOptions, ImgzipError,
    OutputImageFormat, PackOptions, QualityPreset,
};
use std::io::Cursor;

/// Generate a synthetic continuous photo frame `idx` with smooth gradients, crisp edges,
/// and a moving colored circle + frame indicator bar so frame order and color fidelity can be verified.
fn make_synthetic_rgb(width: u32, height: u32, frame_idx: usize, scene: usize) -> RgbImage {
    let mut img = RgbImage::new(width, height);
    let shift = (frame_idx as i32) * 3;
    let cx = ((width as i32 / 4) + shift * 2) % (width as i32);
    let cy = (height as i32 / 2) + ((frame_idx as i32 % 5) - 2) * 2;
    let r2 = ((width.min(height) / 6) as i32).pow(2);

    for y in 0..height {
        for x in 0..width {
            let (base_r, base_g, base_b) = if scene == 0 {
                (
                    ((x * 220 / width.max(1)) as u8).saturating_add(15),
                    ((y * 200 / height.max(1)) as u8).saturating_add(20),
                    (80u8).saturating_add(((x + y) * 100 / (width + height).max(1)) as u8),
                )
            } else {
                (
                    220u8.saturating_sub((y * 160 / height.max(1)) as u8),
                    40u8.saturating_add((x * 120 / width.max(1)) as u8),
                    200u8.saturating_sub((x * 140 / width.max(1)) as u8),
                )
            };

            let dx = x as i32 - cx;
            let dy = y as i32 - cy;
            let pixel = if dx * dx + dy * dy <= r2 {
                if scene == 0 {
                    [235, 70, 45]
                } else {
                    [40, 210, 120]
                }
            } else {
                [base_r, base_g, base_b]
            };
            img.put_pixel(x, y, image::Rgb(pixel));
        }
    }
    img
}

fn encode_jpeg(img: &RgbImage, quality: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
    enc.write_image(
        img.as_raw(),
        img.width(),
        img.height(),
        ColorType::Rgb8.into(),
    )
    .unwrap();
    out
}

fn encode_png_rgba(img: &RgbaImage) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cursor = Cursor::new(&mut out);
    image::write_buffer_with_format(
        &mut cursor,
        img.as_raw(),
        img.width(),
        img.height(),
        ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .unwrap();
    out
}

fn compute_psnr_and_bias(a: &[u8], b: &[u8]) -> (f64, [f64; 3]) {
    assert_eq!(a.len(), b.len());
    let mut mse = 0.0f64;
    let mut bias = [0.0f64; 3];
    let n = a.len() as f64;
    for (i, (&pa, &pb)) in a.iter().zip(b.iter()).enumerate() {
        let diff = pb as f64 - pa as f64;
        mse += diff * diff;
        bias[i % 3] += diff;
    }
    mse /= n;
    let pixels = (a.len() / 3) as f64;
    for ch in &mut bias {
        *ch /= pixels;
    }
    let psnr = if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * ((255.0 * 255.0) / mse).log10()
    };
    (psnr, bias)
}

#[test]
fn av1_continuous_sequence_compression_order_and_color_fidelity() {
    let width = 256;
    let height = 192;
    let count = 16usize;

    let mut orig_rgbs = Vec::new();
    let mut items: Vec<(String, Vec<u8>)> = Vec::new();

    for i in 0..count {
        let rgb = make_synthetic_rgb(width, height, i, 0);
        let jpg = encode_jpeg(&rgb, 92);
        // Decode the JPEG reference so PSNR measures imgzip's compression, not initial JPEG loss
        let ref_rgb = image::load_from_memory(&jpg).unwrap().to_rgb8().into_raw();
        orig_rgbs.push(ref_rgb);
        items.push((format!("burst/frame_{:04}.jpg", i + 1), jpg));
    }

    let orig_total: usize = items.iter().map(|(_, b)| b.len()).sum();

    for (preset, min_psnr) in [(QualityPreset::Balanced, 34.0), (QualityPreset::High, 38.0)] {
        let opts = PackOptions {
            preset,
            gop_size: 16,
            ..Default::default()
        };
        let (archive_bytes, report) = pack_buffers(&items, opts).unwrap();

        assert_eq!(report.photo_count, count);
        assert_eq!(report.bucket_count, 1);
        assert_eq!(report.chunk_count, 1);
        assert!(
            archive_bytes.len() < orig_total,
            "expected AV1 ({preset:?}) archive ({}) to be smaller than sum of JPEGs ({})",
            archive_bytes.len(),
            orig_total
        );

        let reader = ArchiveReader::from_bytes(archive_bytes).unwrap();
        let verify = reader.verify().unwrap();
        assert!(verify.valid);
        assert_eq!(verify.verified_chunks, 1);

        for (i, (name, _)) in items.iter().enumerate() {
            let decoded = reader.extract_pixels(name).unwrap();
            assert_eq!(decoded.width, width);
            assert_eq!(decoded.height, height);
            assert!(!decoded.has_alpha);

            let (psnr, bias) = compute_psnr_and_bias(&orig_rgbs[i], &decoded.pixels);
            assert!(
                psnr >= min_psnr,
                "preset {preset:?} frame {i} PSNR too low: {psnr:.2} dB (min {min_psnr})"
            );
            for (ch, b) in bias.iter().enumerate() {
                assert!(
                    b.abs() < 2.0,
                    "preset {preset:?} frame {i} channel {ch} color bias too high: {b:.2}"
                );
            }
        }
    }
}

#[test]
fn lossless_mode_is_bit_exact_for_rgb_and_rgba() {
    let w = 101u32;
    let h = 77u32;
    let mut items = Vec::new();
    let mut orig_pixels = Vec::new();

    for i in 0..6usize {
        let mut rgba = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let r = ((x * 2 + i as u32 * 5) % 256) as u8;
                let g = ((y * 3 + i as u32 * 2) % 256) as u8;
                let b = ((x + y) % 256) as u8;
                let a = if (x + y + i as u32).is_multiple_of(7) {
                    128
                } else {
                    255
                };
                rgba.put_pixel(x, y, image::Rgba([r, g, b, a]));
            }
        }
        let png = encode_png_rgba(&rgba);
        orig_pixels.push(rgba.into_raw());
        items.push((format!("alpha_{i}.png"), png));
    }

    let opts = PackOptions {
        preset: QualityPreset::Lossless,
        ..Default::default()
    };
    let (archive_bytes, report) = pack_buffers(&items, opts).unwrap();
    assert_eq!(report.photo_count, 6);

    let reader = ArchiveReader::from_bytes(archive_bytes).unwrap();
    assert!(reader.verify().unwrap().valid);

    for (i, (name, _)) in items.iter().enumerate() {
        let decoded = reader.extract_pixels(name).unwrap();
        assert!(decoded.has_alpha);
        assert_eq!(decoded.width, w);
        assert_eq!(decoded.height, h);
        assert_eq!(
            decoded.pixels, orig_pixels[i],
            "lossless mismatch at frame {i}"
        );
    }
}

#[test]
fn av1_preserves_alpha_channel_losslessly() {
    let w = 128u32;
    let h = 96u32;
    let mut items = Vec::new();
    let mut orig_alphas = Vec::new();

    for i in 0..5usize {
        let mut rgba = RgbaImage::new(w, h);
        let mut alphas = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let a = ((x * 2 + i as u32 * 10) % 256) as u8;
                rgba.put_pixel(x, y, image::Rgba([180, 90, 40, a]));
                alphas.push(a);
            }
        }
        orig_alphas.push(alphas);
        items.push((format!("sprite_{i}.png"), encode_png_rgba(&rgba)));
    }

    let (archive_bytes, _) = pack_buffers(&items, PackOptions::default()).unwrap();
    let reader = ArchiveReader::from_bytes(archive_bytes).unwrap();
    let verify = reader.verify().unwrap();
    assert!(verify.valid);
    assert_eq!(verify.verified_alpha_chunks, 1);

    for (i, (name, _)) in items.iter().enumerate() {
        let decoded = reader.extract_pixels(name).unwrap();
        assert!(decoded.has_alpha);
        let decoded_alpha: Vec<u8> = decoded
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .collect();
        assert_eq!(decoded_alpha, orig_alphas[i]);
    }
}

#[test]
fn mixed_resolutions_and_odd_tiny_dimensions() {
    let dims = [(137, 95), (11, 7), (160, 120), (120, 160)];
    let mut items = Vec::new();

    for (idx, &(w, h)) in dims.iter().enumerate() {
        let img = make_synthetic_rgb(w, h, idx, 0);
        items.push((format!("mixed_{idx}.jpg"), encode_jpeg(&img, 90)));
    }

    let (archive_bytes, report) = pack_buffers(&items, PackOptions::default()).unwrap();
    assert_eq!(report.bucket_count, 4);
    assert_eq!(report.photo_count, 4);

    let reader = ArchiveReader::from_bytes(archive_bytes).unwrap();
    for (idx, &(w, h)) in dims.iter().enumerate() {
        let px = reader.extract_pixels(&format!("mixed_{idx}.jpg")).unwrap();
        assert_eq!((px.width, px.height), (w, h));
    }
}

#[test]
fn exif_and_icc_metadata_roundtrip_and_deduplication() {
    let shared_icc = b"FAKE_CAMERA_ICC_PROFILE_DATA_0123456789_SHARED".to_vec();
    let mut items = Vec::new();

    for i in 0..8usize {
        let img = make_synthetic_rgb(128, 96, i, 0);
        let raw_jpg = encode_jpeg(&img, 90);
        let mut jpeg = Jpeg::from_bytes(Bytes::from(raw_jpg)).unwrap();
        let exif = format!("Exif\0\0MM_TEST_FRAME_{i:04}").into_bytes();
        jpeg.set_exif(Some(Bytes::from(exif)));
        jpeg.set_icc_profile(Some(Bytes::from(shared_icc.clone())));
        let mut with_meta = Vec::new();
        jpeg.encoder().write_to(&mut with_meta).unwrap();
        items.push((format!("photo_{i:02}.jpg"), with_meta));
    }

    let (archive_bytes, _) = pack_buffers(&items, PackOptions::default()).unwrap();
    let reader = ArchiveReader::from_bytes(archive_bytes).unwrap();

    // 8 unique EXIF blobs + 1 deduplicated ICC profile = 9 slices total (not 16!)
    let meta_hdr = reader.index().meta_blob.as_ref().unwrap();
    assert_eq!(meta_hdr.slices.len(), 9);

    for i in 0..8usize {
        let name = format!("photo_{i:02}.jpg");
        let expected_exif = format!("Exif\0\0MM_TEST_FRAME_{i:04}").into_bytes();
        assert_eq!(
            reader.get_exif(&name).unwrap().as_deref(),
            Some(expected_exif.as_slice())
        );
        assert_eq!(
            reader.get_icc(&name).unwrap().as_deref(),
            Some(shared_icc.as_slice())
        );

        // Re-encoded JPEG bytes must carry the restored EXIF and ICC
        let extracted = reader
            .extract_entry_bytes(&name, &ExtractOptions::default())
            .unwrap();
        let parsed = Jpeg::from_bytes(Bytes::from(extracted)).unwrap();
        assert_eq!(parsed.exif().as_deref(), Some(expected_exif.as_slice()));
        assert_eq!(parsed.icc_profile().as_deref(), Some(shared_icc.as_slice()));
    }
}

#[test]
fn smart_sort_reorders_interleaved_scenes_without_swapping_names() {
    let mut items = Vec::new();
    let mut expected_refs = Vec::new();

    // Interleave two completely different scenes: A0, B0, A1, B1, ...
    for i in 0..10usize {
        let scene = i % 2;
        let rgb = make_synthetic_rgb(160, 120, i / 2, scene);
        let jpg = encode_jpeg(&rgb, 90);
        expected_refs.push(image::load_from_memory(&jpg).unwrap().to_rgb8().into_raw());
        items.push((format!("shot_{i:02}.jpg"), jpg));
    }

    let (unsorted_bytes, _) = pack_buffers(
        &items,
        PackOptions {
            smart_sort: false,
            ..Default::default()
        },
    )
    .unwrap();

    let (sorted_bytes, _) = pack_buffers(
        &items,
        PackOptions {
            smart_sort: true,
            ..Default::default()
        },
    )
    .unwrap();

    // Smart sort should achieve equal or better compression on interleaved scenes
    assert!(
        sorted_bytes.len() <= unsorted_bytes.len(),
        "expected smart_sort ({}) <= unsorted ({})",
        sorted_bytes.len(),
        unsorted_bytes.len()
    );

    // Every name must still decode to its exact matching scene!
    let reader = ArchiveReader::from_bytes(sorted_bytes).unwrap();
    for (i, (name, _)) in items.iter().enumerate() {
        let decoded = reader.extract_pixels(name).unwrap();
        let (psnr, _) = compute_psnr_and_bias(&expected_refs[i], &decoded.pixels);
        assert!(
            psnr > 32.0,
            "frame {name} seems mis-ordered (PSNR {psnr:.2})"
        );
    }
}

#[test]
fn directory_pack_and_extract_roundtrip() {
    let src_dir = tempfile::tempdir().unwrap();
    let out_dir = tempfile::tempdir().unwrap();
    let archive_path = src_dir.path().join("out.imgz");
    let photos_dir = src_dir.path().join("photos");
    std::fs::create_dir_all(photos_dir.join("sub")).unwrap();

    for idx in [1usize, 2, 10] {
        let img = make_synthetic_rgb(128, 96, idx, 0);
        std::fs::write(
            photos_dir.join("sub").join(format!("img_{idx}.jpg")),
            encode_jpeg(&img, 90),
        )
        .unwrap();
    }

    let report = pack_directory(
        &photos_dir,
        &archive_path,
        PackOptions::default(),
        true,
        None,
    )
    .unwrap();
    assert_eq!(report.photo_count, 3);

    let reader = ArchiveReader::open(&archive_path).unwrap();
    let names: Vec<&str> = reader.entries().iter().map(|e| e.name.as_str()).collect();
    // Natural sort order!
    assert_eq!(
        names,
        vec!["sub/img_1.jpg", "sub/img_2.jpg", "sub/img_10.jpg"]
    );

    let ext_report = reader
        .extract_all(
            out_dir.path(),
            &ExtractOptions {
                format: OutputImageFormat::Png,
                ..Default::default()
            },
            None,
        )
        .unwrap();
    assert_eq!(ext_report.extracted_count, 3);
    assert!(out_dir.path().join("sub/img_1.png").exists());
    assert!(out_dir.path().join("sub/img_2.png").exists());
    assert!(out_dir.path().join("sub/img_10.png").exists());
}

#[test]
fn preserves_file_modification_timestamp_on_unpack() {
    use std::time::{Duration, UNIX_EPOCH};

    let src_dir = tempfile::tempdir().unwrap();
    let out_dir = tempfile::tempdir().unwrap();
    let photos_dir = src_dir.path().join("photos");
    std::fs::create_dir_all(&photos_dir).unwrap();

    let file_path = photos_dir.join("dated.jpg");
    let img = make_synthetic_rgb(64, 64, 0, 0);
    std::fs::write(&file_path, encode_jpeg(&img, 90)).unwrap();

    // Set a fixed historical timestamp (2023-05-01 00:00:00 UTC = 1682899200s)
    let target_time = UNIX_EPOCH + Duration::from_secs(1_682_899_200);
    std::fs::File::options()
        .write(true)
        .open(&file_path)
        .unwrap()
        .set_modified(target_time)
        .unwrap();

    let archive_path = src_dir.path().join("dated.imgz");
    pack_directory(
        &photos_dir,
        &archive_path,
        PackOptions::default(),
        true,
        None,
    )
    .unwrap();

    let reader = ArchiveReader::open(&archive_path).unwrap();
    reader
        .extract_all(out_dir.path(), &ExtractOptions::default(), None)
        .unwrap();

    let restored_mtime = std::fs::metadata(out_dir.path().join("dated.jpg"))
        .unwrap()
        .modified()
        .unwrap();
    let diff = restored_mtime
        .duration_since(target_time)
        .or_else(|_| target_time.duration_since(restored_mtime))
        .unwrap();
    assert!(
        diff <= Duration::from_secs(2),
        "restored mtime differed by {diff:?}"
    );
}

#[test]
fn corruption_and_validation_errors_are_caught() {
    let img = make_synthetic_rgb(64, 64, 0, 0);
    let jpg = encode_jpeg(&img, 90);

    // Empty archive fails cleanly
    let mut empty_writer = ArchiveWriter::in_memory(PackOptions::default()).unwrap();
    assert!(matches!(
        empty_writer.finish(),
        Err(ImgzipError::EmptyArchive)
    ));

    // Path traversal rejected
    let mut w = ArchiveWriter::in_memory(PackOptions::default()).unwrap();
    assert!(matches!(
        w.add_bytes("../escape.jpg", &jpg, None),
        Err(ImgzipError::InvalidPath(_))
    ));
    assert!(matches!(
        w.add_bytes("C:\\abs.jpg", &jpg, None),
        Err(ImgzipError::InvalidPath(_))
    ));

    // Duplicate entry rejected
    w.add_bytes("ok.jpg", &jpg, None).unwrap();
    assert!(matches!(
        w.add_bytes("ok.jpg", &jpg, None),
        Err(ImgzipError::DuplicateEntry(_))
    ));

    let (good_bytes, _) = w.finish_into_bytes().unwrap();

    // Corrupt a byte inside the chunk payload (right after 16-byte header)
    let mut bad_chunk = good_bytes.clone();
    bad_chunk[20] ^= 0xFF;
    let reader = ArchiveReader::from_bytes(bad_chunk).unwrap();
    assert!(matches!(
        reader.verify(),
        Err(ImgzipError::ChecksumMismatch { .. })
    ));
    assert!(matches!(
        reader.extract_pixels("ok.jpg"),
        Err(ImgzipError::ChecksumMismatch { .. })
    ));

    // Corrupt trailer magic
    let mut bad_trailer = good_bytes.clone();
    let last = bad_trailer.len() - 1;
    bad_trailer[last] ^= 0xFF;
    assert!(matches!(
        ArchiveReader::from_bytes(bad_trailer),
        Err(ImgzipError::InvalidTrailer)
    ));
}
