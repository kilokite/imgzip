import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {
  ArchiveReader,
  ArchiveWriter,
  packBuffers,
  packDirectory,
  packFiles,
  unpackArchive,
  verifyArchive,
  verifyArchiveBuffer,
} from '../index.js';

/** Build a synthetic RGB8 frame with smooth gradients and a moving patch. */
function makeRgbPixels(width, height, frameIdx, scene = 0) {
  const buf = Buffer.alloc(width * height * 3);
  const cx = (Math.floor(width / 4) + frameIdx * 4) % width;
  const cy = Math.floor(height / 2);
  const r2 = Math.pow(Math.floor(Math.min(width, height) / 6), 2);

  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const off = (y * width + x) * 3;
      const dx = x - cx;
      const dy = y - cy;
      if (dx * dx + dy * dy <= r2) {
        buf[off] = scene === 0 ? 235 : 40;
        buf[off + 1] = scene === 0 ? 70 : 210;
        buf[off + 2] = scene === 0 ? 45 : 120;
      } else if (scene === 0) {
        buf[off] = Math.min(255, Math.floor((x * 210) / width) + 20);
        buf[off + 1] = Math.min(255, Math.floor((y * 190) / height) + 20);
        buf[off + 2] = 90 + Math.floor(((x + y) * 90) / (width + height));
      } else {
        buf[off] = 220 - Math.floor((y * 160) / height);
        buf[off + 1] = 45 + Math.floor((x * 110) / width);
        buf[off + 2] = 210 - Math.floor((x * 130) / width);
      }
    }
  }
  return buf;
}

/** Build a valid encoded JPEG Buffer by round-tripping through lossless ArchiveWriter -> extractBuffer. */
async function makeEncodedJpeg(width, height, frameIdx, scene = 0, exif = null, icc = null) {
  const writer = ArchiveWriter.inMemory({ preset: 'lossless' });
  const pixels = makeRgbPixels(width, height, frameIdx, scene);
  await writer.addRawPixels('tmp.jpg', pixels, width, height, {
    hasAlpha: false,
    format: 'jpeg',
    exif: exif ?? undefined,
    icc: icc ?? undefined,
  });
  const { data } = await writer.finishToBuffer();
  const reader = ArchiveReader.fromBuffer(data);
  return reader.extractBufferSync('tmp.jpg', { format: 'jpeg', jpegQuality: 92 });
}

test('in-memory packBuffers, ArchiveReader.fromBuffer, compression ratio, and verify', async () => {
  const width = 200;
  const height = 150;
  const count = 12;
  const items = [];
  let origTotal = 0;

  for (let i = 0; i < count; i++) {
    const jpg = await makeEncodedJpeg(width, height, i, 0);
    origTotal += jpg.length;
    items.push({ name: `burst/frame_${String(i + 1).padStart(4, '0')}.jpg`, data: jpg });
  }

  const { data, report } = await packBuffers(items, {
    preset: 'balanced',
    gopSize: 12,
  });

  assert.equal(report.photoCount, count);
  assert.equal(report.bucketCount, 1);
  assert.equal(report.chunkCount, 1);
  assert.ok(
    data.length < origTotal,
    `expected archive (${data.length}) < original JPEGs (${origTotal})`
  );

  const verifyRes = await verifyArchiveBuffer(data);
  assert.equal(verifyRes.valid, true);
  assert.equal(verifyRes.verifiedChunks, 1);

  const reader = ArchiveReader.fromBuffer(data);
  const stats = reader.stats();
  assert.equal(stats.photoCount, count);
  assert.equal(stats.preset, 'balanced');
  assert.equal(reader.buckets().length, 1);
  assert.equal(reader.chunks().length, 1);
  assert.equal(reader.list().length, count);

  // Backslash path normalization lookup
  assert.equal(reader.has('burst\\frame_0001.jpg'), true);
  assert.equal(reader.has('burst/does_not_exist.jpg'), false);
  const entry = reader.getEntry('burst/frame_0005.jpg');
  assert.ok(entry);
  assert.equal(entry.width, width);
  assert.equal(entry.height, height);
  assert.equal(entry.format, 'jpeg');

  // Extract as PNG and JPEG
  const pngBuf = await reader.extractBuffer('burst/frame_0005.jpg', { format: 'png' });
  assert.deepEqual(pngBuf.subarray(0, 8), Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]));

  const pixels = await reader.extractPixels('burst/frame_0005.jpg');
  assert.equal(pixels.width, width);
  assert.equal(pixels.height, height);
  assert.equal(pixels.hasAlpha, false);
  assert.equal(pixels.pixels.length, width * height * 3);
});

test('lossless preset is bit-exact for RGBA raw pixels and preserves EXIF/ICC', async () => {
  const w = 97;
  const h = 71;
  const exif = Buffer.from('Exif\0\0MM_NODE_SDK_EXIF');
  const icc = Buffer.from('NODE_SDK_SHARED_ICC_PROFILE');

  const frames = [];
  const writer = ArchiveWriter.inMemory({ preset: 'lossless' });

  for (let i = 0; i < 4; i++) {
    const rgba = Buffer.alloc(w * h * 4);
    for (let p = 0; p < w * h; p++) {
      rgba[p * 4] = (p + i * 7) & 0xff;
      rgba[p * 4 + 1] = (p * 3 + i * 5) & 0xff;
      rgba[p * 4 + 2] = (p * 5) & 0xff;
      rgba[p * 4 + 3] = p % 5 === 0 ? 120 : 255;
    }
    frames.push(rgba);
    await writer.addRawPixels(`rgba_${i}.png`, rgba, w, h, {
      hasAlpha: true,
      format: 'png',
      exif,
      icc,
    });
  }

  const { data, report } = await writer.finishToBuffer();
  assert.equal(report.photoCount, 4);

  // Calling addBuffer after finish must reject cleanly
  await assert.rejects(() => writer.addBuffer('late.png', Buffer.from([1, 2, 3])));

  const reader = ArchiveReader.fromBuffer(data);
  for (let i = 0; i < 4; i++) {
    const name = `rgba_${i}.png`;
    const decoded = await reader.extractPixels(name);
    assert.equal(decoded.width, w);
    assert.equal(decoded.height, h);
    assert.equal(decoded.hasAlpha, true);
    assert.equal(decoded.pixels.equals(frames[i]), true, `pixel mismatch at ${name}`);
    assert.deepEqual(reader.getExif(name), exif);
    assert.deepEqual(reader.getIcc(name), icc);
  }
});

test('AV1 preset preserves RGBA alpha channel losslessly', async () => {
  const w = 128;
  const h = 96;
  const writer = ArchiveWriter.inMemory({ preset: 'high' });
  const expectedAlpha = Buffer.alloc(w * h);
  const rgba = Buffer.alloc(w * h * 4);

  for (let i = 0; i < w * h; i++) {
    const a = (i * 13) & 0xff;
    expectedAlpha[i] = a;
    rgba[i * 4] = 190;
    rgba[i * 4 + 1] = 80;
    rgba[i * 4 + 2] = 50;
    rgba[i * 4 + 3] = a;
  }

  await writer.addRawPixels('alpha_av1.png', rgba, w, h, { hasAlpha: true, format: 'png' });
  const { data } = await writer.finishToBuffer();

  const reader = ArchiveReader.fromBuffer(data);
  const verify = await reader.verify();
  assert.equal(verify.valid, true);
  assert.equal(verify.verifiedAlphaChunks, 1);

  const decoded = await reader.extractPixels('alpha_av1.png');
  assert.equal(decoded.hasAlpha, true);
  const gotAlpha = Buffer.alloc(w * h);
  for (let i = 0; i < w * h; i++) {
    gotAlpha[i] = decoded.pixels[i * 4 + 3];
  }
  assert.equal(gotAlpha.equals(expectedAlpha), true);
});

test('filesystem workflow: packDirectory, packFiles, ArchiveWriter.create, unpackArchive, extractToFile', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'imgzip-node-test-'));
  try {
    const photosDir = path.join(tmpDir, 'photos');
    const subDir = path.join(photosDir, 'day1');
    fs.mkdirSync(subDir, { recursive: true });

    const fileInputs = [];
    for (const n of [1, 2, 10]) {
      const jpg = await makeEncodedJpeg(128, 96, n, 0);
      const fp = path.join(subDir, `img_${n}.jpg`);
      fs.writeFileSync(fp, jpg);
      fileInputs.push({ path: fp, name: `custom/img_${n}.jpg` });
    }

    // packDirectory
    const archivePath = path.join(tmpDir, 'dir.imgz');
    const dirReport = await packDirectory(photosDir, archivePath, { preset: 'fast' });
    assert.equal(dirReport.photoCount, 3);

    const v = await verifyArchive(archivePath);
    assert.equal(v.valid, true);

    const reader = await ArchiveReader.open(archivePath);
    assert.deepEqual(
      reader.list().map((e) => e.name),
      ['day1/img_1.jpg', 'day1/img_2.jpg', 'day1/img_10.jpg']
    );

    // extractToFile
    const singleOut = path.join(tmpDir, 'single.webp');
    const bytesWritten = await reader.extractToFile('day1/img_2.jpg', singleOut, { format: 'webp' });
    assert.ok(bytesWritten > 0);
    assert.equal(fs.existsSync(singleOut), true);

    // unpackArchive
    const unpackDir = path.join(tmpDir, 'unpacked');
    const unpackRes = await unpackArchive(archivePath, unpackDir, { format: 'original' });
    assert.equal(unpackRes.extractedCount, 3);
    assert.equal(fs.existsSync(path.join(unpackDir, 'day1', 'img_10.jpg')), true);

    // packFiles
    const filesArchive = path.join(tmpDir, 'files.imgz');
    const filesReport = await packFiles(fileInputs, filesArchive, { preset: 'balanced' });
    assert.equal(filesReport.photoCount, 3);

    // ArchiveWriter.create (file-backed incremental)
    const incArchive = path.join(tmpDir, 'incremental.imgz');
    const fw = ArchiveWriter.create(incArchive, { preset: 'balanced' });
    await fw.addFile(fileInputs[0].path, 'first.jpg');
    await fw.addFile(fileInputs[1].path); // defaults to basename
    const incReport = await fw.finish();
    assert.equal(incReport.photoCount, 2);
    const incReader = ArchiveReader.openSync(incArchive);
    assert.equal(incReader.has('first.jpg'), true);
    assert.equal(incReader.has('img_2.jpg'), true);
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('error handling, path traversal protection, and corruption detection', async () => {
  const jpg = await makeEncodedJpeg(64, 64, 0, 0);

  // Invalid options
  await assert.rejects(() => packBuffers([{ name: 'a.jpg', data: jpg }], { preset: 'bogus' }));
  await assert.rejects(() => packBuffers([{ name: 'a.jpg', data: jpg }], { quality: 0 }));
  await assert.rejects(() => packBuffers([], { preset: 'balanced' }));

  // Path traversal rejected
  await assert.rejects(() => packBuffers([{ name: '../evil.jpg', data: jpg }]));
  await assert.rejects(() => packBuffers([{ name: '/abs.jpg', data: jpg }]));

  // Duplicate entry rejected
  await assert.rejects(() =>
    packBuffers([
      { name: 'dup.jpg', data: jpg },
      { name: 'dup.jpg', data: jpg },
    ])
  );

  // Corrupted archive rejected
  const { data } = await packBuffers([{ name: 'ok.jpg', data: jpg }]);
  const tampered = Buffer.from(data);
  tampered[20] ^= 0xff;
  await assert.rejects(() => verifyArchiveBuffer(tampered), /checksum mismatch/i);

  // Missing entry rejected
  const reader = ArchiveReader.fromBuffer(data);
  await assert.rejects(() => reader.extractBuffer('missing.jpg'), /entry not found/i);

  // Async methods must NEVER throw synchronously (so .catch() always works!)
  const caughtErr = await packBuffers([{ name: 'a.jpg', data: jpg }], { preset: 'invalid' }).catch(
    (err) => err
  );
  assert.ok(caughtErr instanceof Error);
  assert.match(caughtErr.message, /unknown preset/i);
});

test('async packBuffers does not block the Node.js event loop', async () => {
  const items = [];
  for (let i = 0; i < 8; i++) {
    items.push({ name: `f_${i}.jpg`, data: await makeEncodedJpeg(320, 240, i, 0) });
  }

  let ticks = 0;
  const timer = setInterval(() => {
    ticks += 1;
  }, 5);

  try {
    const { report } = await packBuffers(items, { preset: 'high' });
    assert.equal(report.photoCount, 8);
  } finally {
    clearInterval(timer);
  }
  assert.ok(ticks >= 1, `expected event loop to keep ticking during async pack, got ${ticks} ticks`);
});
