const assert = require('node:assert/strict');
const test = require('node:test');
const imgzip = require('../index.js');

test('CommonJS require() exports all expected APIs', async () => {
  assert.equal(typeof imgzip.packDirectory, 'function');
  assert.equal(typeof imgzip.packFiles, 'function');
  assert.equal(typeof imgzip.packBuffers, 'function');
  assert.equal(typeof imgzip.unpackArchive, 'function');
  assert.equal(typeof imgzip.verifyArchive, 'function');
  assert.equal(typeof imgzip.verifyArchiveBuffer, 'function');
  assert.equal(typeof imgzip.ArchiveWriter, 'function');
  assert.equal(typeof imgzip.ArchiveReader, 'function');

  // Quick roundtrip via CJS
  const writer = imgzip.ArchiveWriter.inMemory({ preset: 'lossless' });
  const rgb = Buffer.alloc(32 * 32 * 3, 123);
  await writer.addRawPixels('cjs_test.png', rgb, 32, 32, { hasAlpha: false, format: 'png' });
  const { data, report } = await writer.finishToBuffer();
  assert.equal(report.photoCount, 1);

  const reader = imgzip.ArchiveReader.fromBuffer(data);
  const decoded = reader.extractPixelsSync('cjs_test.png');
  assert.equal(decoded.pixels.equals(rgb), true);
});
