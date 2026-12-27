// Run the exact locally packaged DSP, with no HTTP or decoded media.
import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import assert from 'node:assert/strict';

// One WASM arena per model worker. No platform imports or per-FFT plans/allocations.
class Dsp {
  constructor(api, n, bins) {
    this.api = api;
    this.handle = api.dsp_create(n, bins);
    this.buffers = new Map();
    this.reserve('input', 1024 * 1024);
    this.reserve('resampled', 1024 * 1024);
    this.reserve('spectrum', 4 * bins * 256);
    this.reserve('wave', 261120 * 2);
  }
  reserve(key, length) {
    let b = this.buffers.get(key);
    if (!b || b.length < length) {
      if (b) this.api.dsp_free(b.pointer, b.length);
      b = { pointer: this.api.dsp_alloc(length), length };
      this.buffers.set(key, b);
    }
    return b;
  }
  view(b, length = b.length) {
    return new Float32Array(this.api.memory.buffer, b.pointer, length);
  }
  resample(
    data,
    inputRate,
    outputRate,
    frames = Math.round(((data.length / 2) * outputRate) / inputRate),
  ) {
    if (inputRate === outputRate && data.length === frames * 2) return data;
    const input = this.reserve('input', data.length),
      output = this.reserve('resampled', frames * 2);
    this.view(input, data.length).set(data);
    this.api.dsp_resample(
      this.handle,
      input.pointer,
      data.length / 2,
      inputRate,
      outputRate,
      output.pointer,
      frames,
    );
    return new Float32Array(this.view(output, frames * 2));
  }
  stft(data) {
    const input = this.reserve('input', data.length),
      output = this.buffers.get('spectrum');
    this.view(input, data.length).set(data);
    this.api.dsp_stft(this.handle, input.pointer, output.pointer);
    return this.view(output);
  }
  istft(data) {
    const input = this.buffers.get('spectrum'),
      output = this.buffers.get('wave');
    this.view(input, data.length).set(data);
    this.api.dsp_istft(this.handle, input.pointer, output.pointer);
    return this.view(output);
  }
  dispose() {
    for (const b of this.buffers.values()) this.api.dsp_free(b.pointer, b.length);
    this.buffers.clear();
    this.api.dsp_destroy(this.handle);
  }
}

const [action, rate, length, modulePath] = process.argv.slice(2);
const hz = Number(rate),
  n = Number(length);
const wasm = readFileSync(modulePath);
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
