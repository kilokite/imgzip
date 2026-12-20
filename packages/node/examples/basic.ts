import {
  ArchiveReader,
  ArchiveWriter,
  packDirectory,
  unpackArchive,
  verifyArchive,
  type PackOptions,
} from '../index.js';

async function main() {
  const options: PackOptions = {
    preset: 'balanced',
    gopSize: 48,
    smartSort: false,
    preserveMetadata: true,
  };

  // 1. Pack an entire directory of sequential photos into one .imgz archive
  const packReport = await packDirectory('./photos', './photos.imgz', options);
  console.log(
    `Packed ${packReport.photoCount} photos, saved ${packReport.spaceSavingsPercent.toFixed(1)}%`
  );

  // 2. Verify archive integrity (CRC32 on every chunk & metadata blob)
  const verify = await verifyArchive('./photos.imgz');
  console.log(`Archive valid: ${verify.valid} (${verify.verifiedChunks} chunks)`);

  // 3. Open for fast random access without extracting everything
  const reader = await ArchiveReader.open('./photos.imgz');
  const entries = reader.list();
  if (entries.length > 0) {
    const first = entries[0];
    const jpegBuf = await reader.extractBuffer(first.name);
    console.log(`Random-extracted ${first.name}: ${jpegBuf.length} bytes`);
  }

  // 4. Unpack everything back to disk
  const unpackReport = await unpackArchive('./photos.imgz', './restored');
  console.log(`Extracted ${unpackReport.extractedCount} photos`);

  // 5. Or build incrementally in memory (ideal for streams / S3 / camera frames)
  const writer = ArchiveWriter.inMemory({ preset: 'high' });
  const frame = Buffer.alloc(64 * 64 * 3, 128);
  await writer.addRawPixels('frame_0001.png', frame, 64, 64, { format: 'png' });
  const { data } = await writer.finishToBuffer();
  console.log(`In-memory archive size: ${data.length} bytes`);
}

main().catch((err) => {
  console.error(err);
  process.exitCode = 1;
});
