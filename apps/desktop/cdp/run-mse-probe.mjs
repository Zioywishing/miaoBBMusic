import { _electron as electron, chromium } from 'playwright'
import { createServer } from 'node:http'
import { readFile, writeFile, mkdir, access } from 'node:fs/promises'
import { resolve, join, extname } from 'node:path'
import { createRequire } from 'node:module'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'
import { spawn, execFile } from 'node:child_process'

const root = fileURLToPath(new URL('../../../', import.meta.url))
const output = resolve(process.env.MIAOBB_M0_OUTPUT ?? join(root, 'artifacts/playback-v1/m0'))
const mediaRoot = resolve(process.env.MIAOBB_M0_MEDIA ?? join(output, 'media'))
const realOutput = join(output,'real-separation')
const require = createRequire(join(root, 'apps/web/package.json'))
const ts = require('typescript')
const source = await readFile(join(root, 'apps/web/src/playback/SegmentedPlayback.ts'), 'utf8')
const script = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 } }).outputText
const index = `<!doctype html><html><body><video style="width:320px;height:180px" playsinline></video><script type="module">
import { SegmentedPlayback } from '/controller.js';
const media = document.querySelector('video');
const events = [];
const player = new SegmentedPlayback(media, e => events.push({...e, at:performance.now()}));
const manifest = await (await fetch('/media/manifest.json')).json();
const read = async path => { const response = await fetch(path.startsWith('/')?path:'/media/' + path); if (!response.ok) throw Error('HTTP_' + response.status); return response.arrayBuffer(); };
let generation;
let audioName;
window.probe = {
  player, media, events, manifest,
  async open(audio = 'original', timestampOffset = 0) {
    audioName = audio;
    generation = await player.open({video:{mime:manifest.video.mime, init:await read(manifest.video.init)}, audio:{mime:manifest[audio].mime, init:await read(manifest[audio].init), timestampOffset:(manifest[audio].timestampOffset??0)+timestampOffset}}, manifest.duration);
    return generation;
  },
  async append(start, end) {
    for (let i=start;i<end;i++) {
      for (const [kind, track] of [['video','video'], ['audio',audioName]]) {
        if (manifest[track].segments[i]) await player.append(kind, await read(manifest[track].segments[i]), generation);
      }
    }
  },
  async frame() {
    const canvas = document.createElement('canvas'); canvas.width=320; canvas.height=180;
    const ctx=canvas.getContext('2d'); ctx.drawImage(media,0,0,320,180);
    const pixels=ctx.getImageData(0,0,320,180).data;
    let hash=2166136261; for(let i=0;i<pixels.length;i++) hash=Math.imul(hash^pixels[i],16777619);
    return {hash:hash>>>0, width:media.videoWidth, time:media.currentTime};
  }
};
</script></body></html>`
await mkdir(output, { recursive: true })
const server = createServer(async (request, response) => {
  try {
    const path = new URL(request.url, 'http://localhost').pathname
    if (path === '/') { response.setHeader('Content-Type', 'text/html'); response.end(index); return }
    if (path === '/controller.js') { response.setHeader('Content-Type', 'text/javascript'); response.end(script); return }
    if (/^\/separation\/(init\.mp4|\d{4}\.m4s)$/.test(path)) { response.setHeader('Content-Type','audio/mp4'); response.end(await readFile(join(realOutput,path.split('/').at(-1)))); return }
    const target = resolve(mediaRoot, '.' + path.slice('/media'.length))
    if (!path.startsWith('/media/') || !target.startsWith(mediaRoot + '/')) { response.writeHead(404).end(); return }
    response.setHeader('Content-Type', extname(target) === '.json' ? 'application/json' : 'video/mp4')
    response.end(await readFile(target))
  } catch { response.writeHead(404).end() }
})
await new Promise(resolve => server.listen(Number(process.env.MIAOBB_PROBE_PORT ?? 0), '127.0.0.1', resolve))
const url = `http://127.0.0.1:${server.address().port}`
const results = []
let app
let page
let recorder
let producer
const pcm = []
let pcmBytes = 0
const captureTimings=[]
let timingFrames=0
let timingLog=''
const audioWindows = []
async function captureCursor() {
  if(!process.env.MIAOBB_ANDROID_DEVICE)return pcmBytes
  const output=await new Promise((resolve,reject)=>execFile('adb',['-s',process.env.MIAOBB_ANDROID_DEVICE,'exec-out','run-as','com.miaobb.music.miaobbmusic_mobile.mediaprobe','wc','-c','files/probe-output.s16'],(error,stdout)=>error?reject(error):resolve(stdout)))
  const cursor=Number(output.trim().split(/\s+/)[0])
  if(!Number.isSafeInteger(cursor)||cursor<0)throw Error('Invalid Android capture cursor')
  return cursor
}
function toneEvidence(bytes, expected) {
  const samples = bytes.length / 2
  let energy = 0
  const magnitudes = [440,880].map(frequency => {
    let real = 0, imaginary = 0
    for (let i=0;i<samples;i++) {
      const value=bytes.readInt16LE(i*2)/32768
      if (frequency===440) energy+=value*value
      real+=value*Math.cos(2*Math.PI*frequency*i/48000)
      imaginary+=value*Math.sin(2*Math.PI*frequency*i/48000)
    }
    return Math.hypot(real,imaginary)/samples
  })
  const rms=Math.sqrt(energy/samples)
  assert.ok(samples > 24000,'audio capture shorter than 0.5s')
  assert.ok(rms>0.01,`output silence: RMS ${rms}`)
  const selected=expected===440?0:1
  assert.ok(magnitudes[selected]>0.015 && magnitudes[selected]>magnitudes[1-selected]*5,`wrong output track: ${JSON.stringify(magnitudes)}`)
  return {samples,rms,magnitudes,expected}
}
async function check(id, run) {
  const start = Date.now()
  try { const evidence = await run(); results.push({ id, status: 'PASS', durationMs: Date.now()-start, evidence }); console.log(`${id}: PASS`) }
  catch (error) { results.push({ id, status: 'FAIL', error: String(error), durationMs: Date.now()-start }); throw error }
}
try {
  if (process.env.PULSE_SINK && !process.env.MIAOBB_PROBE_CDP) {
    recorder=spawn('ffmpeg',['-hide_banner','-loglevel',process.env.MIAOBB_AV_SYNC?'info':'error',...(process.env.MIAOBB_AV_SYNC?['-copyts']:[]),'-f','pulse','-i',process.env.PULSE_SINK+'.monitor',...(process.env.MIAOBB_AV_SYNC?['-af','aresample=48000,aformat=channel_layouts=mono,ashowinfo']:[]),'-ac','1','-ar','48000','-f','s16le','pipe:1'])
    recorder.stdout.on('data',chunk => {pcm.push(chunk);pcmBytes+=chunk.length})
    recorder.stderr.on('data',chunk => {
      if(!process.env.MIAOBB_AV_SYNC){process.stderr.write(chunk);return}
      timingLog+=chunk.toString()
      let newline
      while((newline=timingLog.indexOf('\n'))>=0){
        const line=timingLog.slice(0,newline);timingLog=timingLog.slice(newline+1)
        const match=line.match(/n:\d+ pts:(-?\d+).*nb_samples:(\d+)/)
        if(match){captureTimings.push({framePosition:timingFrames,nanoTime:Number(match[1])*1e9/48000,wallOffsetMs:0});timingFrames+=Number(match[2])}
      }
    })
    await new Promise((resolve,reject) => {
      const timeout=setTimeout(() => reject(Error('Output loopback unavailable')),5000)
      recorder.once('error',error => {clearTimeout(timeout);reject(error)})
      recorder.stdout.once('data',() => {clearTimeout(timeout);resolve()})
    })
  }
  if (process.env.MIAOBB_PROBE_CDP) {
    app = await chromium.connectOverCDP(process.env.MIAOBB_PROBE_CDP)
    const targets=await (await fetch(process.env.MIAOBB_PROBE_CDP+'/json/list')).json();
    const attached=targets.filter(target=>{const d=JSON.parse(target.description||'{}');return d.attached&&d.visible&&d.width>0&&d.height>0});
    assert.equal(attached.length,1,'one attached Android WebView required');
    for(const candidate of app.contexts()[0].pages()){
      const session=await candidate.context().newCDPSession(candidate);
      const {targetInfo}=await session.send('Target.getTargetInfo');await session.detach();
      if(targetInfo.targetId===attached[0].id){page=candidate;break}
    }
    assert.ok(page,'attached Android WebView not exposed by CDP');
    await page.goto(url)
  } else {
    app = await electron.launch({ args: [join(root, 'apps/desktop/test-support/playback-v1/main.cjs')], env: { ...process.env, MIAOBB_M0_URL: url } })
    page = await app.firstWindow()
  }
  page.on('pageerror', error => console.error(error))
  await page.waitForFunction(() => window.probe)
  if (process.env.MIAOBB_AV_SYNC) {
    await check('M0-SYNC-MARKER-FRAMES',async()=>{
      await page.evaluate(async offset=>{
        await probe.open('original',offset); let cursor=Math.min(15,probe.manifest.video.segments.length); await probe.append(0,cursor);
        let feeding=false;probe.syncBufferSamples=[];probe.syncFeed=setInterval(async()=>{
          if(feeding)return;feeding=true;
          try{while(cursor<probe.manifest.video.segments.length && cursor*2<probe.media.currentTime+25){await probe.append(cursor,cursor+1);cursor++}await probe.player.trimBehind(10);
            const position=probe.media.currentTime;
            const tracks=[...probe.player.buffers].map(([kind,buffer])=>({kind,ranges:Array.from({length:buffer.buffered.length},(_,i)=>[buffer.buffered.start(i),buffer.buffered.end(i)])}));
            probe.syncBufferSamples.push({position,tracks});
            for(const track of tracks)for(const [start,end] of track.ranges){if(end-position>32.1||position-start>12.1)throw Error('MSE_BUFFER_BUDGET_EXCEEDED:'+JSON.stringify({position,track}))}
          }catch(error){probe.syncFeedError=String(error)}finally{feeding=false}
        },500);
        const canvas=document.createElement('canvas');canvas.width=16;canvas.height=16;
        const context=canvas.getContext('2d');let previous=false;probe.syncFrames=[];
        const frame=(now,metadata)=>{
          context.drawImage(probe.media,0,0,16,16);
          const white=context.getImageData(8,8,1,1).data[0]>200;
          if(white&&!previous)probe.syncFrames.push({mediaTime:metadata.mediaTime,displayWallMs:performance.timeOrigin+metadata.expectedDisplayTime,callbackWallMs:performance.timeOrigin+now});
          previous=white;probe.media.requestVideoFrameCallback(frame);
        };
        probe.media.requestVideoFrameCallback(frame);await probe.player.play();
      },Number(process.env.MIAOBB_AV_OFFSET??0));
      await page.waitForFunction(seconds=>probe.media.currentTime>seconds,Number(process.env.MIAOBB_SYNC_SECONDS??12),{timeout:(Number(process.env.MIAOBB_SYNC_SECONDS??12)+15)*1000});
      assert.equal(await page.evaluate(()=>probe.syncFeedError),undefined);
      const frames=await page.evaluate(()=>probe.syncFrames);
      await writeFile(join(output,'sync-buffer-samples.json'),JSON.stringify(await page.evaluate(()=>probe.syncBufferSamples)));
      assert.ok(frames.length>=10,'missing displayed marker transitions');
      await writeFile(join(output,'sync-frames.json'),JSON.stringify(frames,null,2));
      return {count:frames.length,offset:Number(process.env.MIAOBB_AV_OFFSET??0)};
    });
  } else if (process.env.MIAOBB_REAL_MODEL) {
    await check('M0-REAL-SEPARATION-WHILE-RUNNING',async () => {
      let finished=false
      let producerCode
      const logs=[]
      producer=spawn(join(root,'target/release/examples/separate_segmented'),[join(root,'artifacts/playback-v1/m0/input.wav'),process.env.MIAOBB_REAL_MODEL,realOutput],{cwd:root,env:{...process.env,LD_LIBRARY_PATH:[join(root,'target/release'),process.env.LD_LIBRARY_PATH].filter(Boolean).join(':')}})
      producer.stdout.on('data',chunk=>logs.push(chunk))
      producer.stderr.on('data',chunk=>logs.push(chunk))
      producer.on('close',code=>{finished=true;producerCode=code})
      const deadline=Date.now()+60_000
      let manifest
      do {
        if(Date.now()>deadline)throw Error('real producer timed out')
        await page.waitForTimeout(25)
        manifest=await readFile(join(realOutput,'progress.json'),'utf8').then(JSON.parse).catch(()=>null)
        if(finished&&producerCode!==0)throw Error(Buffer.concat(logs).toString())
      } while(!manifest || manifest.segments.length<3)
      await access(join(realOutput,'init.mp4'))
      await page.evaluate(async () => {
        probe.manifest.instrumental={mime:'audio/mp4; codecs="mp4a.40.2"',init:'/separation/init.mp4',segments:Array.from({length:9},(_,i)=>'/separation/'+String(i).padStart(4,'0')+'.m4s')}
        await probe.open('instrumental');await probe.append(0,3);await probe.player.play()
      })
      await page.waitForFunction(()=>probe.media.currentTime>0.1)
      const beforeCompletion=!finished
      assert.ok(beforeCompletion,'real producer already completed before decoded playback')
      let outputRmsBeforeCompletion=null
      if(recorder){
        const bytes=Buffer.concat(pcm);let energy=0
        for(let i=0;i<bytes.length;i+=2)energy+=(bytes.readInt16LE(i)/32768)**2
        outputRmsBeforeCompletion=Math.sqrt(energy/(bytes.length/2))
        assert.ok(outputRmsBeforeCompletion>0.0001,'no actual audio output before producer completion')
      }
      const first=await page.evaluate(()=>probe.frame())
      let appended=3
      while(!finished||appended<9){
        if(Date.now()>deadline)throw Error('real producer completion timed out')
        await page.waitForTimeout(30)
        manifest=await readFile(join(realOutput,'progress.json'),'utf8').then(JSON.parse)
        const available=Math.min(9,manifest.segments.length)
        if(available>appended){await page.evaluate(async ([start,end])=>probe.append(start,end),[appended,available]);appended=available}
        if(finished&&producerCode!==0)throw Error(Buffer.concat(logs).toString())
      }
      await page.waitForFunction(t=>probe.media.currentTime>t+1,first.time)
      const second=await page.evaluate(()=>probe.frame())
      assert.notEqual(first.hash,second.hash)
      await writeFile(join(output,'producer.log'),Buffer.concat(logs))
      if(recorder){
        // Actual output, not quality assessment; musical quality needs reference stems.
        const bytes=Buffer.concat(pcm);let energy=0
        for(let i=0;i<bytes.length;i+=2)energy+=(bytes.readInt16LE(i)/32768)**2
        assert.ok(Math.sqrt(energy/(bytes.length/2))>0.0001,'real separated output is silent')
      }
      return {beforeCompletion,outputRmsBeforeCompletion,first,second,producerCode,segments:appended,limits:'synthetic source through real ONNX; not music quality or calibrated sync'}
    })
  } else {
  await check('M0-ORIGINAL-FRAMES', async () => {
    await page.evaluate(async fault => { await probe.open(fault==='silence'?'silence':'original'); await probe.append(0,3); await probe.player.play() },process.env.MIAOBB_AUDIO_FAULT)
    await page.waitForFunction(() => probe.media.currentTime > 0.3)
    const first = await page.evaluate(() => probe.frame())
    await page.waitForFunction(t => probe.media.currentTime > t + 0.5, first.time)
    const second = await page.evaluate(() => probe.frame())
    assert.equal(second.width,320); assert.notEqual(first.hash,second.hash)
    const start=await captureCursor()
    await page.waitForFunction(t => probe.media.currentTime > t+1.2,second.time)
    audioWindows.push({id:'M0-ORIGINAL-OUTPUT',start,end:await captureCursor(),expected:440})
    return {first,second}
  })
  await check('M0-UNDERRUN-RESUME', async () => {
    await page.waitForFunction(() => probe.player.snapshot().state === 'buffering' && probe.media.currentTime > 5, null, {timeout:15000})
    const before = await page.evaluate(() => probe.media.currentTime)
    await page.waitForTimeout(500)
    assert.ok(Math.abs(await page.evaluate(() => probe.media.currentTime)-before)<0.1)
    await page.evaluate(() => probe.append(3,6))
    await page.waitForFunction(t => probe.media.currentTime > t+0.4, before)
    return {stalledAt:before,resumedAt:await page.evaluate(() => probe.media.currentTime)}
  })
  await check('M0-PAUSE-INTENT', async () => {
    await page.evaluate(() => probe.player.pause())
    const position = await page.evaluate(() => probe.media.currentTime)
    await page.evaluate(() => probe.append(6,9))
    await page.waitForTimeout(300)
    assert.equal(await page.evaluate(() => probe.media.paused),true)
    assert.ok(Math.abs(await page.evaluate(() => probe.media.currentTime)-position)<0.1)
  })
  await check('M0-SWITCH-SAME-POSITION', async () => {
    const position = await page.evaluate(() => probe.media.currentTime)
    await page.evaluate(async ({position,fault}) => { await probe.open(fault==='wrong-track'?'original':'instrumental'); await probe.append(0,9); await probe.player.seek(position); await probe.player.play() }, {position,fault:process.env.MIAOBB_AUDIO_FAULT})
    const after = await page.evaluate(() => probe.media.currentTime)
    assert.ok(Math.abs(after-position)<0.15)
    assert.equal(await page.locator('video').count(),1)
    assert.equal(await page.locator('audio').count(),0)
    await page.waitForFunction(t => probe.media.currentTime > t+0.3, after)
    const start=await captureCursor()
    await page.waitForFunction(t => probe.media.currentTime > t+1.5, after)
    audioWindows.push({id:'M0-INSTRUMENTAL-OUTPUT',start,end:await captureCursor(),expected:880})
    return {position,after}
  })
  await check('M0-STALE-GENERATION', async () => {
    const result = await page.evaluate(async () => {
      try { await probe.player.append('audio', new ArrayBuffer(0), 0); return 'accepted' } catch(e) { return e.name }
    })
    assert.equal(result,'AbortError')
    assert.notEqual(await page.evaluate(() => probe.player.snapshot().state),'error')
  })
  await check('M0-PLAY-REJECTION', async () => {
    const snapshot = await page.evaluate(async () => {
      probe.player.pause()
      const play=probe.media.play
      probe.media.play=() => Promise.reject(new DOMException('Injected rejection','NotAllowedError'))
      try { await probe.player.play() } catch {}
      probe.media.play=play
      return probe.player.snapshot()
    })
    assert.equal(snapshot.state,'error'); assert.equal(snapshot.desired,'paused')
    return snapshot
  })
  await check('M0-INTENT-ORDER', async () => {
    const snapshot=await page.evaluate(async()=>{
      await probe.open();await probe.append(0,3)
      const play=probe.media.play
      let rejectOld
      probe.media.play=()=>new Promise((_,reject)=>{rejectOld=reject})
      const old=probe.player.play().catch(()=>undefined)
      probe.player.pause()
      probe.media.play=play
      await probe.player.play()
      rejectOld(new DOMException('Superseded play','AbortError'))
      await old
      return probe.player.snapshot()
    })
    assert.equal(snapshot.desired,'playing');assert.notEqual(snapshot.state,'error')
    return snapshot
  })
  }
  await page.screenshot({path:join(output,'mse-probe.png')})
  if (recorder) {
    const bytes=Buffer.concat(pcm)
    for (const window of audioWindows) await check(window.id,async () => toneEvidence(bytes.subarray(window.start,window.end),window.expected))
  }
} catch(error) {
  console.error(error)
  process.exitCode=1
} finally {
  const events=page ? await page.evaluate(() => window.probe?.events).catch(() => []) : []
  await writeFile(join(output,'mse-probe.json'),JSON.stringify({url,results,events,audioWindows,audioCapture:recorder?'isolated output loopback':'NOT_RUN',limits:['synthetic media, not real separation','frame hashes are decode evidence, not calibrated AV sync','not a release-package test']},null,2))
  if (recorder) {
    recorder.kill('SIGINT');await writeFile(join(output,'output-48000-mono.s16'),Buffer.concat(pcm))
    if(process.env.MIAOBB_AV_SYNC){
      await writeFile(join(output,'output.s16'),Buffer.concat(pcm))
      await writeFile(join(output,'output.timing.json'),JSON.stringify({sampleRate:48000,timestamps:captureTimings}))
    }
  }
  if (producer && producer.exitCode===null) producer.kill('SIGTERM')
  if(page) await page.evaluate(() => {clearInterval(window.probe?.syncFeed);window.probe?.player.dispose()}).catch(() => {})
  await app?.close()
  server.close()
}
