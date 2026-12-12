import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { performance } from 'node:perf_hooks'
import { join, resolve } from 'node:path'
import {
  DEFAULT_SETTINGS,
  TARGET_LUFS_OPTIONS,
  createPitchProcessor,
  normalizeSettings,
  settingsToParameters,
} from '../../plugins/pitch/web/dsp.js'
import * as pitchPlugin from '../../plugins/pitch/web/index.js'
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

function maxAbsDiff(a, b) {
  let m = 0
  for (let i = 0; i < a.length; i++) {
    const d = Math.abs(a[i] - b[i])
    if (d > m) m = d
  }
  return m
}

function rmsChannel(data, startFrame, endFrame, channel = 0) {
  let sum = 0
  const count = endFrame - startFrame
  for (let i = startFrame; i < endFrame; i++) {
    const v = data[i * 2 + channel]
    sum += v * v
  }
  return Math.sqrt(sum / count)
}

function pearsonCorrelationLR(data, startFrame, endFrame) {
  let sumL = 0
  let sumR = 0
  let sumLR = 0
  const count = endFrame - startFrame
  for (let i = startFrame; i < endFrame; i++) {
    const l = data[i * 2]
    const r = data[i * 2 + 1]
    sumL += l * l
    sumR += r * r
    sumLR += l * r
  }
  if (count <= 0 || sumL <= 1e-12 || sumR <= 1e-12) return 0
  return sumLR / Math.sqrt(sumL * sumR)
}

// High-resolution Goertzel spectral magnitude at arbitrary frequency f
function goertzelMag(samples, sampleRate, freq) {
  const n = samples.length
  const omega = (2 * Math.PI * freq) / sampleRate
  const coeff = 2 * Math.cos(omega)
  let s1 = 0
  let s2 = 0
  for (let i = 0; i < n; i++) {
    // Hann window prevents spectral leakage on non-bin frequencies
    const w = 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / n)
    const s0 = samples[i] * w + coeff * s1 - s2
    s2 = s1
    s1 = s0
  }
  return Math.sqrt(Math.max(0, s1 * s1 + s2 * s2 - coeff * s1 * s2))
}

function measureDominantFrequency(monoSamples, sampleRate, minFreq, maxFreq) {
  let bestFreq = minFreq
  let bestMag = -1
  const coarseStep = Math.max(2, (maxFreq - minFreq) / 140)
  for (let f = minFreq; f <= maxFreq; f += coarseStep) {
    const mag = goertzelMag(monoSamples, sampleRate, f)
    if (mag > bestMag) {
      bestMag = mag
      bestFreq = f
    }
  }
  let refinedFreq = bestFreq
  let refinedMag = bestMag
  const fineLow = Math.max(minFreq, bestFreq - coarseStep * 1.5)
  const fineHigh = Math.min(maxFreq, bestFreq + coarseStep * 1.5)
  for (let f = fineLow; f <= fineHigh; f += 0.5) {
    const mag = goertzelMag(monoSamples, sampleRate, f)
    if (mag > refinedMag) {
      refinedMag = mag
      refinedFreq = f
    }
  }
  return refinedFreq
}

function runPitchSweep(f0, semitones, cents, sampleRate) {
  const proc = createPitchProcessor()
  const params = settingsToParameters({ semitones, cents, leveling: false, limiter: true }, true)
  const blockSize = 4096
  const totalBlocks = 5 // 20480 samples (~0.43s)
  const collected = new Float32Array(blockSize * totalBlocks)
  let offset = 0
  for (let b = 0; b < totalBlocks; b++) {
    const input = makeSine(f0, blockSize, { amplitude: 0.3, sampleRate, startSample: offset })
    const [out] = proc.process(input, params)
    assert.equal(out.frames, blockSize, 'Output frames must match input frames exactly (tempo preserved)')
    assert.equal(out.timestamp, input.timestamp, 'Output timestamp must match input timestamp exactly')
    for (let i = 0; i < blockSize; i++) {
      collected[offset + i] = out.data[i * 2]
    }
    offset += blockSize
  }
  // Analyze steady-state tail after initial lookahead latency settles (~6000 samples)
  const steady = collected.subarray(8192, 8192 + 8192)
  const expected = f0 * Math.pow(2, (semitones + cents / 100) / 12)
  const measured = measureDominantFrequency(steady, sampleRate, Math.max(80, expected * 0.6), expected * 1.45)
  const relErr = Math.abs(measured - expected) / expected
  return { expected, measured, relErr }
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

// 1. Bit-exact bypass (disabled, neutral all-off, neutral default under knee) + click-free wet -> dry transition
{
  const proc = createPitchProcessor()
  const input = makeSine(440, 1920, { amplitude: 0.4, startSample: 0 })

  const disabledParams = settingsToParameters({ semitones: 7, cents: 25, leveling: true, limiter: true }, false)
  const [outDisabled] = proc.process(input, disabledParams)
  assert.equal(outDisabled, input, 'disabled processor must return exact input reference (zero-alloc)')
  assert.equal(maxAbsDiff(outDisabled.data, input.data), 0)

  const neutralAllOff = settingsToParameters({ semitones: 0, cents: 0, leveling: false, limiter: false }, true)
  const hotInput = makeSine(440, 1920, { amplitude: 1.5, startSample: 1920 })
  const [outNeutralOff] = proc.process(hotInput, neutralAllOff)
  assert.equal(outNeutralOff, hotInput, 'neutral with limiter=false must return exact input reference')
  assert.equal(maxAbsDiff(outNeutralOff.data, hotInput.data), 0)

  const neutralDefault = settingsToParameters(DEFAULT_SETTINGS, true)
  const normalInput = makeSine(440, 1920, { amplitude: 0.4, startSample: 3840 })
  const [outNeutralDefault] = proc.process(normalInput, neutralDefault)
  assert.equal(outNeutralDefault, normalInput, 'neutral default below -1 dBFS must return exact input reference')
  assert.equal(maxAbsDiff(outNeutralDefault.data, normalInput.data), 0)

  // Wet -> dry contiguous transition crossfades cleanly, then next block enters zero-alloc passthrough
  const procFade = createPitchProcessor()
  const wetParams = settingsToParameters({ semitones: 5, cents: 0, leveling: false, limiter: true }, true)
  const b0 = makeSine(440, 1920, { amplitude: 0.25, startSample: 0 })
  const b1 = makeSine(440, 1920, { amplitude: 0.25, startSample: 1920 })
  const b2 = makeSine(440, 1920, { amplitude: 0.25, startSample: 3840 })
  procFade.process(b0, wetParams)
  const [outDryFade] = procFade.process(b1, disabledParams)
  assert.notEqual(outDryFade, b1, 'wet->dry transition block should crossfade')
  assert.equal(maxAbsDiff(outDryFade.data.subarray(200), b1.data.subarray(200)), 0)
  const [outDryNext] = procFade.process(b2, disabledParams)
  assert.equal(outDryNext, b2, 'subsequent dry block should be zero-alloc passthrough')

  pass('1. Bit-exact bypass', 'disabled=0, neutralAllOff=0, neutralDefault(< -1dBFS)=0, wet->dry crossfade clean')
}

// 2. Tempo-preserving pitch accuracy across semitones & cents at 44100 Hz and 48000 Hz
{
  const cases = [
    { st: -12, cents: 0, sr: 48000 },
    { st: -5, cents: 0, sr: 48000 },
    { st: -4, cents: 0, sr: 44100 },
    { st: -2, cents: 0, sr: 48000 },
    { st: 2, cents: 0, sr: 48000 },
    { st: 5, cents: 0, sr: 48000 },
    { st: 5, cents: 0, sr: 44100 },
    { st: 12, cents: 0, sr: 48000 },
    { st: 0, cents: -50, sr: 48000 },
    { st: 0, cents: 50, sr: 48000 },
  ]
  let worstErr = 0
  for (const c of cases) {
    const r = runPitchSweep(440, c.st, c.cents, c.sr)
    if (r.relErr > worstErr) worstErr = r.relErr
    assert(
      r.relErr <= 0.02,
      `Pitch mismatch for ${c.st}st ${c.cents}c @ ${c.sr}Hz: expected ${r.expected.toFixed(1)}Hz, got ${r.measured.toFixed(1)}Hz (err ${(r.relErr * 100).toFixed(2)}%)`,
    )
  }
  pass('2. Pitch accuracy', `${cases.length} cases ([-12..+12st, ±50¢] @ 44.1/48kHz), maxErr=${(worstErr * 100).toFixed(2)}% (<= 2.0%)`)
}

// 3. Stereo phase coherence (L/R correlation > 0.95)
{
  for (const st of [5, -4]) {
    const proc = createPitchProcessor()
    const params = settingsToParameters({ semitones: st, cents: 0, leveling: false, limiter: true }, true)
    let lastOut = null
    for (let b = 0; b < 4; b++) {
      const input = makeSine(440, 4096, { amplitude: 0.3, startSample: b * 4096 })
      const [out] = proc.process(input, params)
      lastOut = out
    }
    const corr = pearsonCorrelationLR(lastOut.data, 512, 4096)
    assert(corr > 0.95, `Expected L/R correlation > 0.95 at ${st}st, got ${corr.toFixed(4)}`)
  }
  pass('3. Stereo phase coherence', 'L/R Pearson correlation > 0.95 at +5st & -4st')
}

// 4. Loudness leveling convergence (-30 dBFS vs -3 dBFS <= 1.5s -> gap < 4 dB), silence gate & soft limiter
{
  const levelParams = settingsToParameters({ semitones: 0, cents: 0, leveling: true, targetLufs: -16, limiter: true }, true)
  const quietAmp = Math.SQRT2 * Math.pow(10, -30 / 20) // -30 dBFS RMS
  const loudAmp = Math.SQRT2 * Math.pow(10, -3 / 20) // -3 dBFS RMS

  const runLevel = (amp) => {
    const proc = createPitchProcessor()
    const totalFrames = Math.round(1.5 * SAMPLE_RATE) // 72000 samples (1.5s)
    const block = 4096
    let lastOut = null
    for (let off = 0; off < totalFrames; off += block) {
      const frames = Math.min(block, totalFrames - off)
      const [out] = proc.process(makeSine(440, frames, { amplitude: amp, startSample: off }), levelParams)
      for (let i = 0; i < out.data.length; i++) {
        assert(Number.isFinite(out.data[i]), 'NaN/Infinity detected in loudness leveler output')
        assert(Math.abs(out.data[i]) <= 1.0, `Limiter peak exceeded 1.0: ${out.data[i]}`)
      }
      lastOut = out
    }
    return rmsChannel(lastOut.data, 0, lastOut.frames, 0)
  }

  const quietOutRms = runLevel(quietAmp)
  const loudOutRms = runLevel(loudAmp)
  const gapDb = Math.abs(20 * Math.log10(loudOutRms / quietOutRms))
  assert(quietOutRms > quietAmp * Math.SQRT1_2 * 2, `Expected quiet -30 dBFS signal to rise strongly, got rms=${quietOutRms.toFixed(4)}`)
  assert(loudOutRms < loudAmp * Math.SQRT1_2 * 0.5, `Expected loud -3 dBFS signal to attenuate strongly, got rms=${loudOutRms.toFixed(4)}`)
  assert(gapDb < 4.0, `Expected converged RMS gap < 4.0 dB (from 27 dB), got ${gapDb.toFixed(2)} dB`)

  // Silence gate (-60 dBFS must NOT pump)
  const gateProc = createPitchProcessor()
  const tinyAmp = Math.pow(10, -60 / 20)
  let lastQuietOut = null
  for (let b = 0; b < 15; b++) {
    const [out] = gateProc.process(makeSine(440, 4096, { amplitude: tinyAmp, startSample: b * 4096 }), levelParams)
    lastQuietOut = out
  }
  const tinyInRms = tinyAmp * Math.SQRT1_2
  const tinyOutRms = rmsChannel(lastQuietOut.data, 0, 4096, 0)
  assert(tinyOutRms / tinyInRms <= 1.05, `Silence gate pumped -60 dBFS noise: ratio=${(tinyOutRms / tinyInRms).toFixed(3)}`)

  // Hard overload soft-limiter check (3.0 amplitude strictly <= 1.0, 0 NaN/Infinity)
  const limProc = createPitchProcessor()
  const limParams = settingsToParameters({ semitones: 0, cents: 0, leveling: false, limiter: true }, true)
  const hot = makeSine(440, 4096, { amplitude: 3.0, startSample: 0 })
  const [limOut] = limProc.process(hot, limParams)
  let limPeak = 0
  for (let i = 0; i < limOut.data.length; i++) {
    const v = limOut.data[i]
    assert(Number.isFinite(v), 'Non-finite output from soft limiter')
    if (Math.abs(v) > limPeak) limPeak = Math.abs(v)
  }
  assert(limPeak <= 1.0 && limPeak > 0.95, `Expected soft-limited peak in (0.95, 1.0], got ${limPeak}`)

  pass('4. Loudness & limiter', `27dB gap -> ${gapDb.toFixed(2)}dB (<4dB), -60dBFS gateRatio=${(tinyOutRms / tinyInRms).toFixed(2)}, hot3.0 peak=${limPeak.toFixed(4)}`)
}

// 5. Seek discontinuity reset (loud block at t=0s -> silent block at t=20s outputs exact 0.0)
{
  const proc = createPitchProcessor()
  const activeParams = settingsToParameters({ semitones: 5, cents: 15, leveling: true, limiter: true }, true)
  proc.process(makeSine(440, 4096, { amplitude: 0.7, startSample: 0 }), activeParams)
  proc.process(makeSine(440, 4096, { amplitude: 0.7, startSample: 4096 }), activeParams)

  const silentSeek = {
    kind: 'audio',
    timestamp: 20.0,
    sampleRate: SAMPLE_RATE,
    channels: 2,
    frames: 4096,
    data: new Float32Array(4096 * 2),
  }
  const [seekOut] = proc.process(silentSeek, activeParams)
  let seekPeak = 0
  for (let i = 0; i < seekOut.data.length; i++) {
    const a = Math.abs(seekOut.data[i])
    if (a > seekPeak) seekPeak = a
  }
  assert.equal(seekPeak, 0, `Expected exact 0.0 after seek discontinuity reset, got ${seekPeak}`)
  pass('5. Seek reset', `postSeekPeak=${seekPeak}`)
}

// 6. Real-time performance benchmark (50 blocks of 4096 stereo frames <= 12ms average)
{
  const proc = createPitchProcessor()
  const fullParams = settingsToParameters({ semitones: 5, cents: 25, leveling: true, targetLufs: -16, limiter: true }, true)
  const blocks = Array.from({ length: 55 }, (_, i) => makeSine(440, 4096, { amplitude: 0.35, startSample: i * 4096 }))
  // Warm up V8 JIT for 5 blocks
  for (let i = 0; i < 5; i++) proc.process(blocks[i], fullParams)

  const times = []
  for (let i = 5; i < 55; i++) {
    const t0 = performance.now()
    proc.process(blocks[i], fullParams)
    times.push(performance.now() - t0)
  }
  const avgMs = times.reduce((a, b) => a + b, 0) / times.length
  const sorted = [...times].sort((a, b) => a - b)
  const p95Ms = sorted[Math.floor(sorted.length * 0.95)]
  assert(avgMs <= 12.0, `Performance gate exceeded: avg=${avgMs.toFixed(2)}ms > 12ms`)
  pass('6. Perf benchmark', `50x4096 stereo blocks: avg=${avgMs.toFixed(2)}ms, p95=${p95Ms.toFixed(2)}ms (gate <= 12ms)`)
}

// 7. 3-Plugin Multi-Stage DAG Composition: separation(200) -> pitch(250) -> equalizer(300)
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
    parameters: settingsToParameters(DEFAULT_SETTINGS, true),
  }
  const eqSelection = {
    pluginId: 'org.miaobb.equalizer',
    nodeId: 'eq',
    instanceId: 'eq-1',
    parameters: eqSettingsToParameters(EQ_PRESETS.flat, true),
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
  assert.equal(pitchPlan.order?.stage, 250)
  assert.equal(eqPlan.order?.stage, 300)

  // Deliberately scramble input order: [equalizer(300), pitch(250), separation(200)]
  const compiled = compilePlans([
    { selection: eqSelection, plan: eqPlan },
    { selection: pitchSelection, plan: pitchPlan },
    { selection: sepSelection, plan: sepPlan },
  ])
  assert.deepEqual(
    compiled.selections.map((s) => s.pluginId),
    ['org.miaobb.separation', 'org.miaobb.pitch', 'org.miaobb.equalizer'],
    'compilePlans must always order separation(200) -> pitch(250) -> equalizer(300)',
  )

  let stemsRuns = 0
  let pitchRuns = 0
  let eqRuns = 0
  const sepManifest = JSON.parse(await readFile(join(root, 'plugins/separation/plugin.json'), 'utf8'))
  const pitchManifest = JSON.parse(await readFile(join(root, 'plugins/pitch/plugin.json'), 'utf8'))
  const eqManifest = JSON.parse(await readFile(join(root, 'plugins/equalizer/plugin.json'), 'utf8'))

  const pitchNodeImpl = pitchPlugin.createNode('pitch', { configuration: {} }, {})
  const eqNodeImpl = equalizerPlugin.createNode('eq', { configuration: {} }, {})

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
  })

  const graph = new WebGraph(graphNodes, compiled.edges)
  const totalTailBlocks = 8
  const windowPacket = makeSine(440, 1920 * totalTailBlocks, { amplitude: 0.2, startSample: 0 })
  const deliver = await graph.audioWindow(windowPacket)
  assert.equal(stemsRuns, 1, 'separation/stems must precompute exactly once')

  // Block 0: neutral pitch + flat EQ
  const chunk0 = await deliver(0, 1920)
  const rmsBase = rmsChannel(chunk0.data, 400, 1920, 0)

  // Live-mutate BOTH pitch (+5st -> ~587.3Hz) and equalizer (+6 dB @ 500Hz) without re-running stems!
  const pitchEntry = graphNodes.find((n) => n.selection.pluginId === 'org.miaobb.pitch')
  const eqEntry = graphNodes.find((n) => n.selection.pluginId === 'org.miaobb.equalizer')
  pitchEntry.selection.parameters = settingsToParameters({ semitones: 5, cents: 0, leveling: false, limiter: true }, true)
  eqEntry.selection.parameters = eqSettingsToParameters({ bands: [0, 0, 0, 0, 6, 0, 0, 0, 0, 0] }, true)

  const tailMono = new Float32Array(1920 * 4)
  let chunkLast = chunk0
  for (let b = 1; b < totalTailBlocks; b++) {
    chunkLast = await deliver(b * 1920, 1920)
    if (b >= totalTailBlocks - 4) {
      const dstOffset = (b - (totalTailBlocks - 4)) * 1920
      for (let i = 0; i < 1920; i++) tailMono[dstOffset + i] = chunkLast.data[i * 2]
    }
  }

  const shiftedFreq = measureDominantFrequency(tailMono, SAMPLE_RATE, 450, 720)
  const expectedFreq = 440 * Math.pow(2, 5 / 12)
  const freqErr = Math.abs(shiftedFreq - expectedFreq) / expectedFreq
  const rmsAfter = rmsChannel(chunkLast.data, 400, 1920, 0)
  const boostDb = 20 * Math.log10(rmsAfter / rmsBase)

  assert.equal(stemsRuns, 1, `Expected separation/stems to run once (0 re-inference), ran ${stemsRuns} times`)
  assert.equal(pitchRuns, totalTailBlocks)
  assert.equal(eqRuns, totalTailBlocks)
  assert(freqErr <= 0.025, `Expected ~${expectedFreq.toFixed(1)}Hz in 3-plugin DAG tail, got ${shiftedFreq.toFixed(1)}Hz`)
  assert(boostDb > 4.0, `Expected downstream EQ boost > 4.0 dB on shifted tone, got ${boostDb.toFixed(2)} dB`)
  await graph.dispose()

  pass('7. 3-Plugin DAG', `order=separation(200)->pitch(250)->equalizer(300), stemsRuns=${stemsRuns}, tailPitch=${shiftedFreq.toFixed(1)}Hz (exp ${expectedFreq.toFixed(1)}Hz), eqBoost=+${boostDb.toFixed(2)}dB`)
}

// 8. .mbplugin Archive Integrity, SHA-256, auditBoxModel zero box-sizing, UXO #2 checks & bundled settings RPC
{
  const archivePath = join(root, 'target/plugins/web/org.miaobb.pitch-1.0.0-web.mbplugin')
  const rawArchive = await readFile(archivePath)
  const archiveSha256 = createHash('sha256').update(rawArchive).digest('hex')
  const entries = unzipSync(new Uint8Array(rawArchive))

  assert(entries['manifest.json'], 'manifest.json missing from archive')
  assert(entries['index.mjs'], 'index.mjs missing from archive')
  assert(entries['panel.html'], 'panel.html missing from archive')

  const manifest = JSON.parse(new TextDecoder().decode(entries['manifest.json']))
  assert.equal(manifest.manifestVersion, 2)
  assert.equal(manifest.id, 'org.miaobb.pitch')
  assert.equal(manifest.version, '1.0.0')
  assert.equal(manifest.sdk, '^1.1.0')
  assert.equal(manifest.entry, 'index.mjs')
  assert.equal(manifest.ui, 'panel.html')
  assert.equal(manifest.nodes?.[0]?.id, 'pitch')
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

  // UXO Amendment #2 contract checks: real <button> for cents-reset & semi-reset, slider min-height >= 2.5rem
  assert(panelHtml.includes('<button type="button" id="cents-reset"'), 'UXO #2: cents-reset must be a real <button>')
  assert(panelHtml.includes('<button type="button" id="semi-reset"'), 'UXO #2: semi-reset must be a real <button>')
  assert(panelHtml.includes('min-height: 2.5rem'), 'UXO #2: slider & button hit targets must be >= 2.5rem')
  assert(!panelHtml.includes('min-height: 1.75rem'), 'UXO #2: must not shrink sliders to 1.75rem')

  const scriptMatch = panelHtml.match(/<script type="module">([\s\S]*)<\/script>/)
  assert(scriptMatch && scriptMatch[1].length > 100, 'bundled panel.html must contain module script')
  await transform(scriptMatch[1], { loader: 'js', format: 'esm' })

  // Dynamically import bundled index.mjs and verify plugin.settings.get/set + clamping
  const bundledCode = new TextDecoder().decode(entries['index.mjs'])
  const bundled = await import(`data:text/javascript;base64,${Buffer.from(bundledCode).toString('base64')}`)
  const mem = new Map()
  const mockCtx = {
    id: 'org.miaobb.pitch',
    configuration: {},
    storage: {
      async get(k) { return mem.get(k) },
      async put(k, v) { mem.set(k, v) },
    },
  }
  const initial = await bundled.call('plugin.settings.get', {}, mockCtx)
  assert.deepEqual(initial, DEFAULT_SETTINGS)
  const saved = await bundled.call('plugin.settings.set', { semitones: -4, cents: 15, leveling: true, targetLufs: -14 }, mockCtx)
  assert.deepEqual(saved, { semitones: -4, cents: 15, leveling: true, targetLufs: -14, limiter: true })
  const clamped = await bundled.call('plugin.settings.set', { semitones: 99, cents: -99, targetLufs: -30, limiter: false }, mockCtx)
  assert.deepEqual(clamped, { semitones: 12, cents: -50, leveling: true, targetLufs: -20, limiter: false })
  const reloaded = await bundled.call('plugin.settings.get', {}, mockCtx)
  assert.deepEqual(reloaded, clamped)
  const targets = await bundled.call('plugin.loudness.targets', {}, mockCtx)
  assert.equal(targets.items.length, TARGET_LUFS_OPTIONS.length)
  assert.equal(normalizeSettings({ semitones: -20 }).semitones, -12)
  await bundled.dispose()

  pass('8. Archive & bundle', `${rawArchive.byteLength} bytes, sha256=${archiveSha256}, 0 box-sizing violations, UXO #2 & settings RPC valid`)
}

console.log(`\nALL ${results.length} PITCH PLUGIN CHECKS PASSED!`)
