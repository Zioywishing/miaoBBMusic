import { chromium } from 'playwright'
import { createServer } from 'node:http'
import { readFile, mkdir, writeFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { fileURLToPath } from 'node:url'
import { join } from 'node:path'
import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
const root = fileURLToPath(new URL('../../../', import.meta.url))
const output = join(root, process.env.MIAOBB_BRIDGE_OUTPUT ?? 'artifacts/playback-v1/android-system-job')
await mkdir(output, { recursive: true })
const ts = createRequire(join(root, 'apps/web/package.json'))('typescript')
const script = ts.transpileModule(await readFile(join(root, 'apps/web/src/hybrid/FlutterChannelTransport.ts'), 'utf8'), { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } }).outputText
const modules = new Map()
for (const name of ['ResourcePlaybackController','SegmentedPlayback','NativePlaybackResources','coverage']) {
  modules.set('/'+name, ts.transpileModule(await readFile(join(root,name.startsWith('Native') ? 'apps/web/src/hybrid/playback' : 'apps/web/src/playback',name+'.ts'),'utf8'), {compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ES2022}}).outputText.replaceAll('@/playback/', '/').replaceAll('@/hybrid/playback/', '/'))
}
const server = createServer((request, response) => {
  if (modules.has(request.url)) { response.setHeader('Content-Type','text/javascript'); response.end(modules.get(request.url)); return }

  if (request.url === '/transport.js') { response.setHeader('Content-Type', 'text/javascript'); response.end(script) }
  else { response.setHeader('Content-Type', 'text/html'); response.end('<!doctype html><p>Native bridge verification</p><script type="module">import {FlutterChannelTransport} from "/transport.js"; window.transport=new FlutterChannelTransport();</script>') }
})
await new Promise(done => server.listen(18765, '127.0.0.1', done))
const device=process.env.MIAOBB_ANDROID_DEVICE??'192.168.124.10:46381';const pkg='com.miaobb.music.miaobbmusic_mobile.mediaprobe'
const adb=args=>{const r=spawnSync('adb',['-s',device,...args],{maxBuffer:8*1024*1024});assert.equal(r.status,0,r.stderr.toString());return r.stdout.toString()}
let browser, page
const records = []
try {
  const connect=spawnSync('python3',[join(root,'tool/playback-v1/android-probe.py'),device,'connect']);assert.equal(connect.status,0,connect.stderr.toString())
  browser = await chromium.connectOverCDP('http://127.0.0.1:9228')
  const targets = await (await fetch('http://127.0.0.1:9228/json/list')).json()
  const visible = targets.filter(t => { const d = JSON.parse(t.description || '{}'); return d.attached && d.visible && d.width > 0 && d.height > 0 })
  assert.equal(visible.length, 1)
  for (const candidate of browser.contexts()[0].pages()) {
    const session = await candidate.context().newCDPSession(candidate)
    const { targetInfo } = await session.send('Target.getTargetInfo'); await session.detach()
    if (targetInfo.targetId === visible[0].id) page = candidate
  }
  assert.ok(page)
  await page.goto('http://127.0.0.1:18765')
  await page.waitForFunction(() => window.transport && window.__miaoNativeReady)
  const rule=await page.evaluate(()=>transport.requestPlayback('scheduler.putRule', {
    id:'real-background-without-player',revision:0,enabled:true,
    source:{provider:'bilibili',videoId:'BV1LeWwz3EZU',partId:'32526765897',sourceVersion:''},
    modelHash:'e3167c87333a48548413e972a286bf40bf5694001d2853861eb1435953f02d63',
    processingVersion:'mdx-centered-istft-v2-44100-stereo-flac16-v3',priority:20
  }))
  await writeFile(join(output,'rule.json'),JSON.stringify(rule,null,2))
  adb(['shell','am','start','-n',pkg+'/com.miaobb.music.miaobbmusic_mobile.SeparationProbeActivity','--ez','close_ui_only','true'])
  await new Promise(done=>setTimeout(done,1500))
  const launch=adb(['shell','cmd','jobscheduler','run','-s',pkg,'8401'])
  await writeFile(join(output,'os-launch.txt'),launch);assert.ok(launch.includes('Running job'))
  const samples=[];let complete=false
  for(let i=0;i<180;i++) {
    const activities=adb(['shell','dumpsys','activity','activities'])
    assert.ok(!activities.split('\n').some(line=>line.includes('Hist #')&&line.includes(pkg+'/')))
    const services=adb(['shell','dumpsys','activity','services',pkg])
    assert.ok(!services.includes('isForeground=true'),'No foreground service may execute this test')
    const files=adb(['shell','run-as',pkg,'find','files/separation-v2/artifacts','-name','manifest.json']).trim().split('\n').filter(Boolean)
    const manifests=files.map(path=>({path,manifest:JSON.parse(adb(['shell','run-as',pkg,'cat',path]))}))
    const sample={at:Date.now(),manifests:manifests.map(({path,manifest:m})=>({path,revision:m.revision,fragments:m.fragments.length,finalized:m.finalized,error:m.error}))}
    samples.push(sample);await writeFile(join(output,'progress.json'),JSON.stringify(samples,null,2))
    for(const m of sample.manifests)assert.ok(!m.error,m.error)
    if(sample.manifests.some(m=>m.finalized)){complete=true;break}
    if(i===0){await writeFile(join(output,'activities.txt'),activities);await writeFile(join(output,'services.txt'),services)}
    await new Promise(done=>setTimeout(done,2000))
  }
  assert.ok(complete,'real model must finalize under OS job without any UI')
  assert.ok(samples.some(s=>s.manifests.some(m=>m.fragments>0&&!m.finalized)))
  records.push({id:'ANDROID-OS-JOB-NO-UI-NO-FGS',status:'PASS',samples:samples.length})
}catch(error){records.push({id:'runner',status:'FAIL',error:String(error)});process.exitCode=1}
finally{await browser?.close();await writeFile(join(output,'results.json'),JSON.stringify({scope:'Real model in production JobService; OS opportunity forced through jobscheduler run -s with constraints respected, not natural scheduling latency',records},null,2));await new Promise(done=>server.close(done))}
console.log(JSON.stringify(records))
