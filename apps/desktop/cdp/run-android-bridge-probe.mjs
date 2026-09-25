import { chromium } from 'playwright'
import { createServer } from 'node:http'
import { readFile, mkdir, writeFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { fileURLToPath } from 'node:url'
import { join } from 'node:path'
import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
const root = fileURLToPath(new URL('../../../', import.meta.url))
const output = join(root, process.env.MIAOBB_BRIDGE_OUTPUT ?? (process.env.MIAOBB_LIVE_SOURCE ? 'artifacts/playback-v1/android-live-resource' : 'artifacts/playback-v1/android-async-bridge'))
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
let browser, page
const records = []
try {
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
  const codecs = await page.evaluate(() => Object.fromEntries(['audio/mp4; codecs="mp4a.40.2"','audio/mp4; codecs="fLaC"','audio/webm; codecs="opus"'].map(mime=>[mime,MediaSource.isTypeSupported(mime)])))
  records.push({id:'ANDROID-MSE-CODEC-SUPPORT',status:'OBSERVED',codecs})
  const result = await page.evaluate(async () => {
    const start = performance.now()
    const results = await Promise.all(Array.from({ length: 12 }, (_, index) => index % 2 ? transport.requestPlayback('system.handshake', {}) : transport.request('system.handshake', {})))
    return { elapsedMs: performance.now() - start, results }
  })
  result.results.forEach((reply, i) => assert.equal(reply.selectedProtocolVersion, i % 2 ? 2 : 1))
  assert.ok(result.results[1].capabilities.includes('segmented-original-v1'))
  records.push({ id: 'ANDROID-REAL-ASYNC-FFI', status: 'PASS', requests: 12, elapsedMs: result.elapsedMs })
  const state = await page.evaluate(() => transport.request('app.getBootstrapSnapshot', {}))
  assert.equal(state.platform, 'mobile')
  records.push({ id: 'ANDROID-BOOTSTRAP-AFTER-CONCURRENT-REQUESTS', status: 'PASS', platform: state.platform })
  await page.reload()
  await page.waitForFunction(() => window.transport && window.__miaoNativeReady)
  const handshake = await page.evaluate(() => transport.requestPlayback('system.handshake', {}))
  assert.equal(handshake.selectedProtocolVersion, 2)
  records.push({ id: 'ANDROID-WEBVIEW-RELOAD', status: 'PASS' })
  if (process.env.MIAOBB_BACKGROUND) {
    const task = await page.evaluate(() => transport.requestPlayback('separation.ensure', {
      source:{provider:'bilibili',videoId:'BV1LeWwz3EZU',partId:'32526765897',sourceVersion:''},
      modelHash:'e3167c87333a48548413e972a286bf40bf5694001d2853861eb1435953f02d63',
      processingVersion:'mdx-centered-istft-v2-44100-stereo-flac16-v3',requestId:crypto.randomUUID(),priority:80
    }))
    await writeFile(join(output,'admitted-task.json'),JSON.stringify(task,null,2))
    const device = process.env.MIAOBB_ANDROID_DEVICE ?? '192.168.124.10:46381'
    const pkg = 'com.miaobb.music.miaobbmusic_mobile.mediaprobe'
    const adb = args => { const result=spawnSync('adb',['-s',device,...args],{maxBuffer:8*1024*1024});assert.equal(result.status,0,result.stderr.toString());return result.stdout.toString() }
    let active
    for(let i=0;i<120;i++) {
      active=await page.evaluate(taskId=>transport.requestPlayback('separation.get',{taskId}),task.taskId)
      await writeFile(join(output,'latest-task.json'),JSON.stringify(active,null,2))
      if(active.state==='running' && active.phase==='inference' && active.generation>0) {
        const candidate=spawnSync('adb',['-s',device,'shell','run-as',pkg,'cat',`files/separation-v2/artifacts/${active.artifactKey}/generation-${active.generation}/instrumental/manifest.json`]);
        if(candidate.status===0 && JSON.parse(candidate.stdout).fragments.length>0)break
      }
      assert.ok(!['failed','cancelled','completed'].includes(active.state),JSON.stringify(active))
      await page.waitForTimeout(1000)
    }
    assert.equal(active.phase,'inference');assert.equal(active.state,'running')
    const relative=`files/separation-v2/artifacts/${active.artifactKey}/generation-${active.generation}/instrumental/manifest.json`
    const readManifest=()=>JSON.parse(adb(['shell','run-as',pkg,'cat',relative]))
    const first=readManifest();assert.equal(first.finalized,false)
    await writeFile(join(output,'before-ui-close.json'),JSON.stringify({task:active,manifest:first},null,2))
    adb(['shell','am','start','-n',pkg+'/com.miaobb.music.miaobbmusic_mobile.SeparationProbeActivity','--ez','close_ui_only','true'])
    await new Promise(done=>setTimeout(done,1500))
    const samples=[];let last=first
    for(let i=0;i<180;i++) {
      const activities=adb(['shell','dumpsys','activity','activities'])
      const services=adb(['shell','dumpsys','activity','services',pkg])
      assert.ok(!activities.split('\n').some(line=>line.includes('Hist #') && line.includes(pkg+'/')),'own UI activity must be absent')
      assert.ok(services.includes('SeparationService') && services.includes('isForeground=true'),'production foreground service must remain active')
      last=readManifest();samples.push({at:Date.now(),revision:last.revision,fragments:last.fragments.length,finalized:last.finalized})
      if(i===0){await writeFile(join(output,'closed-activities.txt'),activities);await writeFile(join(output,'foreground-services.txt'),services)}
      await writeFile(join(output,'background-progress.json'),JSON.stringify(samples,null,2))
      if(last.finalized)break
      if(last.error)throw Error(last.error)
      await new Promise(done=>setTimeout(done,3000))
    }
    assert.ok(samples.some(sample=>!sample.finalized && sample.fragments>first.fragments.length),'fragments must grow after all UI closed')
    assert.equal(last.finalized,true)
    records.push({id:'ANDROID-PRODUCTION-FGS-WITHOUT-UI',status:'PASS',taskId:task.taskId,firstFragments:first.fragments.length,lastFragments:last.fragments.length,samples:samples.length})
  }
  if (process.env.MIAOBB_LIVE_SOURCE) {
    const search = await page.evaluate(() => transport.request('search.videos', { query: '音视频同步 测试', cursor: '' }))
    assert.ok(search.items.length > 0)
    const videoId = search.items[0].id
    const detail = await page.evaluate(videoId => transport.request('video.getDetail', { videoId }), videoId)
    assert.ok(detail.parts.length > 0)
    const resource = await page.evaluate(async source => {
      const {NativePlaybackResources}=await import('/NativePlaybackResources')
      window.resource=await NativePlaybackResources.resolve(transport,{source,quality:64})
      return {resourceId:window.resource.resourceId}
    }, {provider:'bilibili',videoId,partId:detail.parts[0].id,sourceVersion:''})
    records.push({id:'ANDROID-LIVE-SOURCE-RESOLVE',status:'PASS',videoId,partId:detail.parts[0].id,resourceId:resource.resourceId})
    await page.evaluate(async()=>{
      const {ResourcePlaybackController}=await import('/ResourcePlaybackController')
      window.media=document.createElement('video');media.playsInline=true;media.style.cssText='display:block;width:320px;height:180px;border:3px solid red;background:black';document.body.append(media)
      window.events=[];window.player=new ResourcePlaybackController(media,e=>events.push(e));window.frames=[]
      const frame=(_,metadata)=>{frames.push({mediaTime:metadata.mediaTime,presentedFrames:metadata.presentedFrames});media.requestVideoFrameCallback(frame)}
      media.requestVideoFrameCallback(frame)
      await player.load(resource);player.play()
    })
    await page.waitForFunction(()=>window.frames.length>15 || player.snapshot().state==='error',{},{timeout:60000})
    const first=await page.evaluate(()=>({state:player.snapshot(),frame:frames.at(-1),width:media.videoWidth}))
    assert.notEqual(first.state.state,'error',JSON.stringify(first.state));assert.ok(first.width>0)
    await page.waitForTimeout(5000)
    const last=await page.evaluate(()=>({state:player.snapshot(),frame:frames.at(-1),width:media.videoWidth}))
    assert.ok(last.frame.mediaTime>first.frame.mediaTime+3)
    records.push({id:'ANDROID-LIVE-NATIVE-DECODED-FRAMES',status:'PASS',first,last})
    const visual=await page.evaluate(()=>{
      const bounds=media.getBoundingClientRect();const canvas=document.createElement('canvas');canvas.width=media.videoWidth;canvas.height=media.videoHeight;canvas.getContext('2d').drawImage(media,0,0);
      return {bounds:{x:bounds.x,y:bounds.y,width:bounds.width,height:bounds.height},image:canvas.toDataURL('image/png'),visibility:document.visibilityState}
    })
    assert.ok(visual.bounds.width>0 && visual.bounds.height>0)
    await writeFile(join(output,'decoded-frame.png'),Buffer.from(visual.image.split(',')[1],'base64'))
    await writeFile(join(output,'visual-state.json'),JSON.stringify({bounds:visual.bounds,visibility:visual.visibility},null,2))
    await page.screenshot({path:join(output,'live-frame.png')})
    const screen=spawnSync('adb',['-s',process.env.MIAOBB_ANDROID_DEVICE ?? '192.168.124.10:46381','exec-out','screencap','-p'])
    assert.equal(screen.status,0);await writeFile(join(output,'device-screen.png'),screen.stdout)
    await page.evaluate(()=>player.pause())
    const paused=await page.evaluate(()=>media.currentTime)
    await page.waitForTimeout(500)
    assert.ok(Math.abs(await page.evaluate(()=>media.currentTime)-paused)<0.05)
    await page.evaluate(()=>player.dispose())
    records.push({id:'ANDROID-LIVE-PAUSE-RELEASE',status:'PASS'})
  }
} catch (error) { records.push({ id: 'runner', status: 'FAIL', error: String(error) }); process.exitCode = 1 }
finally {
  if (page) {
    await writeFile(join(output,'playback-events.json'),JSON.stringify(await page.evaluate(()=>window.events ?? []).catch(()=>[]),null,2))
    await page.evaluate(()=>window.player?.dispose()).catch(()=>{})
  }
  await writeFile(join(output, 'results.json'), JSON.stringify({ scope: 'Installed debug APK: real WebView JavaScript channel, Dart codec/isolate, asynchronous Rust FFI and NativeHost; not media-output or release acceptance', records }, null, 2))
  await browser?.close(); await new Promise(done => server.close(done))
}
console.log(JSON.stringify(records))
