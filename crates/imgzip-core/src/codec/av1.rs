use crate::color::{
    crop_rgb, pad_rgb_edge, rgb_to_yuv420_full_bt709, rgb_to_yuv444_full_bt709,
    yuv420_to_rgb_full_bt709, yuv444_to_rgb_full_bt709,
};
use crate::error::{ImgzipError, Result};
use crate::format::ChromaMode;
use rav1d_safe::{Decoder as Rav1dDecoder, PixelLayout, Planes};
use rav1e::prelude::*;

/// Configuration parameters for encoding a single Closed-GOP AV1 chunk.
#[derive(Debug, Clone, Copy)]
pub struct Av1EncodeParams {
    pub orig_width: u32,
    pub orig_height: u32,
    pub encoded_width: u32,
    pub encoded_height: u32,
    pub chroma: ChromaMode,
    pub quantizer: usize,
    pub speed: u8,
    pub threads: usize,
}

/// Encode a sequence of packed RGB8 frames (each `orig_width x orig_height`) into a
/// length-prefixed AV1 OBU packet stream.
pub fn encode_av1_chunk(rgb_frames: &[&[u8]], params: Av1EncodeParams) -> Result<Vec<u8>> {
    if rgb_frames.is_empty() {
        return Err(ImgzipError::Codec(
            "cannot encode empty AV1 frame sequence".to_string(),
        ));
    }

    let chroma_sampling = match params.chroma {
        ChromaMode::Yuv420 => ChromaSampling::Cs420,
        ChromaMode::Yuv444 | ChromaMode::Rgb => ChromaSampling::Cs444,
    };

    let mut enc = EncoderConfig::with_speed_preset(params.speed);
    enc.width = params.encoded_width as usize;
    enc.height = params.encoded_height as usize;
    enc.bit_depth = 8;
    enc.chroma_sampling = chroma_sampling;
    enc.chroma_sample_position = ChromaSamplePosition::Unknown;
    enc.pixel_range = PixelRange::Full;
    enc.color_description = Some(ColorDescription {
        color_primaries: ColorPrimaries::BT709,
        transfer_characteristics: TransferCharacteristics::SRGB,
        matrix_coefficients: MatrixCoefficients::BT709,
    });
    enc.quantizer = params.quantizer;
    // Allow rav1e adaptive quantization & keyframe boost for better reference frames
    enc.min_quantizer = 0;
    enc.still_picture = rgb_frames.len() == 1;
    enc.low_latency = false;
    enc.max_key_frame_interval = (rgb_frames.len() as u64).max(1);
    enc.min_key_frame_interval = (rgb_frames.len().min(12) as u64).max(1);
    enc.time_base = Rational { num: 1, den: 30 };
    // Enable multi-tile parallelism on medium/large photos so single chunks saturate CPU cores
    if params.encoded_width >= 512 && params.encoded_height >= 256 && params.threads > 1 {
        enc.tiles = params.threads.min(8);
    }

    let cfg = Config::new()
        .with_encoder_config(enc)
        .with_threads(params.threads.max(1));

    let mut ctx: Context<u8> = cfg
        .new_context()
        .map_err(|e| ImgzipError::Codec(format!("failed to initialize rav1e context: {e:?}")))?;

    let mut packets: Vec<Vec<u8>> = Vec::with_capacity(rgb_frames.len());

    for rgb in rgb_frames {
        let padded = pad_rgb_edge(
            rgb,
            params.orig_width,
            params.orig_height,
            params.encoded_width,
            params.encoded_height,
        );

        let yuv = match chroma_sampling {
            ChromaSampling::Cs420 => {
                rgb_to_yuv420_full_bt709(&padded, params.encoded_width, params.encoded_height)?
            }
            _ => rgb_to_yuv444_full_bt709(&padded, params.encoded_width, params.encoded_height)?,
        };

        let mut frame = ctx.new_frame();
        frame.planes[0].copy_from_raw_u8(&yuv.y, yuv.y_stride as usize, 1);
        frame.planes[1].copy_from_raw_u8(&yuv.u, yuv.uv_stride as usize, 1);
        frame.planes[2].copy_from_raw_u8(&yuv.v, yuv.uv_stride as usize, 1);

        ctx.send_frame(frame)
            .map_err(|e| ImgzipError::Codec(format!("rav1e send_frame failed: {e:?}")))?;

        drain_packets(&mut ctx, &mut packets, false)?;
    }

    ctx.flush();
    drain_packets(&mut ctx, &mut packets, true)?;

    if packets.len() != rgb_frames.len() {
        return Err(ImgzipError::Codec(format!(
            "AV1 packet count mismatch: sent {} frames, received {} packets",
            rgb_frames.len(),
            packets.len()
        )));
    }

    // Frame packets as: [packet_count: u32 LE] ([packet_len: u32 LE][packet_data])*
    let total_bytes: usize = 4 + packets.iter().map(|p| 4 + p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total_bytes);
    out.extend_from_slice(&(packets.len() as u32).to_le_bytes());
    for pkt in packets {
        out.extend_from_slice(&(pkt.len() as u32).to_le_bytes());
        out.extend_from_slice(&pkt);
    }
    Ok(out)
}

fn drain_packets(
    ctx: &mut Context<u8>,
    packets: &mut Vec<Vec<u8>>,
    until_limit: bool,
) -> Result<()> {
    loop {
        match ctx.receive_packet() {
            Ok(pkt) => packets.push(pkt.data),
            Err(EncoderStatus::Encoded) => continue,
            Err(EncoderStatus::NeedMoreData) => {
                if !until_limit {
                    break;
                }
                break;
            }
            Err(EncoderStatus::LimitReached) => break,
            Err(e) => {
                return Err(ImgzipError::Codec(format!(
                    "rav1e receive_packet failed: {e:?}"
                )));
            }
        }
    }
    Ok(())
}

/// Decode all RGB8 frames in a length-prefixed AV1 OBU chunk using `rav1d-safe`,
/// cropping each decoded frame back to exact `(orig_width, orig_height)`.
pub fn decode_av1_chunk(
    payload: &[u8],
    expected_frames: usize,
    orig_width: u32,
    orig_height: u32,
    encoded_width: u32,
    encoded_height: u32,
) -> Result<Vec<Vec<u8>>> {
    if payload.len() < 4 {
        return Err(ImgzipError::CorruptedArchive(
            "AV1 chunk payload truncated before packet count".to_string(),
        ));
    }

    let packet_count = u32::from_le_bytes(payload[0..4].try_into().unwrap()) as usize;
    let mut cursor = 4usize;

    let mut decoder = Rav1dDecoder::new().map_err(|e| {
        ImgzipError::Codec(format!("failed to initialize rav1d-safe decoder: {e:?}"))
    })?;

    let mut decoded_rgb = Vec::with_capacity(expected_frames);

    for pkt_idx in 0..packet_count {
        if cursor + 4 > payload.len() {
            return Err(ImgzipError::CorruptedArchive(format!(
                "AV1 chunk truncated before packet {pkt_idx} length"
            )));
        }
        let pkt_len = u32::from_le_bytes(payload[cursor..cursor + 4].try_into().unwrap()) as usize;
        cursor += 4;
        if cursor + pkt_len > payload.len() {
            return Err(ImgzipError::CorruptedArchive(format!(
                "AV1 chunk truncated inside packet {pkt_idx}"
            )));
        }
        let pkt_bytes = &payload[cursor..cursor + pkt_len];
        cursor += pkt_len;

        if let Some(frame) = decoder
            .decode(pkt_bytes)
            .map_err(|e| ImgzipError::Codec(format!("rav1d-safe decode failed: {e:?}")))?
        {
            decoded_rgb.push(rav1d_frame_to_rgb(
                &frame,
                orig_width,
                orig_height,
                encoded_width,
                encoded_height,
            )?);
        }
    }

    let flushed = decoder
        .flush()
        .map_err(|e| ImgzipError::Codec(format!("rav1d-safe flush failed: {e:?}")))?;
    for frame in flushed {
        decoded_rgb.push(rav1d_frame_to_rgb(
            &frame,
            orig_width,
            orig_height,
            encoded_width,
            encoded_height,
        )?);
    }

    if decoded_rgb.len() != expected_frames {
        return Err(ImgzipError::CorruptedArchive(format!(
            "AV1 decoded frame count mismatch: expected {expected_frames}, got {}",
            decoded_rgb.len()
        )));
    }

    Ok(decoded_rgb)
}

fn rav1d_frame_to_rgb(
    frame: &rav1d_safe::Frame,
    orig_width: u32,
    orig_height: u32,
    encoded_width: u32,
    encoded_height: u32,
) -> Result<Vec<u8>> {
    let fw = frame.width();
    let fh = frame.height();
    if fw != encoded_width || fh != encoded_height {
        return Err(ImgzipError::CorruptedArchive(format!(
            "decoded AV1 frame dimensions ({fw}x{fh}) do not match bucket ({encoded_width}x{encoded_height})"
        )));
    }

    let layout = frame.pixel_layout();
    match frame.planes() {
        Planes::Depth8(planes) => {
            let y_view = planes.y();
            let u_view = planes.u().ok_or_else(|| {
                ImgzipError::Codec("missing U plane in decoded AV1 frame".to_string())
            })?;
            let v_view = planes.v().ok_or_else(|| {
                ImgzipError::Codec("missing V plane in decoded AV1 frame".to_string())
            })?;

            // Copy rows cleanly into tightly packed planes (handles arbitrary decoder strides)
            let y_w = y_view.width();
            let y_h = y_view.height();
            let mut y_buf = Vec::with_capacity(y_w * y_h);
            for row in y_view.rows() {
                y_buf.extend_from_slice(&row[..y_w]);
            }

            let uv_w = u_view.width();
            let uv_h = u_view.height();
            let mut u_buf = Vec::with_capacity(uv_w * uv_h);
            for row in u_view.rows() {
                u_buf.extend_from_slice(&row[..uv_w]);
            }
            let mut v_buf = Vec::with_capacity(uv_w * uv_h);
            for row in v_view.rows() {
                v_buf.extend_from_slice(&row[..uv_w]);
            }

            let rgb_full = match layout {
                PixelLayout::I420 => yuv420_to_rgb_full_bt709(
                    &y_buf,
                    y_w as u32,
                    &u_buf,
                    uv_w as u32,
                    &v_buf,
                    uv_w as u32,
                    fw,
                    fh,
                )?,
                PixelLayout::I444 => yuv444_to_rgb_full_bt709(
                    &y_buf,
                    y_w as u32,
                    &u_buf,
                    uv_w as u32,
                    &v_buf,
                    uv_w as u32,
                    fw,
                    fh,
                )?,
                other => {
                    return Err(ImgzipError::Codec(format!(
                        "unsupported decoded AV1 pixel layout: {other:?}"
                    )));
                }
            };

            Ok(crop_rgb(&rgb_full, fw, orig_width, orig_height))
        }
        Planes::Depth16(_) => Err(ImgzipError::Codec(
            "unexpected 10/12-bit frame in 8-bit AV1 chunk".to_string(),
        )),
    }
}
