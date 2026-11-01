/** Reusable band-limited PCM conversion. Equal rates preserve the original samples. */
export class SincResampler {
  readonly radius = 20
  private readonly coefficients: Float32Array
  constructor(readonly inputRate: number, readonly outputRate: number) {
    this.coefficients = new Float32Array(inputRate===outputRate?0:1024 * this.radius * 2)
    if(inputRate===outputRate)return
    const taps = this.radius * 2
    const cutoff = Math.min(1, outputRate / inputRate) * .94
    for (let phase = 0; phase < 1024; phase++) {
      let total = 0
      for (let tap = 0; tap < taps; tap++) {
        const distance = tap - (this.radius - 1) - phase / 1024, x = distance * cutoff
        const window = .42 + .5 * Math.cos(Math.PI * distance / this.radius) + .08 * Math.cos(2 * Math.PI * distance / this.radius)
        const value = (Math.abs(x) < 1e-12 ? 1 : Math.sin(Math.PI * x) / (Math.PI * x)) * cutoff * window
        this.coefficients[phase * taps + tap] = value; total += value
      }
      for (let tap = 0; tap < taps; tap++) this.coefficients[phase * taps + tap]! /= total
    }
  }
  sample(data: Float32Array, position: number, channel: number) {
    if(this.inputRate===this.outputRate)return data[Math.min(data.length/2-1,Math.max(0,Math.round(position)))*2+channel]!
    const center = Math.floor(position), phase = Math.min(1023, Math.floor((position - center) * 1024)); let value = 0
    for (let tap = 0; tap < this.radius * 2; tap++) value += data[Math.min(data.length / 2 - 1, Math.max(0, center + tap - (this.radius - 1))) * 2 + channel]! * this.coefficients[phase * this.radius * 2 + tap]!
    return value
  }
}
const converters = new Map<string, SincResampler>()
export async function resampleAudio(data: Float32Array, inputRate: number, outputRate: number, frames = Math.round(data.length / 2 * outputRate / inputRate), signal?: AbortSignal) {
  if (inputRate === outputRate && data.length === frames * 2) return data
  const key = `${inputRate}/${outputRate}`; let converter = converters.get(key)
  if (!converter) { converter = new SincResampler(inputRate, outputRate); converters.set(key, converter) }
  const output = new Float32Array(frames * 2)
  for (let i = 0; i < frames; i++) {
    if(signal?.aborted)throw new DOMException('Cancelled','AbortError')
    const position = i * inputRate / outputRate
    output[i * 2] = converter.sample(data, position, 0); output[i * 2 + 1] = converter.sample(data, position, 1)
    if ((i & 4095) === 4095) await ((globalThis as unknown as {scheduler?:{yield():Promise<void>}}).scheduler?.yield() ?? new Promise(resolve => setTimeout(resolve, 0)))
  }
  return output
}
