// Each mix node owns its spectral history. A stopped graph can be reused after a seek.
export function createPitch(asset) {
  let module, rate, buffer, capacity, latency, nextFrame, playback, source
  let wet = 0, warmup = 0, active = false
  return async function transpose(frame, semitones, signal) {
    const key = Number.isFinite(semitones) ? Math.max(-6, Math.min(6, Math.round(semitones))) : 0
    const start = Math.round(frame.timestamp * frame.sampleRate)
    if (start !== nextFrame || rate !== frame.sampleRate || signal !== playback || frame.contentIdentity !== source) {
      active = false
      wet = 0
    }
    nextFrame = start + frame.frames
    playback = signal
    source = frame.contentIdentity
    if (!key && !active) return frame

    if (!module) {
      const {default: create} = await import(asset)
      module = await create()
    }
    if (rate !== frame.sampleRate) {
      rate = frame.sampleRate
      module._configure(2, Math.round(rate * .04), Math.round(rate * .01), false)
      latency = module._inputLatency() + module._outputLatency()
      capacity = 2048
      buffer = module._setBuffers(2, capacity) / Float32Array.BYTES_PER_ELEMENT
    }
    if (!active) {
      module._reset()
      warmup = latency
      active = true
    }
    // Keep the previous pitch while fading back to the sample-exact dry path.
    if (key) module._setTransposeSemitones(key, 8000 / rate)
    const data = new Float32Array(frame.data.length)
    const ramp = 1 / Math.ceil(rate * .012)
    for (let offset = 0; offset < frame.frames; offset += capacity) {
      const count = Math.min(capacity, frame.frames - offset)
      const heap = new Float32Array(module.HEAP8.buffer)
      for (let i = 0; i < count; i++) {
        heap[buffer + i] = frame.data[(offset + i) * 2]
        heap[buffer + capacity + i] = frame.data[(offset + i) * 2 + 1]
      }
      module._process(count, count)
      const out = new Float32Array(module.HEAP8.buffer)
      for (let i = 0; i < count; i++) {
        if (warmup > 0) warmup--
        else wet = key ? Math.min(1, wet + ramp) : Math.max(0, wet - ramp)
        for (let ch = 0; ch < 2; ch++) {
          const j = (offset + i) * 2 + ch
          data[j] = frame.data[j] * (1 - wet) + out[buffer + (2 + ch) * capacity + i] * wet
        }
      }
    }
    if (!key && !wet) active = false
    return {...frame, data}
  }
}
