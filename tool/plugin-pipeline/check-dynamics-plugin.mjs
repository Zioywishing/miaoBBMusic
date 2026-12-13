import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { performance } from 'node:perf_hooks'
import { join, resolve } from 'node:path'
import {
  DEFAULT_SETTINGS,
  DYNAMICS_PRESETS,
  PRESETS,
  createDynamicsProcessor,
  normalizeSettings,
  parametersToSettings,
  settingsToParameters,
} from '../../plugins/dynamics/web/dsp.js'
import * as dynamicsPlugin from '../../plugins/dynamics/web/index.js'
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
import * as reverbPlugin from '../../plugins/reverb/web/index.js'
import {
  settingsToParameters as reverbSettingsToParameters,
} from '../../plugins/reverb/web/dsp.js'

const root = resolve(new URL('../../', import.meta.url).pathname)
const require = createRequire(join(root, 'apps/web/package.json'))
const { build, transform } = require('esbuild')
const { unzipSync } = require('fflate')

const SAMPLE_RATE = 48000

function makeSine(
  freq,
  frames,
  {
    ampL = 0.25,
    ampR = ampL,
    sampleRate = SAMPLE_RATE,
    startSample = 0,
    timestamp = startSample / sampleRate,
  } = {},
) {
  const data = new Float32Array(frames * 2)
  const omega = (2 * Math.PI * freq) / sampleRate
  for (let i = 0; i < frames; i++) {
    const s = Math.sin(omega * (startSample + i))
    data[i * 2] = ampL * s
    data[i * 2 + 1] = ampR * s
  }
  return { kind: 'audio', timestamp, sampleRate, channels: 2, frames, data }
}

function makeImpulseLeft(frames, { amplitude = 1.0, sampleRate = SAMPLE_RATE, startSample = 0, impulseIndex = 0 } = {}) {
  const data = new Float32Array(frames * 2)
  if (impulseIndex >= 0 && impulseIndex < frames) {
    data[impulseIndex * 2] = amplitude
    data[impulseIndex * 2 + 1] = 0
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

function rmsChannel(data, startFrame, endFrame, channel = 0) {
  let sum = 0
  const count = endFrame - startFrame
  for (let i = startFrame; i < endFrame; i++) {
    const v = data[i * 2 + channel]
    sum += v * v
  }
  return Math.sqrt(sum / Math.max(1, count))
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

// 1. Exact zero-copy bypass (!enabled, preset='bypass', all-zero) & 64-frame click-free crossfade
{
  const proc = createDynamicsProcessor()
  const b0 = makeSine(440, 1920, { ampL: 0.4, startSample: 0 })

  const disabledParams = settingsToParameters({ preset: 'night', enabled: false }, false)
  const [outDisabled] = proc.process(b0, disabledParams)
  assert.equal(outDisabled, b0, 'disabled processor must return exact input reference (zero-copy)')
  assert.equal(maxAbsDiff(outDisabled.data, b0.data), 0)

  const bypassParams = settingsToParameters({ preset: 'bypass' }, true)
  const b1 = makeSine(440, 1920, { ampL: 0.4, startSample: 1920 })
  const [outBypass] = proc.process(b1, bypassParams)
  assert.equal(outBypass, b1, 'bypass preset must return exact input reference (zero-copy)')
  assert.equal(maxAbsDiff(outBypass.data, b1.data), 0)

  const allZeroParams = settingsToParameters({ compression: 0, crossfeed: 0, vocalClarity: 0 }, true)
  const b2 = makeSine(440, 1920, { ampL: 0.4, startSample: 3840 })
  const [outAllZero] = proc.process(b2, allZeroParams)
  assert.equal(outAllZero, b2, 'all-zero intensities must return exact input reference (zero-copy)')

  // Contiguous dry -> wet entry crossfade starts smoothly from exact dry sample 0
  const nightParams = settingsToParameters({ preset: 'night' }, true)
  const b3 = makeSine(440, 1920, { ampL: 0.4, startSample: 5760 })
  const [outEnterWet] = proc.process(b3, nightParams)
  assert.notEqual(outEnterWet, b3, 'entering wet must return processed buffer')
  assert.equal(outEnterWet.data[0], b3.data[0], 'dry->wet sample 0 must match dry input exactly')

  // Contiguous wet -> dry exit crossfade ramps back to dry within 64 frames, then next block is zero-copy
  const b4 = makeSine(440, 1920, { ampL: 0.4, startSample: 7680 })
  const [outExitDry] = proc.process(b4, bypassParams)
  assert.notEqual(outExitDry, b4, 'wet->dry exit block must crossfade')
  assert.equal(maxAbsDiff(outExitDry.data.subarray(128), b4.data.subarray(128)), 0)

  const b5 = makeSine(440, 1920, { ampL: 0.4, startSample: 9600 })
  const [outDryNext] = proc.process(b5, bypassParams)
  assert.equal(outDryNext, b5, 'subsequent dry block after exit fade must be zero-copy passthrough')

  pass('1. Zero-copy bypass & crossfade', 'disabled/bypass/all-zero exact identity, 64-frame dry<->wet fades verified')
}

// 2. Stereo-linked Soft-Knee Night Mode DRC (narrows -30 dBFS vs -2 dBFS gap >= 8 dB, peak <= 1.0, exact L/R balance)
{
  const drcParams = settingsToParameters({ compression: 70, crossfeed: 0, vocalClarity: 0, limiter: true }, true)
  const quietAmp = Math.SQRT2 * Math.pow(10, -30 / 20) // -30 dBFS RMS
  const loudAmp = Math.pow(10, -2 / 20) // -2 dBFS peak (~-5 dBFS RMS)

  const measureSteady = (ampL, ampR = ampL) => {
    const proc = createDynamicsProcessor()
    let last = null
    let peak = 0
    for (let b = 0; b < 6; b++) {
      const [out] = proc.process(makeSine(440, 4096, { ampL, ampR, startSample: b * 4096 }), drcParams)
      for (let i = 0; i < out.data.length; i++) {
        assert(Number.isFinite(out.data[i]), 'Non-finite DRC output')
        const a = Math.abs(out.data[i])
        assert(a <= 1.0, `DRC peak exceeded 1.0: ${out.data[i]}`)
        if (a > peak) peak = a
      }
      last = out
    }
    return {
      rmsL: rmsChannel(last.data, 1024, 4096, 0),
      rmsR: rmsChannel(last.data, 1024, 4096, 1),
      peak,
    }
  }

  const quietRes = measureSteady(quietAmp)
  const loudRes = measureSteady(loudAmp)
  const inGapDb = 20 * Math.log10(loudAmp / quietAmp)
  const outGapDb = 20 * Math.log10(loudRes.rmsL / quietRes.rmsL)
  const narrowedDb = inGapDb - outGapDb
  assert(narrowedDb >= 8.0, `Expected DRC to narrow level gap by >= 8.0 dB, got ${narrowedDb.toFixed(2)} dB`)

  // Stereo-linked image preservation: asymmetric L=0.6, R=0.2 (3.00x ratio)
  const asymRes = measureSteady(0.6, 0.2)
  const lrRatio = asymRes.rmsL / asymRes.rmsR
  assert(Math.abs(lrRatio - 3.0) < 0.02, `Stereo-linked DRC shifted L/R balance: expected 3.00, got ${lrRatio.toFixed(4)}`)

  pass(
    '2. Night Mode DRC',
    `gap ${inGapDb.toFixed(1)}dB -> ${outGapDb.toFixed(1)}dB (narrowed ${narrowedDb.toFixed(1)}dB >= 8dB), peak=${loudRes.peak.toFixed(4)}, L/R ratio=${lrRatio.toFixed(4)}`,
  )
}

// 3. Canonical Bauer BS2B Headphone Crossfeed (300Hz bleed, 6kHz head-shadow < 0.35x, 250us ITD, mono unity ±0.3dB)
{
  const xfParams = settingsToParameters({ compression: 0, crossfeed: 100, vocalClarity: 0, limiter: true }, true)

  const measureBleed = (freq) => {
    const proc = createDynamicsProcessor()
    let last = null
    for (let b = 0; b < 3; b++) {
      const [out] = proc.process(makeSine(freq, 4096, { ampL: 0.4, ampR: 0, startSample: b * 4096 }), xfParams)
      last = out
    }
    const rmsL = rmsChannel(last.data, 1024, 4096, 0)
    const rmsR = rmsChannel(last.data, 1024, 4096, 1)
    return { rmsL, rmsR, bleedRatio: rmsR / rmsL }
  }

  const low = measureBleed(300)
  const high = measureBleed(6000)
  assert(low.bleedRatio > 0.25, `Expected strong 300Hz BS2B crossfeed into R (>0.25), got ${low.bleedRatio.toFixed(4)}`)
  assert(
    high.bleedRatio < low.bleedRatio * 0.35,
    `Expected 6kHz head-shadow rolloff (${high.bleedRatio.toFixed(4)}) < 0.35x 300Hz (${low.bleedRatio.toFixed(4)})`,
  )

  // Verify 250us ITD onset delay in contralateral R channel (~12 samples @ 48kHz)
  const itdProc = createDynamicsProcessor()
  const [impOut] = itdProc.process(makeImpulseLeft(256, { sampleRate: 48000, impulseIndex: 20 }), xfParams)
  let firstR = -1
  for (let i = 0; i < 256; i++) {
    if (Math.abs(impOut.data[i * 2 + 1]) > 1e-6) {
      firstR = i
      break
    }
  }
  const itdShift = firstR - 20
  assert(Math.abs(itdShift - 12) <= 1, `Expected 250us ITD ~12 samples @ 48kHz, got ${itdShift}`)

  // Mono unity gain at low frequency (150 Hz within ±0.3 dB)
  const monoProc = createDynamicsProcessor()
  const monoIn = makeSine(150, 4096, { ampL: 0.35, ampR: 0.35, startSample: 0 })
  monoProc.process(monoIn, xfParams)
  const monoIn2 = makeSine(150, 4096, { ampL: 0.35, ampR: 0.35, startSample: 4096 })
  const [monoOut2] = monoProc.process(monoIn2, xfParams)
  const inRms = rmsChannel(monoIn2.data, 1024, 4096, 0)
  const outRms = rmsChannel(monoOut2.data, 1024, 4096, 0)
  const monoDeltaDb = 20 * Math.log10(outRms / inRms)
  assert(Math.abs(monoDeltaDb) <= 0.3, `Expected BS2B mono low-freq unity within ±0.3 dB, got ${monoDeltaDb.toFixed(3)} dB`)

  pass(
    '3. Bauer BS2B crossfeed',
    `300Hz bleed=${low.bleedRatio.toFixed(3)}, 6kHz=${high.bleedRatio.toFixed(3)} (${(high.bleedRatio / low.bleedRatio).toFixed(2)}x), ITD=${itdShift}smp, monoDelta=${monoDeltaDb.toFixed(3)}dB`,
  )
}

// 4. Vocal Clarity 3 kHz Presence Bell (+3.0..+4.5 dB @ 3kHz, ±0.5 dB @ 200Hz)
{
  const clarityParams = settingsToParameters({ compression: 0, crossfeed: 0, vocalClarity: 100, limiter: true }, true)
  const measureGainDb = (freq) => {
    const proc = createDynamicsProcessor()
    const in0 = makeSine(freq, 4096, { ampL: 0.25, startSample: 0 })
    proc.process(in0, clarityParams)
    const in1 = makeSine(freq, 4096, { ampL: 0.25, startSample: 4096 })
    const [out1] = proc.process(in1, clarityParams)
    const inRms = rmsChannel(in1.data, 1024, 4096, 0)
    const outRms = rmsChannel(out1.data, 1024, 4096, 0)
    return 20 * Math.log10(outRms / inRms)
  }

  const boost3k = measureGainDb(3000)
  const delta200 = measureGainDb(200)
  assert(boost3k >= 3.0 && boost3k <= 4.5, `Expected 3kHz clarity boost in [3.0, 4.5] dB, got ${boost3k.toFixed(2)} dB`)
  assert(Math.abs(delta200) <= 0.5, `Expected 200Hz untouched within ±0.5 dB, got ${delta200.toFixed(2)} dB`)

  pass('4. Vocal Clarity 3kHz EQ', `3kHz=+${boost3k.toFixed(2)}dB, 200Hz=${delta200 >= 0 ? '+' : ''}${delta200.toFixed(2)}dB`)
}

// 5. Soft Limiter Safety on +9.5 dBFS Overload (<= 1.0, 0 NaN/Infinity)
{
  const procLim = createDynamicsProcessor()
  const procNoLim = createDynamicsProcessor()
  const limParams = settingsToParameters({ compression: 0, crossfeed: 35, vocalClarity: 50, limiter: true }, true)
  const rawParams = settingsToParameters({ compression: 0, crossfeed: 35, vocalClarity: 50, limiter: false }, true)
  const hot = makeSine(1000, 4096, { ampL: 3.0, startSample: 0 })
  const [limOut] = procLim.process(hot, limParams)
  const [rawOut] = procNoLim.process(hot, rawParams)
  for (let i = 0; i < limOut.data.length; i++) {
    assert(Number.isFinite(limOut.data[i]), 'Non-finite limiter output')
    assert(Math.abs(limOut.data[i]) <= 1.0, `Limiter peak exceeded 1.0: ${limOut.data[i]}`)
  }
  const limPeak = peakAbs(limOut.data)
  const rawPeak = peakAbs(rawOut.data)
  assert(limPeak > 0.95 && limPeak <= 1.0, `Expected soft-limited peak in (0.95, 1.0], got ${limPeak}`)
  assert(Number.isFinite(rawPeak) && rawPeak > 2.0, `Expected unlimited peak > 2.0, got ${rawPeak}`)

  pass('5. Soft safety limiter', `3.0 overload limited=${limPeak.toFixed(5)} <= 1.0 vs unlimited=${rawPeak.toFixed(3)}`)
}

// 6. Seek Discontinuity Flush (loud burst -> seek jump -> silent block outputs exact 0.0)
{
  const proc = createDynamicsProcessor()
  const fullParams = settingsToParameters({ compression: 80, crossfeed: 100, vocalClarity: 100, limiter: true }, true)
  proc.process(makeSine(1000, 4096, { ampL: 0.8, ampR: 0.1, startSample: 0 }), fullParams)
  const [contTail] = proc.process(makeSilence(4096, { startSample: 4096 }), fullParams)
  assert(peakAbs(contTail.data) > 1e-4, 'Expected contiguous ITD/LPF/IIR tail before seek')

  const [postSeek] = proc.process(makeSilence(4096, { timestamp: 20.0 }), fullParams)
  const postSeekPeak = peakAbs(postSeek.data)
  assert.equal(postSeekPeak, 0, `Expected exact 0.0 after seek discontinuity reset, got ${postSeekPeak}`)

  pass('6. Seek discontinuity flush', `contiguousTailPeak=${peakAbs(contTail.data).toFixed(5)}, postSeekPeak=${postSeekPeak}`)
}

// 7. Dynamic Sample-Rate Scaling Determinism (48kHz -> 44.1kHz -> 48kHz)
{
  const proc = createDynamicsProcessor()
  const params = settingsToParameters({ preset: 'headphone' }, true)
  const [out48] = proc.process(makeSine(1000, 2048, { ampL: 0.4, ampR: 0.1, sampleRate: 48000, startSample: 0 }), params)
  const [out44] = proc.process(makeImpulseLeft(256, { sampleRate: 44100, impulseIndex: 20 }), params)
  let firstR44 = -1
  for (let i = 0; i < 256; i++) {
    if (Math.abs(out44.data[i * 2 + 1]) > 1e-6) {
      firstR44 = i
      break
    }
  }
  assert(Math.abs((firstR44 - 20) - 11) <= 1, `Expected 250us ITD ~11 samples @ 44.1kHz, got ${firstR44 - 20}`)
  const [out48Again] = proc.process(makeSine(1000, 2048, { ampL: 0.4, ampR: 0.1, sampleRate: 48000, startSample: 0 }), params)
  assert.equal(maxAbsDiff(out48.data, out48Again.data), 0, '48kHz output must be deterministic after sample-rate switch')

  pass('7. Sample-rate determinism', `48kHz<->44.1kHz exact deterministic, 44.1kHz ITD=${firstR44 - 20}smp`)
}

// 8. Real-Time Performance Benchmark (100x4096 stereo blocks @ 48kHz <= 2.0ms average)
{
  const proc = createDynamicsProcessor()
  const fullParams = settingsToParameters({ compression: 70, crossfeed: 80, vocalClarity: 75, limiter: true }, true)
  const blocks = Array.from({ length: 110 }, (_, i) => makeSine(440, 4096, { ampL: 0.35, ampR: 0.25, startSample: i * 4096 }))
  for (let i = 0; i < 10; i++) proc.process(blocks[i], fullParams)

  const times = []
  for (let i = 10; i < 110; i++) {
    const t0 = performance.now()
    proc.process(blocks[i], fullParams)
    times.push(performance.now() - t0)
  }
  const avgMs = times.reduce((a, b) => a + b, 0) / times.length
  const sorted = [...times].sort((a, b) => a - b)
  const p95Ms = sorted[Math.floor(sorted.length * 0.95)]
  const maxMs = sorted[sorted.length - 1]
  assert(avgMs <= 2.0, `Performance gate exceeded: avg=${avgMs.toFixed(2)}ms > 2.0ms`)

  pass('8. Perf benchmark', `100x4096 stereo blocks @ 48kHz: avg=${avgMs.toFixed(2)}ms, p95=${p95Ms.toFixed(2)}ms, max=${maxMs.toFixed(2)}ms (gate <= 2.0ms)`)
}

// 9. 5-Plugin Master DAG (separation 200 -> pitch 250 -> equalizer 300 -> dynamics 325 -> reverb 350) + Archive & UXO #1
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
  const dynamicsSelection = {
    pluginId: 'org.miaobb.dynamics',
    nodeId: 'dynamics',
    instanceId: 'dyn-1',
    parameters: settingsToParameters({ preset: 'bypass' }, true),
  }
  const reverbSelection = {
    pluginId: 'org.miaobb.reverb',
    nodeId: 'reverb',
    instanceId: 'reverb-1',
    parameters: reverbSettingsToParameters({ preset: 'bypass' }, true),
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
  const dynamicsPlan = dynamicsPlugin.createPlan({}, dynamicsSelection)
  const reverbPlan = reverbPlugin.createPlan({}, reverbSelection)

  assert.deepEqual(
    [sepPlan.order?.stage, pitchPlan.order?.stage, eqPlan.order?.stage, dynamicsPlan.order?.stage, reverbPlan.order?.stage],
    [200, 250, 300, 325, 350],
  )

  // Deliberately scramble ALL 5 plugins
  const compiled = compilePlans([
    { selection: reverbSelection, plan: reverbPlan },
    { selection: eqSelection, plan: eqPlan },
    { selection: dynamicsSelection, plan: dynamicsPlan },
    { selection: sepSelection, plan: sepPlan },
    { selection: pitchSelection, plan: pitchPlan },
  ])
  assert.deepEqual(
    compiled.selections.map((s) => s.pluginId),
    [
      'org.miaobb.separation',
      'org.miaobb.pitch',
      'org.miaobb.equalizer',
      'org.miaobb.dynamics',
      'org.miaobb.reverb',
    ],
    'compilePlans must order separation(200) -> pitch(250) -> equalizer(300) -> dynamics(325) -> reverb(350)',
  )

  let stemsRuns = 0
  let pitchRuns = 0
  let eqRuns = 0
  let dynamicsRuns = 0
  let reverbRuns = 0
  const sepManifest = JSON.parse(await readFile(join(root, 'plugins/separation/plugin.json'), 'utf8'))
  const pitchManifest = JSON.parse(await readFile(join(root, 'plugins/pitch/plugin.json'), 'utf8'))
  const eqManifest = JSON.parse(await readFile(join(root, 'plugins/equalizer/plugin.json'), 'utf8'))
  const dynManifest = JSON.parse(await readFile(join(root, 'plugins/dynamics/plugin.json'), 'utf8'))
  const revManifest = JSON.parse(await readFile(join(root, 'plugins/reverb/plugin.json'), 'utf8'))

  const pitchNodeImpl = pitchPlugin.createNode('pitch', { configuration: {} }, {})
  const eqNodeImpl = equalizerPlugin.createNode('eq', { configuration: {} }, {})
  const dynNodeImpl = dynamicsPlugin.createNode('dynamics', { configuration: {} }, {})
  const revNodeImpl = reverbPlugin.createNode('reverb', { configuration: {} }, {})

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
    if (entry.selection.pluginId === 'org.miaobb.dynamics') {
      return {
        selection: entry.selection,
        descriptor: dynManifest.nodes[0],
        node: {
          process(inputs, params, signal) {
            dynamicsRuns++
            return dynNodeImpl.process(inputs, params, signal)
          },
          dispose: dynNodeImpl.dispose,
        },
      }
    }
    return {
      selection: entry.selection,
      descriptor: revManifest.nodes[0],
      node: {
        process(inputs, params, signal) {
          reverbRuns++
          return revNodeImpl.process(inputs, params, signal)
        },
        dispose: revNodeImpl.dispose,
      },
    }
  })

  const graph = new WebGraph(graphNodes, compiled.edges)
  const blockFrames = 1920
  const totalBlocks = 10
  const windowData = new Float32Array(blockFrames * totalBlocks * 2)
  const omega = (2 * Math.PI * 440) / SAMPLE_RATE
  for (let i = 0; i < blockFrames * 5; i++) {
    const s = 0.25 * Math.sin(omega * i)
    windowData[i * 2] = s
    windowData[i * 2 + 1] = s * 0.5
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

  await deliver(0, blockFrames)

  const pitchEntry = graphNodes.find((n) => n.selection.pluginId === 'org.miaobb.pitch')
  const eqEntry = graphNodes.find((n) => n.selection.pluginId === 'org.miaobb.equalizer')
  const dynEntry = graphNodes.find((n) => n.selection.pluginId === 'org.miaobb.dynamics')
  const revEntry = graphNodes.find((n) => n.selection.pluginId === 'org.miaobb.reverb')

  pitchEntry.selection.parameters = pitchSettingsToParameters({ semitones: 2, cents: 0, leveling: false, limiter: true }, true)
  eqEntry.selection.parameters = eqSettingsToParameters({ bands: [0, 0, 0, 0, 4, 0, 0, 0, 0, 0] }, true)
  dynEntry.selection.parameters = settingsToParameters({ preset: 'night' }, true)
  revEntry.selection.parameters = reverbSettingsToParameters({ preset: 'hall' }, true)

  let silentTailChunk = null
  for (let b = 1; b < totalBlocks; b++) {
    const chunk = await deliver(b * blockFrames, blockFrames)
    for (let i = 0; i < chunk.data.length; i++) {
      assert(Number.isFinite(chunk.data[i]), 'Non-finite output in 5-plugin DAG')
      assert(Math.abs(chunk.data[i]) <= 1.0, `5-plugin DAG peak exceeded 1.0: ${chunk.data[i]}`)
    }
    if (b === 7) silentTailChunk = chunk
  }

  assert.equal(stemsRuns, 1, `Expected stemsRuns=1 (0 GPU re-inference), got ${stemsRuns}`)
  assert.equal(pitchRuns, totalBlocks)
  assert.equal(eqRuns, totalBlocks)
  assert.equal(dynamicsRuns, totalBlocks)
  assert.equal(reverbRuns, totalBlocks)

  const tailPeak = peakAbs(silentTailChunk.data)
  assert(tailPeak > 1e-3, `Expected audible reverb tail downstream of dynamics(325), got peak=${tailPeak}`)
  await graph.dispose()

  // Archive Integrity, SHA-256, auditBoxModel zero box-sizing, var(--error) & UXO #1 Contract
  const archivePath = join(root, 'target/plugins/web/org.miaobb.dynamics-1.0.0-web.mbplugin')
  const rawArchive = await readFile(archivePath)
  const archiveSha256 = createHash('sha256').update(rawArchive).digest('hex')
  const entries = unzipSync(new Uint8Array(rawArchive))

  assert(entries['manifest.json'], 'manifest.json missing from archive')
  assert(entries['index.mjs'], 'index.mjs missing from archive')
  assert(entries['panel.html'], 'panel.html missing from archive')

  const manifest = JSON.parse(new TextDecoder().decode(entries['manifest.json']))
  assert.equal(manifest.manifestVersion, 2)
  assert.equal(manifest.id, 'org.miaobb.dynamics')
  assert.equal(manifest.version, '1.0.0')
  assert.equal(manifest.sdk, '^1.1.0')
  assert.equal(manifest.entry, 'index.mjs')
  assert.equal(manifest.ui, 'panel.html')
  assert.equal(manifest.nodes?.[0]?.id, 'dynamics')
  assert.equal(manifest.nodes?.[0]?.blockFrames, 4096)

  for (const [name, expectedHash] of Object.entries(manifest.files)) {
    assert(entries[name], `Manifest references missing file: ${name}`)
    const actualHash = createHash('sha256').update(entries[name]).digest('hex')
    assert.equal(actualHash, expectedHash, `SHA-256 mismatch for ${name}`)
  }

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

  // UXO Amendment #1 assertions
  assert(panelHtml.includes('var(--error'), 'UXO #1: #status.error must use var(--error, #b44137)')
  assert(panelHtml.includes('.preset-tabs .preset-tab'), 'UXO #1: explicit .preset-tabs .preset-tab { border: 0; } selector missing')
  for (const [id, label] of [['bypass', '直通'], ['night', '深夜听歌'], ['headphone', '耳机护耳'], ['clarity', '清晰人声']]) {
    assert(panelHtml.includes(`data-preset="${id}">${label}</button>`), `UXO #1: missing canonical preset ${id}:${label}`)
  }
  for (const resetId of ['compression-reset', 'crossfeed-reset', 'vocal-clarity-reset']) {
    assert(
      panelHtml.includes(`<button type="button" id="${resetId}"`),
      `UXO #1: ${resetId} must be a real clickable <button>`,
    )
  }
  assert(panelHtml.includes('min-height: 2.5rem'), 'UXO #1: desktop/Pad controls must be >= 2.5rem')
  assert(panelHtml.includes('min-height: 2.75rem'), 'UXO #1: phone controls must be >= 2.75rem')
  assert(panelHtml.includes('gap: .6rem') || panelHtml.includes('gap: 0.6rem'), 'UXO #1: 288px single-row preset strip gap missing')
  assert(panelHtml.includes('justify-content: space-between'), 'UXO #1: 288px preset strip justify-content missing')

  const scriptMatch = panelHtml.match(/<script type="module">([\s\S]*)<\/script>/)
  assert(scriptMatch && scriptMatch[1].length > 100, 'bundled panel.html must contain module script')
  await transform(scriptMatch[1], { loader: 'js', format: 'esm' })

  // Dynamically import bundled index.mjs and verify canonical RPC schema + clamping
  const bundledCode = new TextDecoder().decode(entries['index.mjs'])
  const bundled = await import(`data:text/javascript;base64,${Buffer.from(bundledCode).toString('base64')}`)
  const mem = new Map()
  const mockCtx = {
    id: 'org.miaobb.dynamics',
    configuration: {},
    storage: {
      async get(k) { return mem.get(k) },
      async put(k, v) { mem.set(k, v) },
    },
  }
  const initial = await bundled.call('plugin.settings.get', {}, mockCtx)
  assert.deepEqual(initial, DEFAULT_SETTINGS)
  assert.deepEqual(initial, {
    enabled: true,
    preset: 'night',
    compression: 70,
    crossfeed: 35,
    vocalClarity: 20,
    limiter: true,
  })

  const hpSaved = await bundled.call('plugin.settings.set', { preset: 'headphone' }, mockCtx)
  assert.deepEqual(hpSaved, {
    enabled: true,
    preset: 'headphone',
    compression: PRESETS.headphone.compression,
    crossfeed: PRESETS.headphone.crossfeed,
    vocalClarity: PRESETS.headphone.vocalClarity,
    limiter: true,
  })

  const clamped = await bundled.call(
    'plugin.settings.set',
    { compression: 150, crossfeed: -20, vocalClarity: 999, limiter: false },
    mockCtx,
  )
  assert.deepEqual(clamped, {
    enabled: true,
    preset: 'custom',
    compression: 100,
    crossfeed: 0,
    vocalClarity: 100,
    limiter: false,
  })
  assert.deepEqual(await bundled.call('plugin.settings.get', {}, mockCtx), clamped)

  const presetsRes = await bundled.call('plugin.presets.list', {}, mockCtx)
  assert.equal(presetsRes.items.length, DYNAMICS_PRESETS.length)
  assert.equal(presetsRes.items.length, 4)
  assert.equal(normalizeSettings({ compression: -5 }).compression, 0)
  assert.deepEqual(parametersToSettings(settingsToParameters(clamped, true)), clamped)
  await bundled.dispose()

  pass(
    '9. 5-Plugin DAG & archive',
    `order=sep(200)->pitch(250)->eq(300)->dyn(325)->rev(350), stemsRuns=${stemsRuns}, tailPeak=${tailPeak.toFixed(4)}, ${rawArchive.byteLength}B sha256=${archiveSha256}, 0 box-sizing`,
  )
}

console.log(`\nALL ${results.length} DYNAMICS PLUGIN CHECKS PASSED!`)
