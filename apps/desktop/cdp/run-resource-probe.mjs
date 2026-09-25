// Real Chromium/WebView validation of the resource controller. No production task API is mocked as implemented.
import { _electron as electron, chromium } from 'playwright'
import { createServer } from 'node:http'
import { readFile, writeFile, mkdir } from 'node:fs/promises'
import { resolve, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createRequire } from 'node:module'
import { createHash } from 'node:crypto'
import { spawnSync, spawn } from 'node:child_process'
import assert from 'node:assert/strict'
import { NativeSidecarHost } from '../src/native-sidecar.mjs'
const root = fileURLToPath(new URL('../../../', import.meta.url))
const output = resolve(process.env.MIAOBB_RESOURCE_OUTPUT ?? join(root, 'artifacts/playback-v1/resource-browser'))
const mediaRoot = resolve(process.env.MIAOBB_RESOURCE_MEDIA ?? join(root, 'artifacts/playback-v1/m0/media'))
await mkdir(output, { recursive: true })
let nativeHost
if (process.env.MIAOBB_RESOURCE_HOST) {
  await mkdir(join(output, 'native'), { recursive: true })
  nativeHost = new NativeSidecarHost({ binaryPath: resolve(process.env.MIAOBB_RESOURCE_HOST), dataDirectory: join(output, 'native'), mediaExecutable: join(root, 'target/media-toolchain/linux/bin/ffmpeg'), sourceMode: 'fixture' })
}
const ts = createRequire(join(root, 'apps/web/package.json'))('typescript')
const scripts = new Map()
for (const name of ['SegmentedPlayback', 'ResourcePlaybackController', 'NativePlaybackResources', 'coverage']) {
  const source = await readFile(join(root, name.startsWith('Native') ? 'apps/web/src/hybrid/playback' : 'apps/web/src/playback', name + '.ts'), 'utf8')
  scripts.set('/' + name, ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } }).outputText.replaceAll('@/playback/', '/').replaceAll('@/hybrid/playback/', '/'))
}
const manifest = JSON.parse(await readFile(join(mediaRoot, 'manifest.json'), 'utf8'))
const files = new Map()
function register(bytes) {
  const hash = createHash('sha256').update(bytes).digest('hex'), path = '/media/' + hash.slice(0, 32)
  files.set(path, bytes)
  return { path, hash }
}
async function track(name) {
  const info = manifest[name], init = await readFile(join(mediaRoot, info.init)), registered = register(init)
  const fragments = []
  for (const [sequence, path] of info.segments.entries()) {
    const bytes = await readFile(join(mediaRoot, path)), file = register(bytes)
    const probe = spawnSync('ffprobe', ['-v', 'error', '-show_frames', '-show_streams', '-of', 'json', '-i', 'pipe:0'], { input: Buffer.concat([init, bytes]), maxBuffer: 8 * 1024 * 1024 })
    if (probe.status) throw Error(probe.stderr.toString())
    const data = JSON.parse(probe.stdout)
    const times = data.frames.map(frame => {
      const start = Number(frame.best_effort_timestamp_time)
      const rate = data.streams[0].avg_frame_rate.split('/').map(Number)
      const duration = frame.nb_samples ? frame.nb_samples / Number(data.streams[0].sample_rate) : Number(frame.duration_time ?? frame.pkt_duration_time ?? rate[1] / rate[0])
      assert.ok(Number.isFinite(start) && Number.isFinite(duration) && duration > 0, 'decoded frame timing required')
      return { start, end: start + duration }
    })
    const start = Math.min(...times.map(frame => frame.start)), end = Math.max(...times.map(frame => frame.end))
    fragments.push({ sequence, startTicks: Math.round(start * 1e6), durationTicks: Math.round((end - start) * 1e6), byteLength: bytes.length, sha256: file.hash, url: file.path })
  }
  const offset = Math.round((info.timestampOffset ?? 0) * 1e6)
  return { leaseId: name, generation: 'fixture-one', revision: 1, timelineReady: true, mime: info.mime, timescale: 1e6, timestampOffsetTicks: offset, initUrl: registered.path, initSha256: registered.hash, fragments, coverage: [{ startTicks: Math.max(0, fragments[0].startTicks + offset), endTicks: manifest.duration * 1e6 }], finalized: true }
}
const snapshot = { resourceId: 'fixture', timeline: { originMicros: 0, videoStartMicros: 0, audioStartMicros: 0, durationMicros: manifest.duration * 1e6 }, video: await track('video'), original: await track('original') }
const alternate = process.env.MIAOBB_RESOURCE_SWITCH ? await track('instrumental') : null
const index = `<!doctype html><html><body><video playsinline style="width:320px;height:180px"></video><script type="module">
import { ResourcePlaybackController } from '/ResourcePlaybackController';
import { NativePlaybackResources } from '/NativePlaybackResources';
const media=document.querySelector('video'), events=[];
const player=new ResourcePlaybackController(media, e=>events.push({...e,at:performance.now()}));
let released=0;
const transport={async requestPlayback(method,payload){
 if(${Boolean(nativeHost)}){if(method==='media.release')released++;const response=await fetch('/rpc',{method:'POST',body:JSON.stringify({method,payload})});const result=await response.json();if(result.error)throw Error(result.error);return result.value;}
 if(method==='system.handshake')return {selectedProtocolVersion:2,capabilities:['segmented-original-v1']};
 if(method==='media.release'){released++;return {released:true};}
 return (await fetch('/snapshot')).json();
}};
const resource=await NativePlaybackResources.resolve(transport,{source:{provider:'bilibili',videoId:'one',partId:'one',sourceVersion:''},quality:80});
window.probe={player,media,events,resource,async alternate(){const value=await (await fetch('/alternate')).json();return {get:async()=>value,read:(...args)=>resource.read(...args),release:async()=>{}}},released:()=>released,async frame(){
 const canvas=document.createElement('canvas');canvas.width=320;canvas.height=180;
 const ctx=canvas.getContext('2d');ctx.drawImage(media,0,0);let hash=2166136261;
 for(const value of ctx.getImageData(0,0,320,180).data)hash=Math.imul(hash^value,16777619);
 return {hash:hash>>>0,time:media.currentTime,width:media.videoWidth};
}};
</script></body></html>`
const server = createServer(async (request, response) => {
  const path = new URL(request.url, 'http://localhost').pathname
  if (path === '/rpc' && nativeHost) {
    try {
      let body = ''; for await (const chunk of request) { body += chunk; if (body.length > 1024 * 1024) throw Error('REQUEST_TOO_LARGE') }
      const { method, payload } = JSON.parse(body)
      if (!['system.handshake', 'media.resolve', 'media.get', 'media.release'].includes(method)) throw Error('UNSUPPORTED_PROBE_RPC')
      const value = await nativeHost.request(method, payload, 2)
      response.setHeader('Content-Type', 'application/json'); response.end(JSON.stringify({ value }))
    } catch (error) { response.setHeader('Content-Type', 'application/json'); response.end(JSON.stringify({ error: String(error) })) }
  }
  else if (path === '/') { response.setHeader('Content-Type', 'text/html'); response.end(index) }
  else if (scripts.has(path)) { response.setHeader('Content-Type', 'text/javascript'); response.end(scripts.get(path)) }
  else if (path === '/alternate') { response.setHeader('Content-Type', 'application/json'); response.end(JSON.stringify(alternate).replaceAll('\"/media/', '\"' + url + '/media/')) }
  else if (path === '/snapshot') { response.setHeader('Content-Type', 'application/json'); response.end(JSON.stringify(snapshot).replaceAll('"/media/', '"' + url + '/media/')) }
  else if (files.has(path)) response.end(files.get(path))
  else response.writeHead(404).end()
})
await new Promise(done => server.listen(Number(process.env.MIAOBB_PROBE_PORT ?? 0), '127.0.0.1', done))
const url = 'http://127.0.0.1:' + server.address().port
const results = []; let app, page, recorder, sinkId
const pcm = []; let pcmBytes = 0
function audioEvidence(start, expectedSilence = false, frequency = 440) {
  const data = Buffer.concat(pcm).subarray(start), count = data.length / 2
  let energy = 0, real = 0, imaginary = 0
  for (let i = 0; i < count; i++) {
    const value = data.readInt16LE(i * 2) / 32768
    energy += value * value
    real += value * Math.cos(2 * Math.PI * frequency * i / 48000)
    imaginary += value * Math.sin(2 * Math.PI * frequency * i / 48000)
  }
  const rms = Math.sqrt(energy / count), tone440 = Math.hypot(real, imaginary) / count
  assert.ok(count >= 24000, 'at least half a second of actual output required')
  if (expectedSilence) assert.ok(rms < 0.003, 'paused output must be silent')
  else assert.ok(rms > 0.01 && tone440 > 0.015, 'expected audible fixture track')
  return { samples: count, rms, toneAmplitude: tone440, frequency, expectedSilence }
}
try {
  if (!process.env.MIAOBB_PROBE_CDP) {
    const sink = 'miaobb_resource_' + Date.now()
    const created = spawnSync('pw-cli', ['create-node', 'adapter', `{ factory.name=support.null-audio-sink node.name=${sink} media.class=Audio/Sink object.linger=true node.virtual=true priority.session=0 audio.position=[ FL FR ] }`])
    assert.equal(created.status, 0)
    const nodes = JSON.parse(spawnSync('pw-dump').stdout)
    sinkId = nodes.find(n => n.info?.props?.['node.name'] === sink)?.id
    assert.ok(sinkId)
    process.env.PULSE_SINK = sink
    recorder = spawn('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-f', 'pulse', '-i', sink + '.monitor', '-ac', '1', '-ar', '48000', '-f', 's16le', 'pipe:1'])
    recorder.stdout.on('data', chunk => { pcm.push(chunk); pcmBytes += chunk.length })
    await new Promise((done, reject) => {
      const timeout = setTimeout(() => reject(Error('OUTPUT_CAPTURE_UNAVAILABLE')), 5000)
      recorder.once('error', error => { clearTimeout(timeout); reject(error) })
      recorder.stdout.once('data', () => { clearTimeout(timeout); done() })
    })
  }
  if (process.env.MIAOBB_PROBE_CDP) {
    app = await chromium.connectOverCDP(process.env.MIAOBB_PROBE_CDP)
    const targets = await (await fetch(process.env.MIAOBB_PROBE_CDP + '/json/list')).json()
    const attached = targets.filter(t => { const d = JSON.parse(t.description || '{}'); return d.attached && d.visible && d.width > 0 && d.height > 0 })
    assert.equal(attached.length, 1)
    for (const candidate of app.contexts()[0].pages()) {
      const session = await candidate.context().newCDPSession(candidate)
      const { targetInfo } = await session.send('Target.getTargetInfo'); await session.detach()
      if (targetInfo.targetId === attached[0].id) page = candidate
    }
    assert.ok(page); await page.goto(url)
  } else {
    app = await electron.launch({ args: [join(root, 'apps/desktop/test-support/playback-v1/main.cjs')], env: { ...process.env, MIAOBB_M0_URL: url } })
    page = await app.firstWindow()
  }
  page.on('pageerror', e => console.error(e))
  await page.waitForFunction(() => window.probe)
  await page.evaluate(async () => { await probe.player.load(probe.resource); probe.player.play() })
  await page.waitForFunction(() => probe.media.currentTime > 1 || probe.player.snapshot().state === 'error')
  assert.equal(await page.evaluate(() => probe.player.snapshot().state), 'playing')
  const first = await page.evaluate(() => probe.frame())
  const audioStart = pcmBytes
  await page.waitForTimeout(1200)
  const next = await page.evaluate(() => probe.frame())
  assert.notEqual(first.hash, next.hash); assert.ok(next.width > 0)
  results.push({ id: 'RESOURCE-DECODED-FRAMES', status: 'PASS', first, next })
  if (recorder) results.push({ id: 'RESOURCE-ORIGINAL-OUTPUT', status: 'PASS', evidence: audioEvidence(audioStart) })
  await page.evaluate(() => probe.player.pause())
  const paused = await page.evaluate(() => probe.media.currentTime)
  await page.waitForTimeout(250)
  const pauseStart = pcmBytes
  await page.waitForTimeout(600)
  assert.ok(Math.abs(await page.evaluate(() => probe.media.currentTime) - paused) < 0.05)
  if (recorder) results.push({ id: 'RESOURCE-PAUSED-OUTPUT', status: 'PASS', evidence: audioEvidence(pauseStart, true) })
  const beforeSeek = Date.now()
  await page.evaluate(async () => { await probe.player.seek(8); probe.player.play() })
  await page.waitForFunction(() => probe.media.currentTime > 8.2 || probe.player.snapshot().state === 'error')
  assert.equal(await page.evaluate(() => probe.player.snapshot().state), 'playing')
  results.push({ id: 'RESOURCE-SEEK-PAUSE', status: 'PASS', seekMs: Date.now() - beforeSeek })
  await page.waitForTimeout(1000)
  if (alternate) {
    for (const [mode, frequency] of [['instrumental', 880], ['original', 440]]) {
      const before = await page.evaluate(() => probe.media.currentTime)
      const started = Date.now()
      await page.evaluate(async mode => probe.player.switchAudio(mode === 'instrumental' ? await probe.alternate() : undefined), mode)
      await page.waitForFunction(() => probe.player.snapshot().state === 'playing')
      const elapsed = Date.now() - started
      const position = await page.evaluate(() => probe.media.currentTime)
      assert.ok(elapsed < 2000 && position >= before - 0.08 && position < before + 1, 'switch preserves source time within budget')
      await page.waitForTimeout(250)
      const start = pcmBytes
      await page.waitForTimeout(700)
      results.push({ id: 'RESOURCE-SWITCH-' + mode.toUpperCase(), status: 'PASS', elapsedMs: elapsed, before, position, output: recorder ? audioEvidence(start, false, frequency) : 'EXTERNAL_CAPTURE_REQUIRED' })
    }
  }
  await page.screenshot({ path: join(output, 'frame.png') })
  await page.evaluate(() => probe.player.dispose())
  assert.equal(await page.evaluate(() => probe.released()), 1)
  results.push({ id: 'RESOURCE-RELEASE', status: 'PASS' })
} catch (error) {
  results.push({ id: 'runner', status: 'FAIL', error: String(error) }); process.exitCode = 1
} finally {
  if (page) await writeFile(join(output, 'diagnostic.json'), JSON.stringify(await page.evaluate(() => ({position:probe.media.currentTime,ready:probe.media.readyState,buffered:Array.from({length:probe.media.buffered.length},(_,i)=>[probe.media.buffered.start(i),probe.media.buffered.end(i)]),tracks:[...probe.player.engine.buffers].map(([kind,b])=>({kind,ranges:Array.from({length:b.buffered.length},(_,i)=>[b.buffered.start(i),b.buffered.end(i)])}))})).catch(e=>String(e)),null,2))
  if (page) await writeFile(join(output, 'events.json'), JSON.stringify(await page.evaluate(() => window.probe?.events).catch(() => []), null, 2))
  await writeFile(join(output, 'results.json'), JSON.stringify({ scope: nativeHost ? 'Real Native Host protocol, original producer, gateway, resource controller and decoded frames; fixture upstream source, isolated real output capture; not final release' : 'Real resource controller and verified bytes with fixture resource metadata; not production Host end-to-end or audio-output gate', results }, null, 2))
  if (page) await page.evaluate(() => window.probe?.player.dispose()).catch(() => undefined)
  await app?.close(); nativeHost?.close()
  if (recorder) {
    recorder.kill('SIGINT')
    await new Promise(done => { recorder.once('exit', done); setTimeout(done, 3000).unref() })
    await writeFile(join(output, 'output.s16'), Buffer.concat(pcm))
  }
  if (sinkId) spawnSync('pw-cli', ['destroy', String(sinkId)])
  await new Promise(done => server.close(done))
}
console.log(JSON.stringify(results))
