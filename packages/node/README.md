# `imgzip` — Node.js / TypeScript SDK

High-ratio video-based archive compression for continuous photo sequences, backed by a native Rust + AV1 engine (`NAPI-RS v3`).

- **Zero external binaries** (no FFmpeg required)
- **Non-blocking async APIs** running on the libuv worker pool (all async calls always return Promises and never throw synchronously)
- **First-class TypeScript types** (`index.d.ts` auto-generated with string literal union autocomplete)
- **Both ESM (`import`) and CommonJS (`require`) supported**
- **Full EXIF / ICC preservation**, lossless alpha channel support, CRC32 integrity verification, and both disk & in-memory `Buffer` workflows

---

## Quick Start

### Pack & Unpack Directories

```ts
import { packDirectory, unpackArchive, verifyArchive } from 'imgzip';

const report = await packDirectory('./photos', './photos.imgz', {
  preset: 'balanced', // 'fast' | 'balanced' | 'high' | 'ultra' | 'lossless'
  gopSize: 48,
  smartSort: false,
  preserveMetadata: true,
});

console.log(`Saved ${report.spaceSavingsPercent.toFixed(1)}% (${report.photoCount} photos)`);

const verify = await verifyArchive('./photos.imgz');
console.log('Valid:', verify.valid);

await unpackArchive('./photos.imgz', './restored', {
  format: 'original', // 'original' | 'jpeg' | 'png' | 'webp' | 'bmp' | 'tiff'
  jpegQuality: 92,
  preserveMetadata: true,
  preserveMtime: true,
});
```

### Random-Access Reading (Disk or In-Memory `Buffer`)

```ts
import { ArchiveReader } from 'imgzip';

const reader = await ArchiveReader.open('./photos.imgz');
// Or from an in-memory Buffer:
// const reader = ArchiveReader.fromBuffer(archiveBuf);

for (const entry of reader.list()) {
  console.log(entry.name, `${entry.width}x${entry.height}`, entry.format);
}

// Fast random single-photo extraction (decodes only one GOP chunk, cached for sequential reads)
const jpegBuf = await reader.extractBuffer('day1/IMG_0010.jpg');
const pngBuf = await reader.extractBuffer('day1/IMG_0010.jpg', { format: 'png' });

// Raw RGB8 / RGBA8 pixels (ready for Canvas / Sharp / WebGL / ML inference)
const { width, height, hasAlpha, pixels } = await reader.extractPixels('day1/IMG_0010.jpg');

// Direct EXIF / ICC access without decoding video frames
const exif = reader.getExif('day1/IMG_0010.jpg');
const icc = reader.getIcc('day1/IMG_0010.jpg');
```

### Incremental / Streaming Packing (`ArchiveWriter`)

```ts
import { ArchiveWriter } from 'imgzip';

// File-backed streaming writer (bounded RAM even for 10,000+ photos)
const writer = ArchiveWriter.create('./stream.imgz', { preset: 'balanced' });
await writer.addFile('./frame_0001.jpg', 'frame_0001.jpg');
await writer.addBuffer('frame_0002.jpg', buf);
await writer.addRawPixels('frame_0003.png', rgbaBuffer, 1920, 1080, {
  hasAlpha: true,
  format: 'png',
});
const report = await writer.finish();

// Or 100% in-memory writer (ideal for S3/OSS/HTTP uploads)
const memWriter = ArchiveWriter.inMemory({ preset: 'high' });
await memWriter.addBuffer('a.jpg', bufA);
await memWriter.addBuffer('b.jpg', bufB);
const { data: archiveBuffer, report: memReport } = await memWriter.finishToBuffer();
```

---

## API Reference

### Top-Level Functions

| Function | Returns | Description |
| :--- | :--- | :--- |
| `packDirectory(inputDir, outputArchive, options?)` | `Promise<PackReport>` | Recursively pack a directory of photos (natural sorted) |
| `packFiles(files, outputArchive, options?)` | `Promise<PackReport>` | Pack an explicit list of `{ path, name? }` photo files |
| `packBuffers(items, options?)` | `Promise<PackBufferResult>` | Pack in-memory `{ name, data: Buffer }[]` into a `Buffer` |
| `unpackArchive(archivePath, outputDir, options?)` | `Promise<ExtractReport>` | Extract all photos in parallel |
| `verifyArchive(archivePath)` | `Promise<VerifyReport>` | Verify CRC32 checksums on disk |
| `verifyArchiveBuffer(archiveBuffer)` | `Promise<VerifyReport>` | Verify CRC32 checksums in memory |

### `ArchiveWriter`

- `ArchiveWriter.create(outputPath, options?)`
- `ArchiveWriter.inMemory(options?)`
- `writer.addFile(filePath, entryName?): Promise<void>`
- `writer.addBuffer(entryName, data, mtimeUnixMs?): Promise<void>`
- `writer.addRawPixels(entryName, pixels, width, height, options?): Promise<void>`
- `writer.finish(): Promise<PackReport>`
- `writer.finishToBuffer(): Promise<PackBufferResult>`

### `ArchiveReader`

- `ArchiveReader.open(archivePath): Promise<ArchiveReader>` / `openSync(archivePath)`
- `ArchiveReader.fromBuffer(buffer): ArchiveReader`
- `reader.list()`, `reader.buckets()`, `reader.chunks()`, `reader.stats()`
- `reader.getEntry(name)`, `reader.has(name)`, `reader.getExif(name)`, `reader.getIcc(name)`
- `reader.verify()` / `verifySync()`
- `reader.extractBuffer(name, options?)` / `extractBufferSync(name, options?)`
- `reader.extractPixels(name)` / `extractPixelsSync(name)`
- `reader.extractToFile(name, outputPath, options?)`
- `reader.extractAll(outputDir, options?)`

---

## Building from Source

```bash
npm install
npm run build
npm run typecheck
npm test
```
