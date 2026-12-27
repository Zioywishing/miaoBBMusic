// Run the exact locally packaged DSP, with no HTTP or decoded media.
import { Dsp } from '../../../../../../plugins/separation/web/dsp.js';
import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import assert from 'node:assert/strict';

const [action, rate, length, archive] = process.argv.slice(2);
const hz = Number(rate),
  n = Number(length);
const wasm = execFileSync('unzip', ['-p', archive, 'dsp.wasm']);
assert.equal(
  createHash('sha256').update(wasm).digest('hex'),
  '5dc6a9ed4028bc3de9763bad16c93bc1761a6efe5de9835a63e2d0103e695be5',
);
const { instance } = await WebAssembly.instantiate(wasm);
const d = new Dsp(instance.exports, 6144, 2048);
const raw = readFileSync(0);
const x = new Float32Array(raw.buffer, raw.byteOffset, raw.byteLength / 4);
let y;
if (action === 'encode') {
  const data = d.resample(x, hz, 44100);
  const pcm = new Float32Array(261120 * 2);
  for (let i = 0; i < 261120; i++) {
    const at = 2 * Math.max(0, Math.min(data.length / 2 - 1, i - 3072));
    pcm[2 * i] = data[at];
    pcm[2 * i + 1] = data[at + 1];
  }
  y = d.stft(pcm);
} else {
  const count = Math.round((n * 44100) / hz);
  const wave = d.istft(x).slice(6144, 6144 + 2 * count);
  for (let i = 0; i < wave.length; i++) wave[i] *= 1.035;
  y = d.resample(wave, 44100, hz, n);
}
process.stdout.write(Buffer.from(new Uint8Array(y.buffer, y.byteOffset, y.byteLength)));
d.dispose();
