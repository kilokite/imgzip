import { performance } from 'node:perf_hooks';
import {
  ArchiveReader,
  ArchiveWriter,
  packBuffers,
} from '../index.js';

/**
 * Synthesize a realistic 1280x720 photo sequence (smooth lighting, subtle grain,
 * fine architectural edges, and slow motion) and encode each frame as JPEG Q90.
 */
async function generateHdPhotoSequence({ width, height, count, mode }) {
  const writer = ArchiveWriter.inMemory({ preset: 'lossless' });
  const names = [];

  for (let i = 0; i < count; i++) {
    const rgb = Buffer.alloc(width * height * 3);
    const panX = mode === 'fixed' ? 0 : i * 2;
    const objX = Math.floor(width * 0.2) + i * 8;
    const objY = Math.floor(height * 0.55) + Math.round(Math.sin(i * 0.25) * 18);

    for (let y = 0; y < height; y++) {
      const skyFactor = y / height;
      const rowOff = y * width * 3;
      for (let x = 0; x < width; x++) {
        const sx = x + panX;
        const off = rowOff + x * 3;

        // Multi-frequency pseudo-natural landscape texture + subtle deterministic sensor noise
        const wave = Math.sin(sx * 0.015) * 18 + Math.cos(y * 0.02 + sx * 0.007) * 14;
        const grid = ((sx >> 6) + (y >> 6)) & 1 ? 8 : -8;
        const noise = (((sx * 37 + y * 17 + i * 3) ^ (sx >> 2)) & 7) - 3;

        let r = Math.max(0, Math.min(255, Math.round(45 + 165 * (1 - skyFactor) + wave + noise)));
        let g = Math.max(0, Math.min(255, Math.round(75 + 135 * (1 - skyFactor * 0.7) + wave * 0.8 + grid + noise)));
        let b = Math.max(0, Math.min(255, Math.round(130 + 110 * (1 - skyFactor * 0.5) - wave * 0.5 + noise)));

        // Moving foreground subject (car / person / indicator)
        const dx = x - objX;
        const dy = y - objY;
        if (dx * dx + dy * dy < 52 * 52) {
          r = 225;
          g = 68;
          b = 42;
        }

        rgb[off] = r;
        rgb[off + 1] = g;
        rgb[off + 2] = b;
      }
    }

    const name = `frame_${String(i + 1).padStart(4, '0')}.jpg`;
    names.push(name);
    await writer.addRawPixels(name, rgb, width, height, { format: 'jpeg' });
  }

  const { data } = await writer.finishToBuffer();
  const reader = ArchiveReader.fromBuffer(data);

  const items = [];
  let totalJpegBytes = 0;
  for (const name of names) {
    const jpg = reader.extractBufferSync(name, { format: 'jpeg', jpegQuality: 90 });
    totalJpegBytes += jpg.length;
    items.push({ name, data: jpg });
  }
  return { items, totalJpegBytes };
}

function fmtBytes(n) {
  if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MB`;
  return `${(n / 1024).toFixed(1)} KB`;
}

async function runScenario(label, cfg) {
  console.log(`\n=== ${label} (${cfg.count}x ${cfg.width}x${cfg.height} JPEG Q90) ===`);
  const { items, totalJpegBytes } = await generateHdPhotoSequence(cfg);
  console.log(`Original JPEG total: ${fmtBytes(totalJpegBytes)} (${fmtBytes(totalJpegBytes / cfg.count)}/photo)\n`);

  console.log(
    'Preset     | Archive Size | Saved   | Ratio  | Pack Time | Random 1-Photo | Full Seq Read'
  );
  console.log('-'.repeat(92));

  for (const preset of ['fast', 'balanced', 'high', 'lossless']) {
    const t0 = performance.now();
    const { data, report } = await packBuffers(items, { preset, gopSize: 32 });
    const packMs = performance.now() - t0;

    const reader = ArchiveReader.fromBuffer(data);
    const midName = items[Math.floor(items.length / 2)].name;

    const r0 = performance.now();
    await reader.extractBuffer(midName);
    const randomMs = performance.now() - r0;

    // Fresh reader to measure cold sequential read of all frames (exercises chunk cache!)
    const seqReader = ArchiveReader.fromBuffer(data);
    const s0 = performance.now();
    for (const it of items) {
      seqReader.extractPixelsSync(it.name);
    }
    const seqMs = performance.now() - s0;

    const ratio = totalJpegBytes / data.length;
    console.log(
      `${preset.padEnd(10)} | ${fmtBytes(data.length).padStart(12)} | ${report.spaceSavingsPercent
        .toFixed(1)
        .padStart(6)}% | ${ratio.toFixed(2).padStart(5)}x | ${(packMs / 1000)
        .toFixed(2)
        .padStart(7)} s | ${randomMs.toFixed(1).padStart(11)} ms | ${seqMs.toFixed(1).padStart(10)} ms`
    );
  }
}

async function main() {
  await runScenario('Burst / Panning HD Sequence', {
    width: 1280,
    height: 720,
    count: 24,
    mode: 'panning',
  });
  await runScenario('Fixed-Camera Timelapse HD Sequence', {
    width: 1280,
    height: 720,
    count: 24,
    mode: 'fixed',
  });
}

main().catch((err) => {
  console.error(err);
  process.exitCode = 1;
});
