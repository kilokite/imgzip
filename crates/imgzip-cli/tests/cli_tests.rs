use image::{ColorType, ImageEncoder, RgbImage};
use std::process::Command;

fn imgzip_bin() -> &'static str {
    env!("CARGO_BIN_EXE_imgzip")
}

fn make_jpg(w: u32, h: u32, frame: usize) -> Vec<u8> {
    let mut img = RgbImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let r = ((x * 2 + frame as u32 * 5) % 256) as u8;
            let g = ((y * 2) % 256) as u8;
            let b = (((x + y) / 2 + frame as u32 * 3) % 256) as u8;
            img.put_pixel(x, y, image::Rgb([r, g, b]));
        }
    }
    let mut out = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
    enc.write_image(img.as_raw(), w, h, ColorType::Rgb8.into())
        .unwrap();
    out
}

#[test]
fn cli_full_workflow_pack_info_list_verify_extract_unpack() {
    let tmp = tempfile::tempdir().unwrap();
    let input_dir = tmp.path().join("photos");
    let archive_path = tmp.path().join("burst.imgz");
    let unpack_dir = tmp.path().join("unpacked");
    let single_out = tmp.path().join("single.png");
    std::fs::create_dir_all(&input_dir).unwrap();

    for i in 1..=8usize {
        std::fs::write(
            input_dir.join(format!("shot_{i}.jpg")),
            make_jpg(160, 120, i),
        )
        .unwrap();
    }

    // 1. pack --json
    let out = Command::new(imgzip_bin())
        .args([
            "pack",
            input_dir.to_str().unwrap(),
            "-o",
            archive_path.to_str().unwrap(),
            "--preset",
            "balanced",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "pack failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let pack_json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(pack_json["photo_count"], 8);

    // 2. info --json
    let out = Command::new(imgzip_bin())
        .args(["info", archive_path.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let info_json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(info_json["stats"]["photo_count"], 8);
    assert_eq!(info_json["stats"]["preset"], "balanced");

    // 3. list --filter shot_5 --json
    let out = Command::new(imgzip_bin())
        .args([
            "list",
            archive_path.to_str().unwrap(),
            "--filter",
            "shot_5",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let list_json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(list_json.as_array().unwrap().len(), 1);
    assert_eq!(list_json[0]["name"], "shot_5.jpg");

    // 4. verify --json
    let out = Command::new(imgzip_bin())
        .args(["verify", archive_path.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let verify_json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(verify_json["valid"], true);

    // 5. extract single entry to PNG file
    let out = Command::new(imgzip_bin())
        .args([
            "extract",
            archive_path.to_str().unwrap(),
            "shot_3.jpg",
            "-o",
            single_out.to_str().unwrap(),
            "--format",
            "png",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "extract failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let single_bytes = std::fs::read(&single_out).unwrap();
    assert_eq!(&single_bytes[0..8], b"\x89PNG\r\n\x1a\n");

    // 6. extract single entry to stdout ('-')
    let out = Command::new(imgzip_bin())
        .args([
            "extract",
            archive_path.to_str().unwrap(),
            "shot_1.jpg",
            "-o",
            "-",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(&out.stdout[0..2], b"\xff\xd8"); // JPEG SOI marker

    // 7. unpack all
    let out = Command::new(imgzip_bin())
        .args([
            "unpack",
            archive_path.to_str().unwrap(),
            unpack_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let unpack_json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(unpack_json["extracted_count"], 8);
    assert!(unpack_dir.join("shot_8.jpg").exists());

    // 8. non-existent archive returns non-zero cleanly
    let out = Command::new(imgzip_bin())
        .args(["verify", tmp.path().join("missing.imgz").to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!out.status.success());
}
