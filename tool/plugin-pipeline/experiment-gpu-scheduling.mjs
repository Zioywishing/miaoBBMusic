// Temporary, real-application A/B. Never installs or rewrites a production plugin.
import assert from 'node:assert/strict'
import { createRequire } from 'node:module'
import { createHash } from 'node:crypto'
import { readFile, writeFile, mkdir } from 'node:fs/promises'
import { createServer } from 'node:http'
import { execFileSync, execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { join, resolve } from 'node:path'

const root = resolve(new URL('../../', import.meta.url).pathname)
const options = Object.fromEntries(process.argv.slice(2).map(arg => {
  const at = arg.indexOf('='); if (at < 0) throw Error('Use --name=value')
  return [arg.slice(2, at), arg.slice(at + 1)]
}))
const platform = options.platform ?? 'android', android = platform === 'android'
assert(['android', 'linux'].includes(platform), 'Unsupported platform')
if (android) assert(options.serial, 'An exact Android serial is required')
const output = resolve(options.output ?? `artifacts/plugin-pipeline/gpu-scheduling/${Date.now()}`)
const cdpUrl = options.cdp ?? `http://127.0.0.1:${android ? 9225 : 9222}`
const seconds = Number(options.seconds ?? 20), positionMs = Number(options.position ?? 1202240)
const variants = {
  A16: { wait: 16, planes: 64, tiles: 4096 },
  B4: { wait: 4, planes: 64, tiles: 4096 },
  C1: { wait: 1, planes: 64, tiles: 4096 },
  D4small: { wait: 4, planes: 16, tiles: 1024 },
}
const order = (options.order ?? 'A16,B4,C1,D4small').split(',')
assert(order.every(name => variants[name]) && order[0] === 'A16', 'Start with baseline A16')
assert(Number.isFinite(seconds) && seconds > 0 && Number.isFinite(positionMs))
const id = 'org.miaobb.separation', modelName = 'UVR_MDXNET_KARA.onnx', sessionId = `gpu-ab-${Date.now()}`
const adb = (...args) => execFileSync('adb', ['-s', options.serial, ...args], { encoding: 'utf8' })
const hash = bytes => createHash('sha256').update(bytes).digest('hex')
const requireWeb = createRequire(join(root, 'apps/web/package.json'))
const { build } = requireWeb('esbuild')
const { chromium } = createRequire(join(root, 'apps/desktop/package.json'))('playwright')
const referenceDir = resolve(root, options.reference ?? 'artifacts/plugin-pipeline/performance-v2/android-clean')
const fixture = new Map(await Promise.all(['input.f32', 'spectrum.f32', 'reference.f32'].map(async name => [`/${name}`, await readFile(join(referenceDir, name))])))
const referenceInfo = JSON.parse(await readFile(join(referenceDir, 'reference.f32.json')))
assert.equal(hash(fixture.get('/spectrum.f32')), referenceInfo.inputSha256)
await mkdir(join(output, 'numerical'), { recursive: true })
const bundles = new Map(), databases = [], report = { platform, sessionId, order, seconds, positionMs, referenceInfo, startedAt: new Date().toISOString(), trials: [], numerical: {} }
const save = () => writeFile(join(output, 'report.json'), JSON.stringify(report, null, 2) + '\n')
const server = createServer(async (req, res) => {
  res.setHeader('Access-Control-Allow-Origin', '*'); res.setHeader('Access-Control-Allow-Headers', 'Content-Type')
  res.setHeader('Cache-Control', 'no-store')
  if (req.method === 'OPTIONS') { res.writeHead(204); res.end(); return }
  const key = req.url.split('?')[0], body = fixture.get(key) ?? bundles.get(key)
  if (req.method === 'GET' && body) {
    res.setHeader('Content-Type', key.endsWith('.mjs') ? 'text/javascript' : 'application/octet-stream')
    res.end(body); return
  }
  if (req.method === 'POST' && /^\/numerical\/(A16|B4|C1|D4small)-(tensor|vocals|instrumental)\.f32$/.test(key)) {
    try {
      const chunks = []; let length = 0
      for await (const chunk of req) { length += chunk.length; if (length > 9 * 1024 * 1024) throw Error('Oversize output'); chunks.push(chunk) }
      await writeFile(join(output, key.slice(1)), Buffer.concat(chunks)); res.end('ok')
    } catch { res.writeHead(500); res.end('Output write failed') }
    return
  }
  res.writeHead(404); res.end()
})
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
const port = server.address().port, origin = `http://127.0.0.1:${port}`
let browser, page, saved, installed, awake, patched = false, unloaded = false
const request = (method, payload = {}) => page.evaluate(({ method, payload }) => window.miaoWeb.request(method, payload), { method, payload })
const call = (method, payload = {}) => request('plugins.call', { id, method, payload })
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
const replace = (source, from, to) => { assert(source.includes(from), `Patch target missing: ${from}`); return source.replaceAll(from, to) }

// All test-only instrumentation is bundled into the same compute worker as production.
const verification = `
self.__miaoGpuABConfig=AB_CONFIG;
self.__miaoGpuABVerify=async(url)=>{
 const begun=performance.now(),m=await model('UVR_MDXNET_KARA.onnx'),load=async name=>new Float32Array(await fetch(url+'/'+name).then(r=>r.arrayBuffer()));
 const [spectrum,reference,audio]=await Promise.all(['spectrum.f32','reference.f32','input.f32'].map(load));
 const digest=async data=>Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',data)),v=>v.toString(16).padStart(2,'0')).join('');
 const upload=async(name,data)=>{const r=await fetch(url+'/numerical/'+AB_CONFIG.variant+'-'+name+'.f32',{method:'POST',body:data});if(!r.ok)throw Error('NUMERICAL_UPLOAD_FAILED')};
 const result={config:AB_CONFIG,initializationMs:performance.now()-begun,dispatchesPerWindow:m.gpu.steps.length+2,tensors:[]};
 for(const [name,input]of [['real',spectrum],['zero',new Float32Array(spectrum.length)],['scaled',Float32Array.from(spectrum,v=>v*.37)]]){
  const output=await m.gpu.run(input),item={name,gpuMs:m.gpu.lastInferenceMs,sha256:await digest(output),length:output.length,finite:output.every(Number.isFinite)};
  if(name==='real'){let sq=0,ref=0,max=0;for(let i=0;i<output.length;i++){const e=output[i]-reference[i];sq+=e*e;ref+=reference[i]*reference[i];max=Math.max(max,Math.abs(e))}item.cpuReference={relativeL2:Math.sqrt(sq/ref),maxAbs:max};await upload('tensor',output)}
  result.tensors.push(item)
 }
 const at=performance.now(),parts=await infer({data:audio,sampleRate:48000,frames:audio.length/2},'UVR_MDXNET_KARA.onnx',new AbortController().signal);
 result.fullWindowMs=performance.now()-at;result.stems={};let error=0;
 for(const name of ['vocals','instrumental']){result.stems[name]={sha256:await digest(parts[name]),length:parts[name].length,finite:parts[name].every(Number.isFinite)};await upload(name,parts[name])}
 for(let i=0;i<audio.length;i++)error=Math.max(error,Math.abs(audio[i]-(parts.vocals[i]+parts.instrumental[i])));
 result.reconstructionMaxError=error;return result
};
`

async function compile(variant, trialId) {
  const config = { ...variants[variant], variant, trialId }
  const dbName = `miaobb.plugin.${id}.${trialId}`; databases.push(dbName)
  const result = await build({ entryPoints: [join(root, 'plugins/separation/web/compute.worker.js')], bundle: true, write: false, minify: true, format: 'esm', platform: 'browser', target: 'chrome121', legalComments: 'eof', plugins: [{ name: 'ab-only', setup(build) {
    build.onLoad({ filter: /\/(mdx-gpu|compute\.worker)\.js$/ }, async ({ path }) => {
      let source = await readFile(path, 'utf8')
      if (path.endsWith('/mdx-gpu.js')) {
        const waiting = /\(i\+1\)%\d+===0/g
        assert.equal(source.match(waiting)?.length, 1, 'GPU completion boundary missing or ambiguous')
        source = source.replace(waiting, `(i+1)%${config.wait}===0`)
        source = replace(source, 'plane+=64', `plane+=${config.planes}`)
        source = replace(source, 'Math.min(64,s.N*s.H-plane)', `Math.min(${config.planes},s.N*s.H-plane)`)
        source = replace(source, 'tile===4?4096:8192', `tile===4?${config.tiles}:8192`)
      } else {
        source = replace(source, '`miaobb.plugin.${id}`', JSON.stringify(dbName))
        source += verification.replaceAll('AB_CONFIG', JSON.stringify(config))
      }
      return { contents: source, loader: 'js' }
    })
  } }] })
  const bytes = result.outputFiles[0].contents
  bundles.set(`/${trialId}.mjs`, bytes)
  await writeFile(join(output, `${trialId}.mjs`), bytes)
  return { url: `${origin}/${trialId}.mjs`, sha256: hash(bytes), dbName, config }
}

async function workerSession(trialId) {
  const targets = await fetch(`${cdpUrl}/json/list`).then(r => r.json())
  for (const target of targets.filter(target => target.type === 'worker' && target.url.startsWith('blob:'))) {
    const socket = new WebSocket(target.webSocketDebuggerUrl)
    await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject })
    let sequence = 0; const pending = new Map()
    socket.onmessage = ({ data }) => { const reply = JSON.parse(data); const item = pending.get(reply.id); if (!item) return; pending.delete(reply.id); reply.error ? item.reject(Error(JSON.stringify(reply.error))) : item.resolve(reply.result) }
    const evaluate = expression => new Promise((resolve, reject) => {
      const id = ++sequence, timer = setTimeout(() => { pending.delete(id); reject(Error('WORKER_EVALUATION_TIMEOUT')) }, 90000)
      pending.set(id, { resolve: value => { clearTimeout(timer); resolve(value) }, reject: error => { clearTimeout(timer); reject(error) } })
      socket.send(JSON.stringify({ id, method: 'Runtime.evaluate', params: { expression, awaitPromise: true, returnByValue: true } }))
    }).then(reply => { if (reply.exceptionDetails) throw Error(JSON.stringify(reply.exceptionDetails)); return reply.result.value })
    if (await evaluate('self.__miaoGpuABConfig?.trialId') === trialId) return { evaluate, close: () => socket.close() }
    socket.close()
  }
  throw Error('Experiment worker did not load')
}

async function unload() {
  await request('player.pause'); await request('player.setNodes', { nodes: [] })
  await page.evaluate(() => window.__miaoGpuExperiment.pipeline.rpc('unload', { pluginId: 'org.miaobb.separation' }))
  unloaded = true
}

try {
  if (android) {
    adb('reverse', `tcp:${port}`, `tcp:${port}`)
    awake = adb('shell', 'settings', 'get', 'global', 'stay_on_while_plugged_in').trim()
    adb('shell', 'settings', 'put', 'global', 'stay_on_while_plugged_in', '7')
    adb('shell', 'input', 'keyevent', 'KEYCODE_WAKEUP')
  }
  browser = await chromium.connectOverCDP(cdpUrl)
  page = browser.contexts().flatMap(context => context.pages()).find(page => page.url().includes('/index.html'))
  assert(page)
  assert.equal(await page.evaluate(() => document.visibilityState), 'visible')
  saved = { graph: await request('player.getGraph'), snapshot: await request('player.snapshot') }
  assert(saved.graph.source && !saved.graph.edges, 'Requires an open automatic graph')
  assert(saved.snapshot.rate === 1, 'Use normal playback rate for this experiment')
  assert(positionMs + seconds * 1000 + 15000 < saved.snapshot.durationMs)
  installed = await request('plugins.assets', { id })
  assert.equal(installed.manifest.files[modelName], referenceInfo.modelSha256)
  assert((await call('plugin.settings.get')).autoPrecompute !== true, 'Disable automatic background jobs before profiling')
  assert(!(await call('plugin.tasks.list')).items.some(task => ['running', 'queued'].includes(task.state)), 'Stop background tasks first')
  const baseline = await build({ entryPoints: [join(root, 'plugins/separation/web/compute.worker.js')], bundle: true, write: false, minify: true, format: 'esm', platform: 'browser', target: 'chrome121', legalComments: 'eof' })
  assert.equal(hash(baseline.outputFiles[0].contents), installed.manifest.files['compute.worker.mjs'], 'Local baseline differs from installed plugin')
  report.saved = saved; report.plugin = { version: installed.manifest.version, files: installed.manifest.files }
  report.environment = await page.evaluate(() => ({ userAgent: navigator.userAgent, hardwareConcurrency: navigator.hardwareConcurrency }))
  await save()
  await page.evaluate(() => {
    if (window.__miaoGpuExperiment) throw Error('Experiment already running')
    const provides = document.querySelector('#app').__vue_app__._context.provides
    const services = Reflect.ownKeys(provides).map(key => provides[key]).find(value => value?.player && value?.plugins)
    const pipeline = services.webPipeline, originalHost = pipeline.host
    const state = window.__miaoGpuExperiment = { pipeline, originalHost, url: null, replacements: 0 }
    pipeline.host = async (method, payload = {}) => {
      const result = await originalHost(method, payload)
      if (method === 'plugins.assets' && payload.id === 'org.miaobb.separation' && state.url) {
        result.assets['compute.worker.mjs'] = state.url; state.replacements++
      }
      return result
    }
  }); patched = true
  for (let index = 0; index < order.length; index++) {
    const variant = order[index], trialId = `${sessionId}-${index}-${variant}`, trial = { index, variant, startedAt: new Date().toISOString() }
    report.trials.push(trial); await save()
    if (!unloaded) await unload()
    trial.bundle = await compile(variant, trialId)
    await page.evaluate(url => { window.__miaoGpuExperiment.url = url }, trial.bundle.url)
    await call('separation.status'); unloaded = false
    const worker = await workerSession(trialId)
    try {
      {
        const result = await worker.evaluate(`self.__miaoGpuABVerify(${JSON.stringify(origin)})`)
        assert(result.tensors.every(item => item.finite)); assert(result.tensors[0].cpuReference.relativeL2 < 1e-4)
        assert(Object.values(result.stems).every(item => item.finite))
        trial.numerical = result
        if (report.numerical.A16) {
          const baseline = report.numerical.A16
          result.exactTensorMatch = result.tensors.every((item, i) => item.sha256 === baseline.tensors[i].sha256)
          result.exactStemMatch = Object.keys(result.stems).every(name => result.stems[name].sha256 === baseline.stems[name].sha256)
          assert(result.exactTensorMatch && result.exactStemMatch, 'Candidate changed FP32 output')
        }
        report.numerical[variant] ??= result
        console.log(JSON.stringify({ variant, numerical: result })); await save()
      }
    } finally { worker.close() }
    const nodes = [{ pluginId: id, nodeId: 'mix', instanceId: 'scheduling-ab', configuration: { model: modelName }, parameters: { 0: 1, 1: 0, 2: 1 } }]
    await request('player.setNodes', { nodes }); await request('player.seek', { positionMs }); await request('player.play')
    const start = Date.now()
    for (;;) {
      const value = await request('player.snapshot')
      if (value.state === 'error') throw Error(value.error)
      if (value.state === 'playing' && value.positionMs > positionMs + 1000) break
      assert(Date.now() - start < 90000, 'Playback startup timeout'); await sleep(100)
    }
    trial.profileDirectory = join(output, `trial-${index}-${variant}`)
    console.log(`Measuring ${index + 1}/${order.length}: ${variant}`)
    const child = await promisify(execFile)(process.execPath, [join(root, 'tool/plugin-pipeline/profile-frames.mjs'), `--seconds=${seconds}`, `--cdp=${cdpUrl}`, `--output=${trial.profileDirectory}`, `--trace=${options.trace === 'true'}`], { cwd: root, timeout: (seconds + 120) * 1000 })
    console.log(child.stdout.trim())
    const profile = JSON.parse(await readFile(join(trial.profileDirectory, 'report.json')))
    trial.measurement = profile.scenarios[0]
    const processing = trial.measurement.summary.processing[0]
    assert(processing.inferenceRuns >= Math.floor(seconds / 5.78) - 1 && processing.cacheHits === 0, 'Measurement did not execute uncached inference')
    // Drain writes and release the worker before comparing actual playback-window PCM.
    await unload()
    trial.cacheOutputs = await page.evaluate(async name => {
      const db = await new Promise((resolve, reject) => { const r = indexedDB.open(name); r.onsuccess = () => resolve(r.result); r.onerror = () => reject(r.error) })
      try {
        const records = await new Promise((resolve, reject) => {
          const t = db.transaction('files'), s = t.objectStore('files'), keys = s.getAllKeys(), values = s.getAll()
          t.oncomplete = () => resolve(keys.result.map((key, i) => ({ key, data: values.result[i] })))
          t.onerror = () => reject(t.error)
        })
        const result = []
        for (const { key, data } of records) if (String(key).startsWith('cache:')) {
          const digest = await crypto.subtle.digest('SHA-256', data)
          result.push({ key, sha256: Array.from(new Uint8Array(digest), v => v.toString(16).padStart(2, '0')).join(''), samples: data.length })
        }
        return result
      } finally { db.close() }
    }, trial.bundle.dbName)
    const baselineTrial = report.trials[0]
    if (index) {
      const baseline = new Map(baselineTrial.cacheOutputs.map(item => [item.key, item]))
      const common = trial.cacheOutputs.filter(item => baseline.has(item.key))
      const playback = common.filter(item => !item.key.endsWith(`:${hash(fixture.get('/input.f32'))}`))
      trial.playbackPcmComparison = { commonWindows: common.length, playbackWindows: playback.length, exactMatch: common.every(item => item.sha256 === baseline.get(item.key).sha256), samples: common.reduce((sum, item) => sum + item.samples, 0), playbackSamples: playback.reduce((sum, item) => sum + item.samples, 0) }
      assert(playback.length >= Math.floor(seconds / 5.78) && trial.playbackPcmComparison.exactMatch, 'Actual playback PCM changed')
    }
    if (android) trial.thermal = adb('shell', 'dumpsys', 'thermalservice').match(/Thermal Status: \d+/)?.[0]
    trial.finishedAt = new Date().toISOString(); await save()
  }
  report.status = 'COMPLETE'
} catch (error) {
  report.status = 'FAILED'; report.error = error.stack; throw error
} finally {
  report.cleanup = {}
  if (patched) {
    try {
      if (!unloaded) await unload()
      await page.evaluate(() => { const state = window.__miaoGpuExperiment; state.pipeline.host = state.originalHost; delete window.__miaoGpuExperiment })
      await request('player.setNodes', { nodes: saved.graph.nodes, edges: saved.graph.edges })
      await request('player.seek', { positionMs: saved.snapshot.positionMs })
      if (saved.snapshot.desired === 'playing') await request('player.play')
      report.cleanup.restored = true
    } catch (error) { report.cleanup.restoreError = error.stack; report.status = 'RESTORE_FAILED'; process.exitCode = 1 }
    for (const name of databases) {
      try {
        await page.evaluate(name => new Promise((resolve, reject) => { const r = indexedDB.deleteDatabase(name); r.onsuccess = () => resolve(); r.onerror = () => reject(r.error); r.onblocked = () => reject(Error('EXPERIMENT_DATABASE_OPEN')) }), name)
      } catch (error) { (report.cleanup.databaseErrors ??= []).push({ name, error: String(error) }) }
    }
  }
  await browser?.close()
  await new Promise(resolve => server.close(resolve))
  if (android) {
    adb('reverse', '--remove', `tcp:${port}`)
    if (awake !== undefined) adb('shell', 'settings', 'put', 'global', 'stay_on_while_plugged_in', awake)
  }
  report.finishedAt = new Date().toISOString(); await save()
}
