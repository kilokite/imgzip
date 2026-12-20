use crate::error::{ImgzipError, Result};

/// Encode a sequence of same-size raw frames (`bytes_per_pixel` = 1 for alpha, 3 for RGB, 4 for RGBA)
/// with mathematically bit-exact lossless inter-frame delta + spatial Sub filter + Zstd.
pub fn encode_lossless_sequence(
    frames: &[&[u8]],
    width: u32,
    height: u32,
    bpp: usize,
    zstd_level: i32,
) -> Result<Vec<u8>> {
    if frames.is_empty() {
        return Err(ImgzipError::Codec(
            "cannot encode empty lossless frame sequence".to_string(),
        ));
    }
    let frame_len = (width as usize) * (height as usize) * bpp;
    let row_len = (width as usize) * bpp;
    let mut raw_stream = Vec::with_capacity(frames.len() * frame_len);

    for (idx, frame) in frames.iter().enumerate() {
        if frame.len() != frame_len {
            return Err(ImgzipError::Codec(format!(
                "lossless frame {idx} length mismatch: expected {frame_len}, got {}",
                frame.len()
            )));
        }

        if idx == 0 {
            // Keyframe: PNG-style horizontal Sub filter per scanline (very fast, Zstd-friendly)
            for y in 0..(height as usize) {
                let row = &frame[y * row_len..(y + 1) * row_len];
                raw_stream.extend_from_slice(&row[..bpp]);
                for x in bpp..row_len {
                    raw_stream.push(row[x].wrapping_sub(row[x - bpp]));
                }
            }
        } else {
            // Inter-frame: temporal wrapping delta against immediately preceding frame
            let prev = frames[idx - 1];
            for (&cur, &p) in frame.iter().zip(prev.iter()) {
                raw_stream.push(cur.wrapping_sub(p));
            }
        }
    }

    zstd::bulk::compress(&raw_stream, zstd_level)
        .map_err(|e| ImgzipError::Codec(format!("lossless zstd compress failed: {e}")))
}

/// Decode all frames (or up to `stop_after_frame`, inclusive) from a lossless delta-Zstd chunk.
pub fn decode_lossless_sequence(
    payload: &[u8],
    frame_count: usize,
    width: u32,
    height: u32,
    bpp: usize,
) -> Result<Vec<Vec<u8>>> {
    if frame_count == 0 {
        return Ok(Vec::new());
    }
    let frame_len = (width as usize) * (height as usize) * bpp;
    let row_len = (width as usize) * bpp;
    let expected_raw_len = frame_count * frame_len;

    let raw_stream = zstd::stream::decode_all(payload)
        .map_err(|e| ImgzipError::Codec(format!("lossless zstd decompress failed: {e}")))?;

    if raw_stream.len() != expected_raw_len {
        return Err(ImgzipError::CorruptedArchive(format!(
            "lossless chunk decoded length mismatch: expected {expected_raw_len}, got {}",
            raw_stream.len()
        )));
    }

    let mut frames = Vec::with_capacity(frame_count);

    // Frame 0: undo horizontal Sub filter
    let mut frame0 = vec![0u8; frame_len];
    let src0 = &raw_stream[..frame_len];
    for y in 0..(height as usize) {
        let srow = &src0[y * row_len..(y + 1) * row_len];
        let drow = &mut frame0[y * row_len..(y + 1) * row_len];
        drow[..bpp].copy_from_slice(&srow[..bpp]);
        for x in bpp..row_len {
            drow[x] = srow[x].wrapping_add(drow[x - bpp]);
        }
    }
    frames.push(frame0);

    // Inter-frames: accumulate temporal delta
    for idx in 1..frame_count {
        let delta = &raw_stream[idx * frame_len..(idx + 1) * frame_len];
        let prev = &frames[idx - 1];
        let mut cur = vec![0u8; frame_len];
        for ((out, &d), &p) in cur.iter_mut().zip(delta.iter()).zip(prev.iter()) {
            *out = p.wrapping_add(d);
        }
        frames.push(cur);
    }

    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lossless_roundtrip_is_bit_exact() {
        let w = 63u32;
        let h = 47u32;
        let bpp = 4usize;
        let mut f0 = vec![0u8; (w * h) as usize * bpp];
        for (i, b) in f0.iter_mut().enumerate() {
            *b = ((i * 37 + 13) % 256) as u8;
        }
        let mut f1 = f0.clone();
        // Change a small patch in frame 1
        for byte in &mut f1[100..300] {
            *byte = byte.wrapping_add(7);
        }
        let mut f2 = f1.clone();
        for byte in &mut f2[200..400] {
            *byte = byte.wrapping_sub(3);
        }

        let refs = vec![f0.as_slice(), f1.as_slice(), f2.as_slice()];
        let compressed = encode_lossless_sequence(&refs, w, h, bpp, 6).unwrap();
        assert!(compressed.len() < f0.len() * 3);

        let decoded = decode_lossless_sequence(&compressed, 3, w, h, bpp).unwrap();
        assert_eq!(decoded[0], f0);
        assert_eq!(decoded[1], f1);
        assert_eq!(decoded[2], f2);
    }
}
