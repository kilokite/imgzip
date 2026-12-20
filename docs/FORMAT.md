# `.imgz` Archive Format Specification (Version 1)

`imgz` is a single-file, random-access, self-describing archive container designed specifically for compressing large sequences of continuous or visually similar photos using inter-frame video compression (AV1) and lossless inter-frame delta coding.

## Design Goals

1. **Inter-Frame Compression**: Group photos of identical pixel dimensions and alpha presence into independent Closed-GOP chunks so adjacent photos exploit temporal redundancy.
2. **Fast Random Access**: Seek directly to any single photo by reading only the compact footer index and decoding a single GOP chunk.
3. **Metadata Fidelity**: Preserve original relative paths, image formats, EXIF, ICC color profiles, and modification timestamps losslessly, deduplicating identical metadata blobs (such as shared camera ICC profiles).
4. **Data Integrity & Security**: CRC32 checksums on every chunk, metadata blob, and footer; strict relative-path validation to prevent directory traversal (Zip Slip).
5. **Streaming Writes**: Chunks are written sequentially as they complete, allowing tens of thousands of photos to be packed with bounded memory usage.

---

## Binary Layout

All integer fields are **Little-Endian**.

```text
+-------------------------------------------------------------------+
| 1. File Header (16 bytes)                                         |
|    magic:    [u8; 8] = "IMGZARCH"                                 |
|    version:  u16     = 1                                          |
|    flags:    u16     = 0 (reserved)                               |
|    reserved: u32     = 0                                          |
+-------------------------------------------------------------------+
| 2. Payload Area (variable length)                                 |
|    Concatenated Chunk Payloads (and optional Alpha Payloads)      |
|    referenced by byte (offset, len) in the Footer Index.          |
+-------------------------------------------------------------------+
| 3. Deduplicated Metadata Blob (optional, variable length)         |
|    Zstd-compressed concatenation of unique EXIF / ICC byte slices |
+-------------------------------------------------------------------+
| 4. Footer Index (variable length)                                 |
|    Zstd-compressed MessagePack-encoded `ArchiveIndex` struct      |
+-------------------------------------------------------------------+
| 5. File Trailer (24 bytes)                                        |
|    footer_offset: u64                                             |
|    footer_len:    u64                                             |
|    footer_crc32:  u32                                             |
|    end_magic:     [u8; 4] = "IMGZ"                                |
+-------------------------------------------------------------------+
```

---

## Chunk Payload Framing

### Codec `Av1` (Lossy / High-Fidelity Visual Presets)

Each AV1 chunk encodes a closed GOP of `frame_count` frames (`frame_index = 0..frame_count`) of identical encoded dimensions `(encoded_width, encoded_height)`:

- Odd source dimensions are edge-replicated to even dimensions `(encoded_width, encoded_height)` for AV1 chroma compatibility and cropped back to exact `(orig_width, orig_height)` upon decode.
- Color encoding uses **Full Range (`0..255`)** and **BT.709 / sRGB** CICP signaling (for `Yuv420` / `Yuv444`) to prevent limited-range TV color shift.
- Packet framing inside a chunk payload:
  ```text
  packet_count: u32 LE
  repeat packet_count times:
      packet_len:  u32 LE
      packet_data: [u8; packet_len]  // Raw AV1 OBU frame packet from rav1e
  ```
- If the bucket has transparency (`has_alpha = true`), an accompanying **Alpha Payload** is stored at `(alpha_offset, alpha_byte_len)` using inter-frame delta + Zstd encoding (exact lossless alpha preservation).

### Codec `LosslessDeltaZstd` (Bit-Exact Pixel Lossless Mode)

Used when `preset = Lossless` is requested, guaranteeing `max_pixel_diff == 0` across RGB and RGBA channels:

- Frame 0 (keyframe): per-row spatial Sub-filter (`row[x] - row[x - bpp]`).
- Frame `i > 0` (inter-frame): per-pixel wrapping temporal delta (`frame[i] - frame[i - 1]`) followed by spatial Sub-filter when beneficial.
- Entire chunk frame stream is compressed as one Zstd block (level 6 by default), capturing both temporal redundancy across adjacent frames and spatial redundancy inside each frame at hundreds of MB/s.

---

## Footer Index Schema (`ArchiveIndex`)

Serialized with MessagePack (named fields for forward compatibility) and compressed with Zstd:

- `version`: format version (`1`)
- `created_at_unix_ms`: creation timestamp
- `generator`: producer version string (e.g. `imgzip 0.1.0`)
- `preset`: preset name used during packing
- `buckets`: list of `BucketInfo` (`id`, `orig_width`, `orig_height`, `encoded_width`, `encoded_height`, `has_alpha`, `chroma`, `codec`, `lossless`, `bit_depth`)
- `chunks`: list of `ChunkInfo` (`id`, `bucket_id`, `offset`, `byte_len`, `crc32`, `frame_count`, `alpha_offset`, `alpha_byte_len`, `alpha_crc32`)
- `meta_blob`: optional `MetaBlobHeader` (`offset`, `compressed_len`, `uncompressed_len`, `crc32`, `slices: Vec<(offset, len)>`)
- `entries`: list of `PhotoEntry` (`name`, `bucket_id`, `chunk_id`, `frame_index`, `orig_width`, `orig_height`, `orig_format`, `orig_size_bytes`, `has_alpha`, `exif_blob_id`, `icc_blob_id`, `mtime_unix_ms`)

---

## Security & Integrity Rules

1. Every entry `name` MUST be a normalized relative POSIX path without leading `/`, Windows drive letters, `.` / `..` segments, or NUL bytes.
2. Duplicate entry names inside one archive are rejected on write.
3. Readers verify Header magic/version, Trailer magic, Footer CRC32, Metadata Blob CRC32, and every decoded Chunk CRC32.
