import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { join, resolve } from 'node:path'
import {
  DEFAULT_SETTINGS,
  PRESET_ORDER,
  PRESETS,
  createEqualizerProcessor,
  normalizeSettings,
  settingsToParameters,
} from '../../plugins/equalizer/web/dsp.js'
import * as equalizerPlugin from '../../plugins/equalizer/web/index.js'

const root = resolve(new URL('../../', import.meta.url).pathname)
const require = createRequire(join(root, 'apps/web/package.json'))
const { build, transform } = require('esbuild')
const { unzipSync } = require('fflate')

const SAMPLE_RATE = 48000

function makeSine(freq, frames, { amplitude = 0.25, sampleRate = SAMPLE_RATE, phase = 0, timestamp = 0, freqRight = freq } = {}) {
  const data = new Float32Array(frames * 2)
  for (let i = 0; i < frames; i++) {
    const t = i / sampleRate
    data[i * 2] = amplitude * Math.sin(2 * Math.PI * freq * t + phase)
    data[i * 2 + 1] = amplitude * Math.sin(2 * Math.PI * freqRight * t + phase)
  }
  return { kind: 'audio', timestamp, sampleRate, channels: 2, frames, data }
}

function rmsRange(data, startFrame, endFrame, channel = 0) {
  let sum = 0
  const count = endFrame - startFrame
  for (let i = startFrame; i < endFrame; i++) {
    const v = data[i * 2 + channel]
    sum += v * v
  }
  return Math.sqrt(sum / count)
}

function maxAbsDiff(a, b) {
  let m = 0
  for (let i = 0; i < a.length; i++) {
    const d = Math.abs(a[i] - b[i])
    if (d > m) m = d
  }
  return m
}

function measureGainDb(freq, parameters, { totalFrames = 24000, settleFrames = 9600, amplitude = 0.2 } = {}) {
  const proc = createEqualizerProcessor()
  const blockSize = 1920
  let inSq = 0
  let outSq = 0
  let counted = 0
  for (let offset = 0; offset < totalFrames; offset += blockSize) {
    const frames = Math.min(blockSize, totalFrames - offset)
    const data = new Float32Array(frames * 2)
    for (let i = 0; i < frames; i++) {
      const s = amplitude * Math.sin((2 * Math.PI * freq * (offset + i)) / SAMPLE_RATE)
      data[i * 2] = s
      data[i * 2 + 1] = s
    }
    const [out] = proc.process(
      { kind: 'audio', timestamp: offset / SAMPLE_RATE, sampleRate: SAMPLE_RATE, channels: 2, frames, data },
      parameters,
    )
    for (let i = 0; i < frames; i++) {
      if (offset + i >= settleFrames) {
        const iv = data[i * 2]
        const ov = out.data[i * 2]
        inSq += iv * iv
        outSq += ov * ov
        counted++
      }
    }
  }
  assert(counted > 0)
  return 20 * Math.log10(Math.sqrt(outSq / counted) / Math.sqrt(inSq / counted))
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

// 1. Bit-exact bypass (enabled=0 and flat) + click-free bypass transition
{
  const proc = createEqualizerProcessor()
  const input = makeSine(1000, 1920, { amplitude: 0.4, timestamp: 0 })

  const disabledParams = settingsToParameters({ bands: [12, 12, 12, 12, 12, 12, 12, 12, 12, 12], bassBoost: 100, stereoWidth: 200 }, false)
  const [outDisabled] = proc.process(input, disabledParams)
  assert.equal(outDisabled, input, 'bypassed processor should return exact input reference (zero-alloc)')
  assert.equal(maxAbsDiff(outDisabled.data, input.data), 0)

  const flatParams = settingsToParameters(PRESETS.flat, true)
  const [outFlat] = proc.process(makeSine(1000, 1920, { amplitude: 0.4, timestamp: 1920 / SAMPLE_RATE }), flatParams)
  assert.equal(maxAbsDiff(outFlat.data, makeSine(1000, 1920, { amplitude: 0.4, timestamp: 1920 / SAMPLE_RATE }).data), 0)

  // Verify wet -> dry -> zero-alloc bypass transition on contiguous stream
  const activeParams = settingsToParameters({ bands: [0, 0, 0, 0, 0, 6, 0, 0, 0, 0], bassBoost: 0, stereoWidth: 100 }, true)
  const proc2 = createEqualizerProcessor()
  const b0 = makeSine(1000, 1920, { amplitude: 0.25, timestamp: 0 })
  const b1 = makeSine(1000, 1920, { amplitude: 0.25, timestamp: 1920 / SAMPLE_RATE })
  const b2 = makeSine(1000, 1920, { amplitude: 0.25, timestamp: (2 * 1920) / SAMPLE_RATE })
  const [w0] = proc2.process(b0, activeParams)
  assert.notEqual(w0, b0)
  const [fadeOut] = proc2.process(b1, disabledParams)
  // After 64-sample fade, remaining samples are bit-exact dry
  assert.equal(maxAbsDiff(fadeOut.data.subarray(128), b1.data.subarray(128)), 0)
  const [steadyBypass] = proc2.process(b2, disabledParams)
  assert.equal(steadyBypass, b2, 'subsequent block after fade-out should return zero-alloc bypass')

  pass('1. Bit-exact bypass', 'enabled=0 & flat maxAbsError=0, wet->dry crossfade verified')
}

// 2. 10-band Peaking EQ frequency response
{
  const boost1k = settingsToParameters({ bands: [0, 0, 0, 0, 0, 6, 0, 0, 0, 0], bassBoost: 0, stereoWidth: 100 }, true)
  const gain1k = measureGainDb(1000, boost1k)
  const gain100 = measureGainDb(100, boost1k)
  assert(Math.abs(gain1k - 6.0) <= 0.3, `Expected 1kHz +6.0±0.3 dB, got ${gain1k.toFixed(3)} dB`)
  assert(Math.abs(gain100) <= 0.5, `Expected 100Hz within ±0.5 dB, got ${gain100.toFixed(3)} dB`)

  const cut1k = settingsToParameters({ bands: [0, 0, 0, 0, 0, -6, 0, 0, 0, 0], bassBoost: 0, stereoWidth: 100 }, true)
  const cutGain1k = measureGainDb(1000, cut1k)
  assert(Math.abs(cutGain1k - -6.0) <= 0.3, `Expected 1kHz -6.0±0.3 dB, got ${cutGain1k.toFixed(3)} dB`)

  pass('2. Peaking EQ response', `1kHz boost=${gain1k.toFixed(2)} dB, cut=${cutGain1k.toFixed(2)} dB, 100Hz=${gain100.toFixed(2)} dB`)
}

// 3. Low-shelf Bass Boost (85 Hz, S = 1.0, 0..+9 dB)
{
  const bassMax = settingsToParameters({ bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0], bassBoost: 100, stereoWidth: 100 }, true)
  const gain40 = measureGainDb(40, bassMax, { totalFrames: 48000, settleFrames: 19200, amplitude: 0.12 })
  const gain60 = measureGainDb(60, bassMax, { totalFrames: 48000, settleFrames: 19200, amplitude: 0.12 })
  const gain85 = measureGainDb(85, bassMax, { totalFrames: 48000, settleFrames: 19200, amplitude: 0.12 })
  const gain4k = measureGainDb(4000, bassMax, { totalFrames: 24000, settleFrames: 9600, amplitude: 0.12 })

  assert(gain40 >= 8.0 && gain40 <= 9.2, `Expected 40Hz shelf boost 8.0..9.2 dB, got ${gain40.toFixed(3)} dB`)
  assert(gain60 >= 6.5 && gain60 <= 7.6, `Expected 60Hz boost 6.5..7.6 dB, got ${gain60.toFixed(3)} dB`)
  assert(Math.abs(gain85 - 4.5) <= 0.3, `Expected 85Hz midpoint +4.5±0.3 dB, got ${gain85.toFixed(3)} dB`)
  assert(Math.abs(gain4k) <= 0.3, `Expected 4kHz within ±0.3 dB, got ${gain4k.toFixed(3)} dB`)

  pass('3. Low-shelf bass boost', `40Hz=+${gain40.toFixed(2)} dB, 60Hz=+${gain60.toFixed(2)} dB, 85Hz=+${gain85.toFixed(2)} dB, 4kHz=${gain4k.toFixed(3)} dB`)
}

// 4. M/S Stereo Width (0% mono, 100% identity, 200% 2x side)
{
  const input = makeSine(440, 1920, { amplitude: 0.3, freqRight: 660, timestamp: 0 })

  // Mono (0%)
  const procMono = createEqualizerProcessor()
  const [monoOut] = procMono.process(input, settingsToParameters({ stereoWidth: 0 }, true))
  let maxLRDiff = 0
  for (let i = 0; i < input.frames; i++) {
    maxLRDiff = Math.max(maxLRDiff, Math.abs(monoOut.data[i * 2] - monoOut.data[i * 2 + 1]))
  }
  assert(maxLRDiff < 1e-6, `Expected mono |L-R| < 1e-6, got ${maxLRDiff}`)

  // Normal (100% -> bit-exact identity)
  const procNorm = createEqualizerProcessor()
  const [normOut] = procNorm.process(input, settingsToParameters({ stereoWidth: 100 }, true))
  assert.equal(maxAbsDiff(normOut.data, input.data), 0)

  // Wide (200% -> side RMS doubles, mid RMS unchanged)
  const procWide = createEqualizerProcessor()
  const [wideOut] = procWide.process(input, settingsToParameters({ stereoWidth: 200 }, true))
  let inSideSq = 0, outSideSq = 0, inMidSq = 0, outMidSq = 0
  for (let i = 0; i < input.frames; i++) {
    const iL = input.data[i * 2], iR = input.data[i * 2 + 1]
    const oL = wideOut.data[i * 2], oR = wideOut.data[i * 2 + 1]
    const iM = 0.5 * (iL + iR), iS = 0.5 * (iL - iR)
    const oM = 0.5 * (oL + oR), oS = 0.5 * (oL - oR)
    inMidSq += iM * iM; outMidSq += oM * oM
    inSideSq += iS * iS; outSideSq += oS * oS
  }
  const sideRatio = Math.sqrt(outSideSq) / Math.sqrt(inSideSq)
  const midRatio = Math.sqrt(outMidSq) / Math.sqrt(inMidSq)
  assert(Math.abs(sideRatio - 2.0) < 0.02, `Expected 2x side RMS, got ${sideRatio.toFixed(4)}`)
  assert(Math.abs(midRatio - 1.0) < 1e-4, `Expected 1x mid RMS, got ${midRatio.toFixed(4)}`)

  pass('4. M/S stereo width', `mono diff=${maxLRDiff.toExponential(1)}, 100%=bit-exact, 200% sideRatio=${sideRatio.toFixed(3)}`)
}

// 5. Soft Limiter safety & transparency below knee
{
  const proc = createEqualizerProcessor()
  const extreme = settingsToParameters(
    { bands: [12, 12, 12, 12, 12, 12, 12, 12, 12, 12], bassBoost: 100, stereoWidth: 150, limiter: true },
    true,
  )
  const hot = makeSine(125, 4096, { amplitude: 0.9, timestamp: 0 })
  const [limited] = proc.process(hot, extreme)
  let peak = 0
  for (let i = 0; i < limited.data.length; i++) {
    const v = limited.data[i]
    assert(Number.isFinite(v), `Non-finite output sample at ${i}: ${v}`)
    if (Math.abs(v) > peak) peak = Math.abs(v)
  }
  assert(peak <= 1.0 && peak > 0.89, `Expected soft-limited peak in (0.89, 1.0], got ${peak}`)

  // Clean signal under knee (0.5 amplitude, width=101% so limiter runs on active path without clipping)
  const procClean = createEqualizerProcessor()
  const cleanMono = makeSine(1000, 1920, { amplitude: 0.5, timestamp: 0 })
  // L === R so M/S width=150% produces identical L & R = 0.5 while traversing limiter!
  const [cleanOut] = procClean.process(cleanMono, settingsToParameters({ stereoWidth: 150, limiter: true }, true))
  assert(maxAbsDiff(cleanOut.data, cleanMono.data) < 1e-6, '0.5 amplitude below -1 dBFS knee must remain untouched')

  pass('5. Soft limiter', `extreme peak=${peak.toFixed(5)} <= 1.0 (0 NaN/Inf), 0.5 clean untouched`)
}

// 6. Seek discontinuity state reset & click-free parameter crossfade
{
  const proc = createEqualizerProcessor()
  const heavy = settingsToParameters({ bands: [0, 0, 12, 0, 0, 0, 0, 0, 0, 0], bassBoost: 100, stereoWidth: 100 }, true)

  // Block 0 at t=0s: unit impulse at sample 0
  const impulseData = new Float32Array(1920 * 2)
  impulseData[0] = 0.8
  impulseData[1] = 0.8
  proc.process({ kind: 'audio', timestamp: 0, sampleRate: SAMPLE_RATE, channels: 2, frames: 1920, data: impulseData }, heavy)

  // Block 1 contiguous at t=1920/48000s: silent input still has non-zero IIR filter tail
  const silent1 = { kind: 'audio', timestamp: 1920 / SAMPLE_RATE, sampleRate: SAMPLE_RATE, channels: 2, frames: 1920, data: new Float32Array(1920 * 2) }
  const [tailOut] = proc.process(silent1, heavy)
  let tailPeak = 0
  for (let i = 0; i < tailOut.data.length; i++) tailPeak = Math.max(tailPeak, Math.abs(tailOut.data[i]))
  assert(tailPeak > 1e-6, `Expected non-zero contiguous filter tail, got ${tailPeak}`)

  // Block 2 seek jump to t=10.0s: silent input must output exact 0.0 (zero stale ringing!)
  const silentSeek = { kind: 'audio', timestamp: 10.0, sampleRate: SAMPLE_RATE, channels: 2, frames: 1920, data: new Float32Array(1920 * 2) }
  const [seekOut] = proc.process(silentSeek, heavy)
  let seekPeak = 0
  for (let i = 0; i < seekOut.data.length; i++) seekPeak = Math.max(seekPeak, Math.abs(seekOut.data[i]))
  assert.equal(seekPeak, 0, `Expected exact 0.0 after seek reset, got ${seekPeak}`)

  // Contiguous parameter change crossfade smoothness check (no huge discontinuity at sample 0)
  const procFade = createEqualizerProcessor()
  const pLow = settingsToParameters({ bands: [0, 0, 0, 0, 0, -6, 0, 0, 0, 0] }, true)
  const pHigh = settingsToParameters({ bands: [0, 0, 0, 0, 0, 12, 0, 0, 0, 0] }, true)
  const s0 = makeSine(1000, 1920, { amplitude: 0.2, timestamp: 0 })
  const s1 = makeSine(1000, 1920, { amplitude: 0.2, timestamp: 1920 / SAMPLE_RATE })
  const [o0] = procFade.process(s0, pLow)
  const [o1] = procFade.process(s1, pHigh)
  const boundaryJump = Math.abs(o1.data[0] - o0.data[(1920 - 1) * 2])
  assert(boundaryJump < 0.08, `Expected smooth crossfade boundary jump < 0.08, got ${boundaryJump}`)

  pass('6. Seek reset & crossfade', `contiguousTail=${tailPeak.toExponential(2)}, postSeekPeak=${seekPeak}, fadeBoundaryJump=${boundaryJump.toFixed(4)}`)
}

// 7. Real planner.ts + WebGraph.audioWindow() multi-plugin DAG composition (separation 200 -> equalizer 300)
{
  const { compilePlans } = await importTsModule('apps/web/src/playback/planner.ts')
  const { WebGraph } = await importTsModule('apps/web/src/playback/graph.ts')

  const sepSelection = {
    pluginId: 'org.miaobb.separation',
    nodeId: 'mix',
    instanceId: 'sep-1',
    parameters: { 0: 1, 1: 1, 2: 1, 3: 0 },
  }
  const eqSelection = {
    pluginId: 'org.miaobb.equalizer',
    nodeId: 'eq',
    instanceId: 'eq-1',
    parameters: settingsToParameters(PRESETS.flat, true),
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
  const eqPlan = equalizerPlugin.createPlan({}, eqSelection)
  assert.equal(eqPlan.order?.stage, 300)

  // Intentionally pass [equalizer(300), separation(200)] in REVERSED order!
  const compiled = compilePlans([
    { selection: eqSelection, plan: eqPlan },
    { selection: sepSelection, plan: sepPlan },
  ])
  assert.deepEqual(
    compiled.selections.map((s) => s.pluginId),
    ['org.miaobb.separation', 'org.miaobb.equalizer'],
    'compilePlans must always order separation (200) before equalizer (300)',
  )

  let stemsRuns = 0
  let eqRuns = 0
  const eqManifest = JSON.parse(await readFile(join(root, 'plugins/equalizer/plugin.json'), 'utf8'))
  const sepManifest = JSON.parse(await readFile(join(root, 'plugins/separation/plugin.json'), 'utf8'))

  const eqNodeImpl = equalizerPlugin.createNode('eq', { configuration: {} }, {})
  const wrappedEqNode = {
    process(inputs, params, signal) {
      eqRuns++
      return eqNodeImpl.process(inputs, params, signal)
    },
    dispose: eqNodeImpl.dispose,
  }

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
    return {
      selection: entry.selection,
      descriptor: eqManifest.nodes[0],
      node: wrappedEqNode,
    }
  })

  const graph = new WebGraph(graphNodes, compiled.edges)
  const windowFrames = 1920 * 5
  const windowPacket = makeSine(1000, windowFrames, { amplitude: 0.2, timestamp: 0 })
  const deliver = await graph.audioWindow(windowPacket)
  assert.equal(stemsRuns, 1, 'windowed separation/stems must precompute exactly once')

  // Block 0: flat (unity)
  const chunk0 = await deliver(0, 1920)
  const rmsFlat = rmsRange(chunk0.data, 400, 1920)

  // Mutate equalizer parameters LIVE without rebuilding graph or re-running stems!
  const eqGraphEntry = graphNodes.find((n) => n.selection.pluginId === 'org.miaobb.equalizer')
  eqGraphEntry.selection.parameters = settingsToParameters({ bands: [0, 0, 0, 0, 0, 6, 0, 0, 0, 0] }, true)

  // Pull 4 more 1920-frame tail blocks
  let chunkLast = chunk0
  for (let i = 1; i < 5; i++) {
    chunkLast = await deliver(i * 1920, 1920)
  }
  const rmsBoosted = rmsRange(chunkLast.data, 400, 1920)
  const liveBoostDb = 20 * Math.log10(rmsBoosted / rmsFlat)

  assert.equal(stemsRuns, 1, `Expected separation/stems to run exactly 1 time, ran ${stemsRuns} times`)
  assert.equal(eqRuns, 5, `Expected equalizer tail to run 5 times, ran ${eqRuns} times`)
  assert(Math.abs(liveBoostDb - 6.0) <= 0.35, `Expected live +6.0 dB boost in DAG tail, got ${liveBoostDb.toFixed(2)} dB`)
  await graph.dispose()

  pass('7. Multi-plugin DAG', `order=separation(200)->equalizer(300), stemsRuns=${stemsRuns}, eqTailRuns=${eqRuns}, liveBoost=+${liveBoostDb.toFixed(2)} dB`)
}

// 8. .mbplugin Archive Integrity, SHA-256 hashes, UI box-model check, and bundled index.mjs settings RPC
{
  const archivePath = join(root, 'target/plugins/web/org.miaobb.equalizer-1.0.0-web.mbplugin')
  const rawArchive = await readFile(archivePath)
  const archiveSha256 = createHash('sha256').update(rawArchive).digest('hex')
  const entries = unzipSync(new Uint8Array(rawArchive))

  assert(entries['manifest.json'], 'manifest.json missing from archive')
  assert(entries['index.mjs'], 'index.mjs missing from archive')
  assert(entries['panel.html'], 'panel.html missing from archive')

  const manifest = JSON.parse(new TextDecoder().decode(entries['manifest.json']))
  assert.equal(manifest.manifestVersion, 2)
  assert.equal(manifest.id, 'org.miaobb.equalizer')
  assert.equal(manifest.version, '1.0.0')
  assert.equal(manifest.sdk, '^1.1.0')
  assert.equal(manifest.entry, 'index.mjs')
  assert.equal(manifest.ui, 'panel.html')
  assert.equal(manifest.nodes?.[0]?.id, 'eq')
  assert.equal(manifest.nodes?.[0]?.blockFrames, 4096)

  for (const [name, expectedHash] of Object.entries(manifest.files)) {
    assert(entries[name], `Manifest references missing file: ${name}`)
    const actualHash = createHash('sha256').update(entries[name]).digest('hex')
    assert.equal(actualHash, expectedHash, `SHA-256 mismatch for ${name}`)
  }

  // Verify bundled panel.html has zero box-sizing overrides outside the canonical shared reset
  const { auditBoxModel } = await import(join(root, 'apps/web/scripts/ui-box-model.mjs'))
  const canonicalStyles = await readFile(join(root, 'packages/ui/src/styles.css'), 'utf8')
  const panelHtml = new TextDecoder().decode(entries['panel.html'])
  assert(panelHtml.includes(canonicalStyles), 'panel.html must embed canonical @miaomusic/ui styles.css')
  const panelWithoutCanonical = panelHtml.replace(canonicalStyles, '')
  const boxViolations = auditBoxModel(panelWithoutCanonical, { canonical: false })
  assert.deepEqual(boxViolations, [], `panel.html box-model violations: ${boxViolations.join('; ')}`)
  assert(!panelHtml.includes('__PLUGIN_UI_STYLES__'), 'unreplaced __PLUGIN_UI_STYLES__ placeholder')
  assert(!panelHtml.includes('__PLUGIN_PANEL__'), 'unreplaced __PLUGIN_PANEL__ placeholder')
  const scriptMatch = panelHtml.match(/<script type="module">([\s\S]*)<\/script>/)
  assert(scriptMatch && scriptMatch[1].length > 100, 'bundled panel.html must contain module script')
  await transform(scriptMatch[1], { loader: 'js', format: 'esm' })

  // Dynamically import bundled index.mjs and verify plugin.settings.get/set + clamping
  const bundledCode = new TextDecoder().decode(entries['index.mjs'])
  const bundled = await import(`data:text/javascript;base64,${Buffer.from(bundledCode).toString('base64')}`)
  const mem = new Map()
  const mockCtx = {
    id: 'org.miaobb.equalizer',
    configuration: {},
    storage: {
      async get(k) { return mem.get(k) },
      async put(k, v) { mem.set(k, v) },
    },
  }
  const initial = await bundled.call('plugin.settings.get', {}, mockCtx)
  assert.deepEqual(initial, DEFAULT_SETTINGS)
  const saved = await bundled.call('plugin.settings.set', { preset: 'rock', limiter: false }, mockCtx)
  assert.equal(saved.preset, 'rock')
  assert.deepEqual(saved.bands, PRESETS.rock.bands)
  assert.equal(saved.bassBoost, PRESETS.rock.bassBoost)
  assert.equal(saved.stereoWidth, PRESETS.rock.stereoWidth)
  assert.equal(saved.limiter, false)
  const clamped = await bundled.call('plugin.settings.set', { bands: [99, -99, 0, 0, 0, 0, 0, 0, 0, 0], bassBoost: 999, stereoWidth: -50 }, mockCtx)
  assert.equal(clamped.preset, 'custom')
  assert.equal(clamped.bands[0], 12)
  assert.equal(clamped.bands[1], -12)
  assert.equal(clamped.bassBoost, 100)
  assert.equal(clamped.stereoWidth, 0)
  const reloaded = await bundled.call('plugin.settings.get', {}, mockCtx)
  assert.deepEqual(reloaded, clamped)
  await bundled.dispose()

  assert.equal(PRESET_ORDER.length, 7)
  assert.equal(normalizeSettings({ preset: 'edm' }).preset, 'edm')

  pass('8. Archive & bundle', `${rawArchive.byteLength} bytes, sha256=${archiveSha256.slice(0, 16)}…, all manifest hashes & settings RPC valid`)
}

console.log(`\nALL ${results.length} EQUALIZER CHECKS PASSED!`)
