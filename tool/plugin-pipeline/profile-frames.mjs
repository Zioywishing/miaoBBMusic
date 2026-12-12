// Diagnose presentation stalls in the real application, including work outside JS.
import { createRequire } from 'node:module'
import { mkdir, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'

const root = resolve(new URL('../../', import.meta.url).pathname)
const { chromium } = createRequire(join(root, 'apps/desktop/package.json'))('playwright')
const options = Object.fromEntries(process.argv.slice(2).map(arg => {
  const at = arg.indexOf('=')
  if (!arg.startsWith('--') || at < 0) throw Error('Use --name=value arguments')
  return [arg.slice(2, at), arg.slice(at + 1)]
}))
const seconds = Number(options.seconds ?? 20)
const mode = options.mode ?? 'observe'
if (!Number.isFinite(seconds) || seconds <= 0 || !['observe', 'compare'].includes(mode)) throw Error('Invalid duration or mode')
const output = resolve(options.output ?? `artifacts/plugin-pipeline/frame-profile/${Date.now()}`)
await mkdir(output, { recursive: true })
const browser = await chromium.connectOverCDP(options.cdp ?? 'http://127.0.0.1:9225')
const page = browser.contexts().flatMap(context => context.pages()).find(page => page.url().includes('/index.html'))
if (!page) { await browser.close(); throw Error('Application page missing') }
const cdp = await page.context().newCDPSession(page)
const request = (method, payload = {}) => page.evaluate(({ method, payload }) => window.miaoWeb.request(method, payload), { method, payload })
const status = () => request('plugins.call', { id: 'org.miaobb.separation', method: 'separation.status', payload: {} })
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
const report = { mode, seconds, startedAt: new Date().toISOString(), scenarios: [] }
let saved, tracing = false, profiling = false

async function installProbe() {
  return page.evaluate(async () => {
    if (window.__miaoFrameProbe) throw Error('Frame probe already running')
    const snapshot = await window.miaoWeb.request('player.snapshot')
    const probe = window.__miaoFrameProbe = { started: performance.now(), raf: [], draws: [], longTasks: [], visibility: [] }
    performance.mark('miao.frame-probe.start')
    let previous
    const tick = now => {
      if (previous !== undefined) probe.raf.push({ start: previous, duration: now - previous })
      previous = now
      probe.animation = requestAnimationFrame(tick)
    }
    probe.animation = requestAnimationFrame(tick)
    probe.originalDraw = CanvasRenderingContext2D.prototype.drawImage
    probe.wrappedDraw = function (...args) {
      if (!this.canvas.matches?.('[data-player-media] canvas')) return probe.originalDraw.apply(this, args)
      const start = performance.now()
      try { return probe.originalDraw.apply(this, args) }
      finally { probe.draws.push({ start, duration: performance.now() - start, timestamp: args[0]?.timestamp }) }
    }
    CanvasRenderingContext2D.prototype.drawImage = probe.wrappedDraw
    if (PerformanceObserver.supportedEntryTypes.includes('longtask')) {
      probe.observer = new PerformanceObserver(list => {
        for (const entry of list.getEntries()) probe.longTasks.push({ start: entry.startTime, duration: entry.duration, name: entry.name })
      })
      probe.observer.observe({ type: 'longtask' })
    }
    probe.visibilityChanged = () => probe.visibility.push({ time: performance.now(), state: document.visibilityState })
    document.addEventListener('visibilitychange', probe.visibilityChanged)
    probe.visibilityChanged()
    return snapshot
  })
}

async function removeProbe() {
  return page.evaluate(async () => {
    const probe = window.__miaoFrameProbe
    if (!probe) return
    const snapshot = await window.miaoWeb.request('player.snapshot')
    const ended = performance.now()
    cancelAnimationFrame(probe.animation)
    for (const entry of probe.observer?.takeRecords() ?? []) probe.longTasks.push({ start: entry.startTime, duration: entry.duration, name: entry.name })
    probe.observer?.disconnect()
    document.removeEventListener('visibilitychange', probe.visibilityChanged)
    if (CanvasRenderingContext2D.prototype.drawImage === probe.wrappedDraw) CanvasRenderingContext2D.prototype.drawImage = probe.originalDraw
    const { started, raf, draws, longTasks, visibility } = probe
    delete window.__miaoFrameProbe
    performance.clearMarks('miao.frame-probe.start')
    return { started, ended, raf, draws, longTasks, visibility, snapshot }
  })
}

const distribution = values => {
  const sorted = [...values].sort((a, b) => a - b)
  const quantile = p => sorted.length ? sorted[Math.ceil((sorted.length - 1) * p)] : null
  return { count: sorted.length, p50: quantile(.5), p95: quantile(.95), p99: quantile(.99), max: sorted.at(-1) ?? null }
}

async function measure(name) {
  const result = { name, processingBefore: await status(), samples: [] }
  await cdp.send('Performance.enable')
  const metrics = async () => Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map(({ name, value }) => [name, value]))
  const beforeMetrics = await metrics()
  await cdp.send('Profiler.enable')
  await cdp.send('Profiler.setSamplingInterval', { interval: 1000 })
  await cdp.send('Profiler.start'); profiling = true
  if (options.trace === 'true') {
    await cdp.send('Tracing.start', { categories: 'toplevel,devtools.timeline,blink.user_timing,gpu,cc,viz,media', transferMode: 'ReturnAsStream' })
    tracing = true
  }
  result.before = await installProbe()
  const started = Date.now()
  while (Date.now() - started < seconds * 1000) {
    await sleep(Math.min(1000, seconds * 1000 - (Date.now() - started)))
    result.samples.push(await page.evaluate(async () => ({ time: performance.now(), snapshot: await window.miaoWeb.request('player.snapshot') })))
  }
  const { profile } = await cdp.send('Profiler.stop'); profiling = false
  await writeFile(join(output, `${name}.cpuprofile`), JSON.stringify(profile))
  result.probe = await removeProbe()
  const afterMetrics = await metrics()
  result.mainThreadSeconds = Object.fromEntries(['TaskDuration', 'ScriptDuration', 'LayoutDuration', 'RecalcStyleDuration'].map(key => [key, afterMetrics[key] - beforeMetrics[key]]))
  result.after = result.probe.snapshot
  delete result.probe.snapshot
  result.processingAfter = await status()
  const wallMs = result.probe.ended - result.probe.started
  result.summary = {
    wallMs, advancedMs: result.after.positionMs - result.before.positionMs,
    renderedFrames: result.after.renderedFrames - result.before.renderedFrames,
    droppedFrames: result.after.droppedFrames - result.before.droppedFrames,
    bufferingEpisodes: result.after.bufferingCount - result.before.bufferingCount,
    rafGapMs: distribution(result.probe.raf.map(value => value.duration)),
    drawMs: distribution(result.probe.draws.map(value => value.duration)),
    drawGapMs: distribution(result.probe.draws.slice(1).map((value, i) => value.start - result.probe.draws[i].start)),
    longTasks: result.probe.longTasks,
    mainThreadBusyPercent: result.mainThreadSeconds.TaskDuration * 100000 / wallMs,
    processing: result.processingAfter.items.map(after => {
      const before = result.processingBefore.items.find(value => value.model === after.model)
      return { model: after.model, inferenceRuns: after.runs - (before?.runs ?? 0), cacheHits: after.cacheHits - (before?.cacheHits ?? 0) }
    }),
  }
  if (tracing) {
    const complete = new Promise(resolve => cdp.once('Tracing.tracingComplete', resolve))
    await cdp.send('Tracing.end')
    const { stream } = await complete; tracing = false
    let trace = ''
    try {
      for (;;) {
        const chunk = await cdp.send('IO.read', { handle: stream })
        trace += chunk.base64Encoded ? Buffer.from(chunk.data, 'base64').toString('utf8') : chunk.data
        if (chunk.eof) break
      }
    } finally { await cdp.send('IO.close', { handle: stream }) }
    await writeFile(join(output, `${name}.trace.json`), trace)
    const events = JSON.parse(trace).traceEvents
    const threads = events.filter(event => event.name === 'thread_name')
    const durations = (threadName, eventName) => {
      const thread = threads.find(event => event.args.name === threadName)
      const selected = thread ? events.filter(event => event.pid === thread.pid && event.tid === thread.tid && event.name === eventName && event.ph === 'X' && event.dur) : []
      return { wallMs: distribution(selected.map(event => event.dur / 1000)), longest: selected.sort((a, b) => b.dur - a.dur).slice(0, 8).map(event => ({ timestampUs: event.ts, wallMs: event.dur / 1000, cpuMs: event.tdur === undefined ? null : event.tdur / 1000 })) }
    }
    result.traceSummary = {
      rendererGpuWait: durations('CrRendererMain', 'CommandBufferProxyImpl::WaitForToken'),
      gpuCommandFlush: durations('Chrome_InProcGpuThread', 'CommandBufferStub::OnAsyncFlush'),
    }
  }
  report.scenarios.push(result)
  await writeFile(join(output, 'report.json'), JSON.stringify(report, null, 2) + '\n')
  console.log(JSON.stringify({ name, ...result.summary }))
}

async function playAt(nodes, positionMs) {
  await request('player.pause')
  await request('player.setNodes', { nodes })
  await request('player.seek', { positionMs })
  await request('player.play')
  const started = Date.now()
  for (;;) {
    const snapshot = await request('player.snapshot')
    if (snapshot.state === 'error') throw Error(snapshot.error)
    if (snapshot.state === 'playing' && snapshot.positionMs > positionMs + 500) break
    if (Date.now() - started > 90000) throw Error('Playback did not start')
    await sleep(100)
  }
}

try {
  if (await page.evaluate(() => document.hidden)) throw Error('Keep the application visible and device awake')
  report.environment = await page.evaluate(() => ({ userAgent: navigator.userAgent, hardwareConcurrency: navigator.hardwareConcurrency, devicePixelRatio }))
  report.build = await page.evaluate(() => fetch('./build-provenance.json').then(r => r.json()))
  report.plugin = await request('plugins.assets', { id: 'org.miaobb.separation' }).then(({ manifest }) => ({ version: manifest.version, files: manifest.files }))
  if (mode === 'observe') await measure('observe')
  else {
    saved = { graph: await request('player.getGraph'), snapshot: await request('player.snapshot') }
    if (!saved.graph.source || saved.graph.edges) throw Error('Compare mode requires an open source with an automatic graph')
    const positionMs = Number(options.position ?? saved.snapshot.positionMs)
    const nodes = [{ pluginId: 'org.miaobb.separation', nodeId: 'mix', instanceId: 'frame-profile', configuration: { model: 'UVR_MDXNET_KARA.onnx' }, parameters: { 0: 1, 1: 0, 2: 1 } }]
    report.positionMs = positionMs
    await playAt([], positionMs); await measure('baseline')
    // Use a previously unplayed interval. Preserve user caches; counters verify actual inference.
    await playAt(nodes, positionMs); await measure('separation')
    await playAt(nodes, positionMs); await measure('cached')
  }
  report.status = 'COMPLETE'
} catch (error) {
  report.status = 'FAILED'; report.error = error.stack
  throw error
} finally {
  if (profiling) await cdp.send('Profiler.stop').catch(() => {})
  if (tracing) await cdp.send('Tracing.end').catch(() => {})
  await removeProbe().catch(() => {})
  if (saved?.graph.source) {
    await request('player.pause').catch(() => {})
    await request('player.setNodes', { nodes: saved.graph.nodes, edges: saved.graph.edges }).catch(() => {})
    await request('player.seek', { positionMs: saved.snapshot.positionMs }).catch(() => {})
    if (saved.snapshot.desired === 'playing') await request('player.play').catch(() => {})
  }
  report.finishedAt = new Date().toISOString()
  await writeFile(join(output, 'report.json'), JSON.stringify(report, null, 2) + '\n')
  await browser.close()
}
