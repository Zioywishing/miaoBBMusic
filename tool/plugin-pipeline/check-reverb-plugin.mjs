import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { performance } from 'node:perf_hooks'
import { join, resolve } from 'node:path'
import {
  DEFAULT_SETTINGS,
  PRESETS,
  REVERB_PRESETS,
  createReverbProcessor,
  normalizeSettings,
  parametersToSettings,
  settingsToParameters,
} from '../../plugins/reverb/web/dsp.js'
import * as reverbPlugin from '../../plugins/reverb/web/index.js'
import * as pitchPlugin from '../../plugins/pitch/web/index.js'
import {
  DEFAULT_SETTINGS as PITCH_DEFAULTS,
  settingsToParameters as pitchSettingsToParameters,
} from '../../plugins/pitch/web/dsp.js'
import * as equalizerPlugin from '../../plugins/equalizer/web/index.js'
import {
  PRESETS as EQ_PRESETS,
  settingsToParameters as eqSettingsToParameters,
} from '../../plugins/equalizer/web/dsp.js'

const root = resolve(new URL('../../', import.meta.url).pathname)
const require = createRequire(join(root, 'apps/web/package.json'))
const { build, transform } = require('esbuild')
const { unzipSync } = require('fflate')

const SAMPLE_RATE = 48000

function makeSine(freq, frames, { amplitude = 0.25, sampleRate = SAMPLE_RATE, startSample = 0, timestamp = startSample / sampleRate } = {}) {
  const data = new Float32Array(frames * 2)
  const omega = (2 * Math.PI * freq) / sampleRate
  for (let i = 0; i < frames; i++) {
    const s = amplitude * Math.sin(omega * (startSample + i))
    data[i * 2] = s
    data[i * 2 + 1] = s
  }
  return { kind: 'audio', timestamp, sampleRate, channels: 2, frames, data }
}

function makeImpulse(frames, { amplitude = 1.0, sampleRate = SAMPLE_RATE, startSample = 0, impulseIndex = 0 } = {}) {
  const data = new Float32Array(frames * 2)
  if (impulseIndex >= 0 && impulseIndex < frames) {
    data[impulseIndex * 2] = amplitude
    data[impulseIndex * 2 + 1] = amplitude
  }
  return { kind: 'audio', timestamp: startSample / sampleRate, sampleRate, channels: 2, frames, data }
}

function makeSilence(frames, { sampleRate = SAMPLE_RATE, startSample = 0, timestamp = startSample / sampleRate } = {}) {
  return { kind: 'audio', timestamp, sampleRate, channels: 2, frames, data: new Float32Array(frames * 2) }
}

function maxAbsDiff(a, b) {
  let m = 0
  for (let i = 0; i < a.length; i++) {
    const d = Math.abs(a[i] - b[i])
    if (d > m) m = d
  }
  return m
}

function peakAbs(data, start = 0, end = data.length) {
  let peak = 0
  for (let i = start; i < end; i++) {
    const a = Math.abs(data[i])
    if (a > peak) peak = a
  }
  return peak
}

function energyStereo(data, startFrame = 0, endFrame = data.length / 2) {
  let sum = 0
  for (let i = startFrame; i < endFrame; i++) {
    const l = data[i * 2]
    const r = data[i * 2 + 1]
    sum += l * l + r * r
  }
  return sum
}

function pearsonCorrelationLR(data, startFrame, endFrame) {
  let sumL = 0
  let sumR = 0
  let sumLR = 0
  for (let i = startFrame; i < endFrame; i++) {
    const l = data[i * 2]
    const r = data[i * 2 + 1]
    sumL += l * l
    sumR += r * r
    sumLR += l * r
  }
  if (sumL <= 1e-12 || sumR <= 1e-12) return 0
  return sumLR / Math.sqrt(sumL * sumR)
}

function measureToneTailEnergy(freq, settings, { blocks = 12, blockFrames = 4096, sampleRate = SAMPLE_RATE } = {}) {
  const proc = createReverbProcessor()
  const params = settingsToParameters(settings, true)
  let tailE = 0
  for (let b = 0; b < blocks; b++) {
    const input = b === 0
      ? makeSine(freq, blockFrames, { amplitude: 0.5, sampleRate, startSample: 0 })
      : makeSilence(blockFrames, { sampleRate, startSample: b * blockFrames })
    const [out] = proc.process(input, params)
    if (b >= 2) {
      tailE += energyStereo(out.data, 0, blockFrames)
    }
  }
  return tailE
}

function captureImpulseTail(settings, { blocks = 12, blockFrames = 4096, sampleRate = SAMPLE_RATE } = {}) {
  const proc = createReverbProcessor()
  const params = settingsToParameters(settings, true)
  const totalFrames = blocks * blockFrames
  const outAll = new Float32Array(totalFrames * 2)
  for (let b = 0; b < blocks; b++) {
    const input = b === 0
      ? makeImpulse(blockFrames, { amplitude: 1.0, sampleRate, startSample: 0, impulseIndex: 0 })
      : makeSilence(blockFrames, { sampleRate, startSample: b * blockFrames })
    const [out] = proc.process(input, params)
    outAll.set(out.data, b * blockFrames * 2)
  }
  return outAll
}

function findFirstWetSample(data, startFrame = 10, threshold = 1e-6) {
  const frames = data.length / 2
  for (let i = startFrame; i < frames; i++) {
    if (Math.abs(data[i * 2]) > threshold || Math.abs(data[i * 2 + 1]) > threshold) {
      return i
    }
  }
  return -1
}

async function importTsModule(relPath) {
  const result = await build({
    entryPoints: [join(root, relPath)],
    bundle: true,
    write: false,
    format: 'esm',
    platform: 'node',
    target: 'node20',
    alias: {
      '@contracts/player': join(root, 'packages/contracts/src/player.ts'),
      '@plugin-sdk': join(root, 'packages/plugin-sdk/src/index.ts'),
    },
  })
  const code = result.outputFiles[0].text
  const url = `data:text/javascript;base64,${Buffer.from(code).toString('base64')}`
  return import(url)
}

const results = []
function pass(label, detail) {
  results.push({ label, detail })
  console.log(`PASS [${label}] ${detail}`)
}

// 1. Exact zero-copy bypass (!enabled, preset='bypass', wet=0) & 64-frame click-free crossfade
{
  const proc = createReverbProcessor()
  const input = makeSine(440, 1920, { amplitude: 0.4, startSample: 0 })

  const disabledParams = settingsToParameters({ preset: 'hall', enabled: false }, false)
  const [outDisabled] = proc.process(input, disabledParams)
  assert.equal(outDisabled, input, 'disabled processor must return exact input reference (zero-copy)')
  assert.equal(maxAbsDiff(outDisabled.data, input.data), 0)

  const bypassParams = settingsToParameters({ preset: 'bypass' }, true)
  const b1 = makeSine(440, 1920, { amplitude: 0.4, startSample: 1920 })
  const [outBypass] = proc.process(b1, bypassParams)
  assert.equal(outBypass, b1, 'bypass preset must return exact input reference (zero-copy)')
  assert.equal(maxAbsDiff(outBypass.data, b1.data), 0)

  const zeroWetParams = settingsToParameters({ preset: 'hall', wet: 0 }, true)
  const b2 = makeSine(440, 1920, { amplitude: 0.4, startSample: 3840 })
  const [outZeroWet] = proc.process(b2, zeroWetParams)
  assert.equal(outZeroWet, b2, 'wet=0 must return exact input reference (zero-copy)')
  assert.equal(maxAbsDiff(outZeroWet.data, b2.data), 0)

  // Contiguous dry -> wet entry crossfades from sample 0 without discontinuity
  const hallParams = settingsToParameters({ preset: 'hall' }, true)
  const b3 = makeSine(440, 1920, { amplitude: 0.4, startSample: 5760 })
  const [outEnterWet] = proc.process(b3, hallParams)
  assert.notEqual(outEnterWet, b3, 'entering wet must produce processed buffer')
  assert.equal(outEnterWet.data[0], b3.data[0], 'dry->wet crossfade sample 0 must match dry input exactly')

  // Contiguous wet -> dry exit crossfades over 64 frames, then next block is zero-copy passthrough
  const b4 = makeSine(440, 1920, { amplitude: 0.4, startSample: 7680 })
  const [outExitDry] = proc.process(b4, bypassParams)
  assert.notEqual(outExitDry, b4, 'wet->dry exit block must crossfade')
  assert.equal(maxAbsDiff(outExitDry.data.subarray(128), b4.data.subarray(128)), 0, 'samples after 64-frame exit fade must match dry exactly')

  const b5 = makeSine(440, 1920, { amplitude: 0.4, startSample: 9600 })
  const [outDryNext] = proc.process(b5, bypassParams)
  assert.equal(outDryNext, b5, 'subsequent dry block after exit fade must be zero-copy passthrough')

  pass('1. Zero-copy bypass & crossfade', 'disabled/bypass/wet=0 exact identity, 64-frame dry<->wet fades verified')
}

// 2. Impulse response decay to < -60 dB, stereo spread decorrelation, width=0 mono wet & damping HF attenuation
{
  // Long capture (~3.4s at 48 kHz) to verify smooth decay below -60 dB
  const hallTail = captureImpulseTail({ preset: 'hall' }, { blocks: 40, blockFrames: 4096 })
  for (let i = 0; i < hallTail.length; i++) {
    assert(Number.isFinite(hallTail[i]), `Non-finite sample at ${i}`)
    assert(Math.abs(hallTail[i]) <= 1.0, `Impulse output exceeded 1.0: ${hallTail[i]}`)
  }
  const earlyPeak = peakAbs(hallTail, 2000 * 2, 16000 * 2)
  const latePeak = peakAbs(hallTail, (40 * 4096 - 4096) * 2, hallTail.length)
  assert(earlyPeak > 1e-3, `Expected audible early reverb tail, got peak=${earlyPeak}`)
  const decayDb = 20 * Math.log10(Math.max(1e-12, latePeak) / earlyPeak)
  assert(decayDb < -60, `Expected impulse tail to decay below -60 dB over 3.4s, got ${decayDb.toFixed(1)} dB`)

  // Stereo spread decorrelation with default width (95% on hall): L !== R, correlation < 0.95
  let lrMaxDiff = 0
  for (let i = 2000; i < 20000; i++) {
    const d = Math.abs(hallTail[i * 2] - hallTail[i * 2 + 1])
    if (d > lrMaxDiff) lrMaxDiff = d
  }
  const corrWide = pearsonCorrelationLR(hallTail, 2000, 20000)
  assert(lrMaxDiff > 1e-3, `Expected L !== R stereo spread in hall tail, maxDiff=${lrMaxDiff}`)
  assert(Math.abs(corrWide) < 0.95, `Expected stereo decorrelation |corr| < 0.95, got ${corrWide.toFixed(4)}`)

  // width = 0 produces exact mono wet tail (L === R)
  const monoTail = captureImpulseTail({ preset: 'hall', width: 0 }, { blocks: 8, blockFrames: 4096 })
  let monoDiff = 0
  for (let i = 100; i < 8 * 4096; i++) {
    const d = Math.abs(monoTail[i * 2] - monoTail[i * 2 + 1])
    if (d > monoDiff) monoDiff = d
  }
  assert(monoDiff < 1e-6, `Expected width=0 wet tail to be exact mono, got max L-R diff=${monoDiff}`)

  // High damping (0.85) strongly attenuates 8kHz tail energy while preserving 250Hz warmth
  const loBright = measureToneTailEnergy(250, { preset: 'hall', damping: 0.1 })
  const hiBright = measureToneTailEnergy(8000, { preset: 'hall', damping: 0.1 })
  const loDark = measureToneTailEnergy(250, { preset: 'hall', damping: 0.85 })
  const hiDark = measureToneTailEnergy(8000, { preset: 'hall', damping: 0.85 })
  const brightHf = hiBright / loBright
  const darkHf = hiDark / loDark
  assert(Math.abs(loDark / loBright - 1) < 0.15, `Expected 250Hz warmth preserved under damping, ratio=${(loDark / loBright).toFixed(3)}`)
  assert(darkHf < brightHf * 0.45, `Expected damping=0.85 8kHz/250Hz tail ratio (${darkHf.toFixed(4)}) < 0.45x damping=0.10 (${brightHf.toFixed(4)})`)

  pass(
    '2. Impulse decay, stereo & damping',
    `decay=${decayDb.toFixed(1)}dB (<-60dB), corrWide=${corrWide.toFixed(3)}, monoDiff=${monoDiff.toExponential(1)}, 8kHz/250Hz ${brightHf.toFixed(2)}->${darkHf.toFixed(2)}`,
  )
}

// 3. 5 Curated Presets Distinctness (studio < livehouse < ktv < hall) & Pre-Delay Onset Accuracy (±2 samples)
{
  const eStudio = energyStereo(captureImpulseTail({ preset: 'studio' }, { blocks: 12 }), 100)
  const eLive = energyStereo(captureImpulseTail({ preset: 'livehouse' }, { blocks: 12 }), 100)
  const eKtv = energyStereo(captureImpulseTail({ preset: 'ktv' }, { blocks: 12 }), 100)
  const eHall = energyStereo(captureImpulseTail({ preset: 'hall' }, { blocks: 12 }), 100)

  assert(eStudio > 1e-5, `studio tail energy too small: ${eStudio}`)
  assert(eStudio < eLive, `Expected studio (${eStudio}) < livehouse (${eLive})`)
  assert(eLive < eKtv, `Expected livehouse (${eLive}) < ktv (${eKtv})`)
  assert(eKtv < eHall, `Expected ktv (${eKtv}) < hall (${eHall})`)

  // Pre-delay onset accuracy at 48 kHz and 44.1 kHz
  for (const sr of [48000, 44100]) {
    const tail0 = captureImpulseTail({ preset: 'livehouse', preDelayMs: 0 }, { blocks: 2, blockFrames: 4096, sampleRate: sr })
    const onset0 = findFirstWetSample(tail0)
    assert(onset0 > 0, `Could not find wet onset at preDelay=0 @ ${sr}Hz`)
    for (const ms of [20, 40]) {
      const tailMs = captureImpulseTail({ preset: 'livehouse', preDelayMs: ms }, { blocks: 2, blockFrames: 4096, sampleRate: sr })
      const onsetMs = findFirstWetSample(tailMs)
      const expectedShift = Math.round((ms * sr) / 1000)
      const actualShift = onsetMs - onset0
      assert(
        Math.abs(actualShift - expectedShift) <= 2,
        `preDelay=${ms}ms @ ${sr}Hz: expected shift ${expectedShift}, got ${actualShift}`,
      )
    }
  }

  pass(
    '3. Presets & pre-delay',
    `tailEnergy studio(${eStudio.toFixed(4)}) < live(${eLive.toFixed(4)}) < ktv(${eKtv.toFixed(4)}) < hall(${eHall.toFixed(4)}), preDelay onset exact (±0..2 samples @ 44.1/48kHz)`,
  )
}

// 4. BIBO Stability & Soft Limiter Peak Bound (100 blocks max roomSize=0.92/wet=80% + hot overload <= 1.0)
{
  const procBibo = createReverbProcessor()
  const maxReverbParams = settingsToParameters(
    { enabled: true, wet: 80, roomSize: 0.92, damping: 0.1, preDelayMs: 30, width: 100, limiter: true },
    true,
  )
  let biboPeak = 0
  for (let b = 0; b < 100; b++) {
    const input = makeSine(440, 4096, { amplitude: 2.0, startSample: b * 4096 })
    const [out] = procBibo.process(input, maxReverbParams)
    for (let i = 0; i < out.data.length; i++) {
      const v = out.data[i]
      assert(Number.isFinite(v), `Non-finite output at block ${b}, sample ${i}`)
      const a = Math.abs(v)
      assert(a <= 1.0, `Limiter peak exceeded 1.0: ${v} at block ${b}`)
      if (a > biboPeak) biboPeak = a
    }
  }
  assert(biboPeak > 0.89 && biboPeak <= 1.0, `Expected BIBO stress peak in (0.89, 1.0], got ${biboPeak}`)

  // Hot +9.5 dBFS overload (amplitude 3.0, hall) engages C1 soft limiter strictly within (0.95, 1.0]
  const procLim = createReverbProcessor()
  const procNoLim = createReverbProcessor()
  const limParams = settingsToParameters({ preset: 'hall', limiter: true }, true)
  const rawParams = settingsToParameters({ preset: 'hall', limiter: false }, true)
  const hotInput = makeSine(440, 4096, { amplitude: 3.0, startSample: 0 })
  const [limOut] = procLim.process(hotInput, limParams)
  const [rawOut] = procNoLim.process(hotInput, rawParams)
  const limPeak = peakAbs(limOut.data)
  const rawPeak = peakAbs(rawOut.data)
  assert(limPeak > 0.95 && limPeak <= 1.0, `Expected soft-limited overload peak in (0.95, 1.0], got ${limPeak}`)
  assert(Number.isFinite(rawPeak) && rawPeak > 2.0, `Expected limiter=false to exceed 2.0 on 3.0 overload, got ${rawPeak}`)

  pass('4. BIBO & soft limiter', `100 stress blocks peak=${biboPeak.toFixed(4)} <= 1.0; 3.0 overload limited=${limPeak.toFixed(5)} vs unlimited=${rawPeak.toFixed(3)}`)
}

// 5. Seek Discontinuity Reset (loud burst -> contiguous tail non-zero -> seek jump silent block outputs exact 0.0)
{
  const proc = createReverbProcessor()
  const hallParams = settingsToParameters({ preset: 'hall' }, true)

  proc.process(makeSine(440, 4096, { amplitude: 0.8, startSample: 0 }), hallParams)
  const [contTail] = proc.process(makeSilence(4096, { startSample: 4096 }), hallParams)
  const contPeak = peakAbs(contTail.data)
  assert(contPeak > 1e-2, `Expected strong contiguous reverb tail before seek, got peak=${contPeak}`)

  const [postSeek] = proc.process(makeSilence(4096, { timestamp: 20.0 }), hallParams)
  const postSeekPeak = peakAbs(postSeek.data)
  assert.equal(postSeekPeak, 0, `Expected exact 0.0 after seek discontinuity reset, got ${postSeekPeak}`)

  pass('5. Seek discontinuity reset', `contiguousTailPeak=${contPeak.toFixed(4)}, postSeekPeak=${postSeekPeak}`)
}

// 6. Dynamic Sample-Rate Parity (48 kHz -> 44.1 kHz -> 48 kHz)
{
  const proc = createReverbProcessor()
  const params = settingsToParameters({ preset: 'livehouse', preDelayMs: 20 }, true)
  const [out48] = proc.process(makeImpulse(4096, { sampleRate: 48000, startSample: 0 }), params)
  const [out44] = proc.process(makeImpulse(4096, { sampleRate: 44100, startSample: 0 }), params)
  const [out48Again] = proc.process(makeImpulse(4096, { sampleRate: 48000, startSample: 0 }), params)
  assert(peakAbs(out48.data, 100) > 1e-4)
  assert(peakAbs(out44.data, 100) > 1e-4)
  assert(peakAbs(out48Again.data, 100) > 1e-4)
  assert.equal(maxAbsDiff(out48.data, out48Again.data), 0, '48kHz impulse response must be deterministic after sample-rate switch')
  pass('6. Sample-rate scaling', '48kHz <-> 44.1kHz dynamic reallocation clean & deterministic')
}

// 7. Real-Time Performance Benchmark (100 blocks of 4096 stereo frames @ 48kHz <= 8.0ms average)
{
  const proc = createReverbProcessor()
  const hallParams = settingsToParameters({ preset: 'hall', limiter: true }, true)
  const blocks = Array.from({ length: 110 }, (_, i) => makeSine(440, 4096, { amplitude: 0.35, startSample: i * 4096 }))
  // Warm up V8 JIT
  for (let i = 0; i < 10; i++) proc.process(blocks[i], hallParams)

  const times = []
  for (let i = 10; i < 110; i++) {
    const t0 = performance.now()
    proc.process(blocks[i], hallParams)
    times.push(performance.now() - t0)
  }
  const avgMs = times.reduce((a, b) => a + b, 0) / times.length
  const sorted = [...times].sort((a, b) => a - b)
  const p95Ms = sorted[Math.floor(sorted.length * 0.95)]
  const maxMs = sorted[sorted.length - 1]
  assert(avgMs <= 8.0, `Performance gate exceeded: avg=${avgMs.toFixed(2)}ms > 8.0ms`)
  pass('7. Perf benchmark', `100x4096 stereo blocks @ 48kHz: avg=${avgMs.toFixed(2)}ms, p95=${p95Ms.toFixed(2)}ms, max=${maxMs.toFixed(2)}ms (gate <= 8.0ms)`)
}

// 8. 4-Plugin Multi-Stage DAG Composition: separation(200) -> pitch(250) -> equalizer(300) -> reverb(350)
{
  const { compilePlans } = await importTsModule('apps/web/src/playback/planner.ts')
  const { WebGraph } = await importTsModule('apps/web/src/playback/graph.ts')

  const sepSelection = {
    pluginId: 'org.miaobb.separation',
    nodeId: 'mix',
    instanceId: 'sep-1',
    parameters: { 0: 1, 1: 1, 2: 1, 3: 0 },
  }
  const pitchSelection = {
    pluginId: 'org.miaobb.pitch',
    nodeId: 'pitch',
    instanceId: 'pitch-1',
    parameters: pitchSettingsToParameters(PITCH_DEFAULTS, true),
  }
  const eqSelection = {
    pluginId: 'org.miaobb.equalizer',
    nodeId: 'eq',
    instanceId: 'eq-1',
    parameters: eqSettingsToParameters(EQ_PRESETS.flat, true),
  }
  const reverbSelection = {
    pluginId: 'org.miaobb.reverb',
    nodeId: 'reverb',
    instanceId: 'reverb-1',
    parameters: settingsToParameters({ preset: 'bypass' }, true),
  }

  const sepPlan = {
    nodes: [{ id: 'stems', nodeId: 'stems' }, { id: 'blend', nodeId: 'blend' }],
    edges: [
      { from: { node: 'stems', port: 0 }, to: { node: 'blend', port: 0 } },
      { from: { node: 'stems', port: 1 }, to: { node: 'blend', port: 1 } },
    ],
    inputs: [{ kind: 'audio', to: { node: 'stems', port: 0 } }],
    outputs: [{ kind: 'audio', from: { node: 'blend', port: 0 } }],
    order: { stage: 200 },
  }
  const pitchPlan = pitchPlugin.createPlan({}, pitchSelection)
  const eqPlan = equalizerPlugin.createPlan({}, eqSelection)
  const reverbPlan = reverbPlugin.createPlan({}, reverbSelection)
  assert.equal(pitchPlan.order?.stage, 250)
  assert.equal(eqPlan.order?.stage, 300)
  assert.equal(reverbPlan.order?.stage, 350)

  // Deliberately scramble input order: [reverb(350), equalizer(300), pitch(250), separation(200)]
  const compiled = compilePlans([
    { selection: reverbSelection, plan: reverbPlan },
    { selection: eqSelection, plan: eqPlan },
    { selection: pitchSelection, plan: pitchPlan },
    { selection: sepSelection, plan: sepPlan },
  ])
  assert.deepEqual(
    compiled.selections.map((s) => s.pluginId),
    ['org.miaobb.separation', 'org.miaobb.pitch', 'org.miaobb.equalizer', 'org.miaobb.reverb'],
    'compilePlans must order separation(200) -> pitch(250) -> equalizer(300) -> reverb(350)',
  )

  let stemsRuns = 0
  let pitchRuns = 0
  let eqRuns = 0
  let reverbRuns = 0
  const sepManifest = JSON.parse(await readFile(join(root, 'plugins/separation/plugin.json'), 'utf8'))
  const pitchManifest = JSON.parse(await readFile(join(root, 'plugins/pitch/plugin.json'), 'utf8'))
  const eqManifest = JSON.parse(await readFile(join(root, 'plugins/equalizer/plugin.json'), 'utf8'))
  const reverbManifest = JSON.parse(await readFile(join(root, 'plugins/reverb/plugin.json'), 'utf8'))

  const pitchNodeImpl = pitchPlugin.createNode('pitch', { configuration: {} }, {})
  const eqNodeImpl = equalizerPlugin.createNode('eq', { configuration: {} }, {})
  const reverbNodeImpl = reverbPlugin.createNode('reverb', { configuration: {} }, {})

  const graphNodes = compiled.nodes.map((entry) => {
    if (entry.selection.instanceId === 'sep-1/stems') {
      return {
        selection: entry.selection,
        descriptor: sepManifest.nodes.find((n) => n.id === 'stems'),
        node: {
          process([input]) {
            stemsRuns++
            const half = Float32Array.from(input.data, (v) => v * 0.5)
            return [{ ...input, data: half }, { ...input, data: new Float32Array(half) }]
          },
        },
      }
    }
    if (entry.selection.instanceId === 'sep-1/blend') {
      return {
        selection: entry.selection,
        descriptor: sepManifest.nodes.find((n) => n.id === 'blend'),
        node: {
          process([vocals, backing], parameters) {
            const v = parameters[0] ?? 1
            const b = parameters[1] ?? 1
            const data = new Float32Array(vocals.data.length)
            for (let i = 0; i < data.length; i++) data[i] = vocals.data[i] * v + backing.data[i] * b
            return [{ ...vocals, data }]
          },
        },
      }
    }
    if (entry.selection.pluginId === 'org.miaobb.pitch') {
      return {
        selection: entry.selection,
        descriptor: pitchManifest.nodes[0],
        node: {
          process(inputs, params, signal) {
            pitchRuns++
            return pitchNodeImpl.process(inputs, params, signal)
          },
          dispose: pitchNodeImpl.dispose,
        },
      }
    }
    if (entry.selection.pluginId === 'org.miaobb.equalizer') {
      return {
        selection: entry.selection,
        descriptor: eqManifest.nodes[0],
        node: {
          process(inputs, params, signal) {
            eqRuns++
            return eqNodeImpl.process(inputs, params, signal)
          },
          dispose: eqNodeImpl.dispose,
        },
      }
    }
    return {
      selection: entry.selection,
      descriptor: reverbManifest.nodes[0],
      node: {
        process(inputs, params, signal) {
          reverbRuns++
          return reverbNodeImpl.process(inputs, params, signal)
        },
        dispose: reverbNodeImpl.dispose,
      },
    }
  })

  const graph = new WebGraph(graphNodes, compiled.edges)
  const blockFrames = 1920
  const totalBlocks = 10
  // First 5 blocks carry 440Hz tone, final 5 blocks are silence so we can verify reverb tail persistence!
  const windowData = new Float32Array(blockFrames * totalBlocks * 2)
  const omega = (2 * Math.PI * 440) / SAMPLE_RATE
  for (let i = 0; i < blockFrames * 5; i++) {
    const s = 0.25 * Math.sin(omega * i)
    windowData[i * 2] = s
    windowData[i * 2 + 1] = s
  }
  const windowPacket = {
    kind: 'audio',
    timestamp: 0,
    sampleRate: SAMPLE_RATE,
    channels: 2,
    frames: blockFrames * totalBlocks,
    data: windowData,
  }

  const deliver = await graph.audioWindow(windowPacket)
  assert.equal(stemsRuns, 1, 'separation/stems must precompute exactly once')

  // Block 0: neutral pitch, flat EQ, bypass reverb
  await deliver(0, blockFrames)

  // Live-mutate pitch (+5st), EQ (+6dB @ 500Hz), and reverb (hall) without re-running stems!
  const pitchEntry = graphNodes.find((n) => n.selection.pluginId === 'org.miaobb.pitch')
  const eqEntry = graphNodes.find((n) => n.selection.pluginId === 'org.miaobb.equalizer')
  const reverbEntry = graphNodes.find((n) => n.selection.pluginId === 'org.miaobb.reverb')
  pitchEntry.selection.parameters = pitchSettingsToParameters({ semitones: 5, cents: 0, leveling: false, limiter: true }, true)
  eqEntry.selection.parameters = eqSettingsToParameters({ bands: [0, 0, 0, 0, 6, 0, 0, 0, 0, 0] }, true)
  reverbEntry.selection.parameters = settingsToParameters({ preset: 'hall' }, true)

  let silentTailChunk = null
  for (let b = 1; b < totalBlocks; b++) {
    const chunk = await deliver(b * blockFrames, blockFrames)
    for (let i = 0; i < chunk.data.length; i++) {
      assert(Number.isFinite(chunk.data[i]), 'Non-finite output in 4-plugin DAG')
      assert(Math.abs(chunk.data[i]) <= 1.0, `4-plugin DAG peak exceeded 1.0: ${chunk.data[i]}`)
    }
    if (b === 7) silentTailChunk = chunk
  }

  assert.equal(stemsRuns, 1, `Expected separation/stems to run once (0 re-inference), ran ${stemsRuns} times`)
  assert.equal(pitchRuns, totalBlocks)
  assert.equal(eqRuns, totalBlocks)
  assert.equal(reverbRuns, totalBlocks)

  // Verify silent tail block still carries lush stereo-decorrelated reverb tail (L !== R)
  const tailPeak = peakAbs(silentTailChunk.data)
  let tailLrDiff = 0
  for (let i = 0; i < silentTailChunk.frames; i++) {
    const d = Math.abs(silentTailChunk.data[i * 2] - silentTailChunk.data[i * 2 + 1])
    if (d > tailLrDiff) tailLrDiff = d
  }
  assert(tailPeak > 1e-3, `Expected audible reverb tail on silent post-tone block, got peak=${tailPeak}`)
  assert(tailLrDiff > 1e-4, `Expected stereo decorrelated reverb tail in 4-plugin DAG, got L-R diff=${tailLrDiff}`)
  await graph.dispose()

  pass(
    '8. 4-Plugin DAG',
    `order=separation(200)->pitch(250)->equalizer(300)->reverb(350), stemsRuns=${stemsRuns}, tailPeak=${tailPeak.toFixed(4)}, stereoDiff=${tailLrDiff.toFixed(4)}`,
  )
}

// 9. .mbplugin Archive Integrity, SHA-256, auditBoxModel zero box-sizing, var(--error) & UXO #1 Contract
{
  const archivePath = join(root, 'target/plugins/web/org.miaobb.reverb-1.0.0-web.mbplugin')
  const rawArchive = await readFile(archivePath)
  const archiveSha256 = createHash('sha256').update(rawArchive).digest('hex')
  const entries = unzipSync(new Uint8Array(rawArchive))

  assert(entries['manifest.json'], 'manifest.json missing from archive')
  assert(entries['index.mjs'], 'index.mjs missing from archive')
  assert(entries['panel.html'], 'panel.html missing from archive')

  const manifest = JSON.parse(new TextDecoder().decode(entries['manifest.json']))
  assert.equal(manifest.manifestVersion, 2)
  assert.equal(manifest.id, 'org.miaobb.reverb')
  assert.equal(manifest.version, '1.0.0')
  assert.equal(manifest.sdk, '^1.1.0')
  assert.equal(manifest.entry, 'index.mjs')
  assert.equal(manifest.ui, 'panel.html')
  assert.equal(manifest.nodes?.[0]?.id, 'reverb')
  assert.equal(manifest.nodes?.[0]?.blockFrames, 4096)

  for (const [name, expectedHash] of Object.entries(manifest.files)) {
    assert(entries[name], `Manifest references missing file: ${name}`)
    const actualHash = createHash('sha256').update(entries[name]).digest('hex')
    assert.equal(actualHash, expectedHash, `SHA-256 mismatch for ${name}`)
  }

  // Zero box-sizing violations outside canonical @miaomusic/ui styles.css
  const { auditBoxModel } = await import(join(root, 'apps/web/scripts/ui-box-model.mjs'))
  const canonicalStyles = await readFile(join(root, 'packages/ui/src/styles.css'), 'utf8')
  const panelHtml = new TextDecoder().decode(entries['panel.html'])
  assert(panelHtml.includes(canonicalStyles), 'panel.html must embed canonical @miaomusic/ui styles.css')
  const panelWithoutCanonical = panelHtml.replace(canonicalStyles, '')
  const boxViolations = auditBoxModel(panelWithoutCanonical, { canonical: false })
  assert.deepEqual(boxViolations, [], `panel.html box-model violations: ${boxViolations.join('; ')}`)
  assert(!panelHtml.includes('__PLUGIN_UI_STYLES__'), 'unreplaced __PLUGIN_UI_STYLES__ placeholder')
  assert(!panelHtml.includes('__PLUGIN_PANEL__'), 'unreplaced __PLUGIN_PANEL__ placeholder')
  assert(!panelHtml.includes('v-html'), 'panel.html must not contain v-html')

  // UXO Amendment #1 & WCAG AA Dark-Glass Error Contrast assertions
  assert(panelHtml.includes('var(--error'), 'UXO #1: #status.error must use var(--error, #b44137)')
  for (const presetId of ['bypass', 'studio', 'livehouse', 'hall', 'ktv']) {
    assert(panelHtml.includes(`data-preset="${presetId}"`), `UXO #1: missing preset button ${presetId}`)
  }
  for (const resetId of ['wet-reset', 'room-size-reset', 'damping-reset', 'pre-delay-reset', 'width-reset']) {
    assert(
      panelHtml.includes(`<button type="button" id="${resetId}"`),
      `UXO #1: ${resetId} must be a real clickable <button>`,
    )
  }
  assert(panelHtml.includes('min-height: 2.5rem'), 'UXO #1: desktop/Pad controls must be >= 2.5rem')
  assert(panelHtml.includes('min-height: 2.75rem'), 'UXO #1: phone controls must be >= 2.75rem')
  assert(panelHtml.includes('gap: .45rem') || panelHtml.includes('gap: 0.45rem'), 'UXO #1: 320px single-row preset strip gap missing')
  assert(panelHtml.includes('justify-content: space-between'), 'UXO #1: 320px preset strip justify-content missing')

  const scriptMatch = panelHtml.match(/<script type="module">([\s\S]*)<\/script>/)
  assert(scriptMatch && scriptMatch[1].length > 100, 'bundled panel.html must contain module script')
  await transform(scriptMatch[1], { loader: 'js', format: 'esm' })

  // Dynamically import bundled index.mjs and verify canonical schema RPC + clamping
  const bundledCode = new TextDecoder().decode(entries['index.mjs'])
  const bundled = await import(`data:text/javascript;base64,${Buffer.from(bundledCode).toString('base64')}`)
  const mem = new Map()
  const mockCtx = {
    id: 'org.miaobb.reverb',
    configuration: {},
    storage: {
      async get(k) { return mem.get(k) },
      async put(k, v) { mem.set(k, v) },
    },
  }
  const initial = await bundled.call('plugin.settings.get', {}, mockCtx)
  assert.deepEqual(initial, DEFAULT_SETTINGS)
  assert.equal(initial.width, 85)
  assert.equal(initial.limiter, true)

  const hallSaved = await bundled.call('plugin.settings.set', { preset: 'hall' }, mockCtx)
  assert.deepEqual(hallSaved, {
    enabled: true,
    preset: 'hall',
    wet: PRESETS.hall.wet,
    roomSize: PRESETS.hall.roomSize,
    damping: PRESETS.hall.damping,
    preDelayMs: PRESETS.hall.preDelayMs,
    width: PRESETS.hall.width,
    limiter: true,
  })

  const customClamped = await bundled.call(
    'plugin.settings.set',
    { wet: 999, roomSize: 5.0, damping: -2.0, preDelayMs: 999, width: 150, limiter: false },
    mockCtx,
  )
  assert.deepEqual(customClamped, {
    enabled: true,
    preset: 'custom',
    wet: 80,
    roomSize: 0.92,
    damping: 0.1,
    preDelayMs: 60,
    width: 100,
    limiter: false,
  })
  const reloaded = await bundled.call('plugin.settings.get', {}, mockCtx)
  assert.deepEqual(reloaded, customClamped)

  const presetsRes = await bundled.call('plugin.presets.list', {}, mockCtx)
  assert.equal(presetsRes.items.length, REVERB_PRESETS.length)
  assert.equal(presetsRes.items.length, 5)
  assert.equal(normalizeSettings({ wet: -10 }).wet, 0)
  assert.deepEqual(parametersToSettings(settingsToParameters(customClamped, true)), customClamped)
  await bundled.dispose()

  pass('9. Archive, UXO #1 & bundle', `${rawArchive.byteLength} bytes, sha256=${archiveSha256}, 0 box-sizing violations, var(--error) & canonical RPC valid`)
}

console.log(`\nALL ${results.length} REVERB PLUGIN CHECKS PASSED!`)
