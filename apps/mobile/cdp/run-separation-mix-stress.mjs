// Real Android WebView + production Native, no fixture media or desktop inference.
import { connectPage } from '#cdp-client'
import { mkdir, writeFile } from 'node:fs/promises'
import { resolve, join } from 'node:path'
import assert from 'node:assert/strict'

const output = resolve(process.env.MIAOBB_STRESS_OUTPUT ?? join(import.meta.dirname, '../../../artifacts/android-separation/live'))
await mkdir(output, { recursive: true })
const timeout = Number(process.env.MIAOBB_STRESS_TIMEOUT ?? 180000)
const page = await connectPage(process.env.MIAOBB_CDP_ENDPOINT ?? 'http://127.0.0.1:9225', 60000)
const wait = ms => new Promise(done => setTimeout(done, ms))
const report = { platform: 'Android WebView / production Native', cases: [], errors: [], status: 'RUNNING' }
const save = () => writeFile(join(output, 'report.json'), JSON.stringify(report, null, 2))
const cases = [
  { id: 'BV1aF41177Zk', title: '无与伦比的美丽', artist: '苏打绿', kind: '合唱现场' },
  { id: 'BV1Ph41147d7', title: '晴天', artist: '周杰伦', kind: 'MV' },
].slice(0, Number(process.env.MIAOBB_STRESS_CASES ?? 2))
try {
  await page.waitFor("document.querySelector('[data-testid=app-ready]')", 'app ready', { forceRender: false })
  report.handshake = await page.nativeRequest('system.handshake')
  assert.equal(report.handshake.platform, 'mobile')
  // Install before any mixer is prepared. Keep actual media nodes, not stubbed audio.
  await page.evaluate(`(() => {
    window.__mixTest = { sources: [], gains: [], samples: [], events: [] };
    const Base = window.AudioContext;
    window.AudioContext = class extends Base {
      createMediaElementSource(element) { window.__mixTest.sources.push(element); return super.createMediaElementSource(element) }
      createGain() { const node = super.createGain(); window.__mixTest.gains.push(node); return node }
    };
    window.__mixTest.timer = setInterval(() => {
      const video = document.querySelector('video');
      const audio = window.__mixTest.sources.filter(element => element.tagName === 'AUDIO').at(-1);
      if (video) window.__mixTest.samples.push({at:performance.now(),time:video.currentTime,paused:video.paused,state:video.readyState,src:video.src,audioTime:audio?.currentTime,audioPaused:audio?.paused,gains:window.__mixTest.gains.slice(-3).map(node=>node.gain.value)});
    },100);
    for (const event of ['pause','waiting','emptied','error']) document.addEventListener(event,e=>{
      if(e.target?.tagName==='VIDEO')window.__mixTest.events.push({event,at:performance.now(),time:e.target.currentTime});
    },true);
  })()`)
  for (const item of cases) {
    const entry = { ...item, status: 'RUNNING', toggles: 0, coverage: [] }
    report.cases.push(entry); await save()
    let lease, task
    try {
      console.log('START', item.title)
      await page.nativeRequest('search.videos', { query: `${item.artist} ${item.title}`, cursor: '' })
      await page.nativeRequest('video.getDetail', { videoId: item.id })
      await page.navigateHash(`/video/${item.id}`)
      await page.waitFor("document.querySelector('[aria-label=立即播放]')", 'video detail', { forceRender: false })
      await page.clickByAria('立即播放')
      await page.waitFor("document.querySelector('video')?.currentTime > 1", 'original playing', { forceRender: false })
      await page.clickByAria('静音')
      await page.clickByAria('暂停')
      await page.waitFor("(() => { const v=document.querySelector('video'); return v&&Array.from({length:v.buffered.length},(_,i)=>v.buffered.end(i)-v.currentTime).some(x=>x>=25) })()", 'original prebuffer', { forceRender: false })
      await page.clickByAria('播放')
      await page.clickByAria('音频增强')
      await page.waitFor("document.querySelector('[aria-label=启用人声分离]:not(:disabled)')", 'verified GPU separation sidebar', { forceRender: false })
      await page.evaluate('window.__mixTest.samples=[];window.__mixTest.events=[];window.__mixTest.framesBefore=document.querySelector("video").getVideoPlaybackQuality()')
      const started = Date.now()
      await page.clickByAria('启用人声分离')
      for (let i=0;i<4;i++) {
        await page.clickByAria('启用人声分离'); await wait(120)
        await page.clickByAria('启用人声分离'); entry.toggles++
      }
      const sampleCoverage = async () => {
        const list = await page.playbackRequest('separation.list', { afterId: '', limit: 100 })
        task = list.tasks.find(t => t.source?.videoId === item.id)
        if (task?.artifactKey && task.generation>0) {
          let track
          try { track = lease ? await page.playbackRequest('artifact.get',{leaseId:lease}) : await page.playbackRequest('artifact.acquire',{artifactKey:task.artifactKey}) }
          catch (error) { if (String(error).includes('ARTIFACT_NOT_READY')) return; throw error }
          lease=track.leaseId
          const seconds = Math.max(0,...track.coverage.map(r=>r.endTicks/track.timescale))
          entry.coverage.push({ms:Date.now()-started,seconds,state:task.state})
          if(seconds && !entry.firstOutputMs)entry.firstOutputMs=Date.now()-started
        }
        if(['failed','cancelled','paused'].includes(task?.state))throw Error(`Task ${task.state}: ${task.error}`)
      }
      while (Date.now()-started < timeout) {
        await sampleCoverage(); await save()
        if (await page.evaluate('window.__mixTest.gains.at(-2)?.gain.value > .95')) { entry.firstMixMs=Date.now()-started;break }
        await wait(500)
      }
      assert.ok(entry.firstMixMs, 'stem never reached the live video position before deadline')
      for(let i=0;i<16;i++){
        await page.clickByAria('启用人声分离');await wait(120)
        await page.clickByAria('启用人声分离')
        await page.fillByAria('人声消除比例', String([.25,.5,.75,1][i%4]))
        await wait(600);entry.toggles++
      }
      await page.fillByAria('人声消除比例','1')
      // Observe sustained production with actual video decoding active, beyond toggles.
      const steadyStart=Date.now()
      while(Date.now()-steadyStart<45000){await sampleCoverage();await save();await wait(1000)}
      entry.runtime=(await page.nativeRequest('plugin.getSnapshot')).inferenceRuntime
      assert.equal(entry.runtime.accelerated,true,'the real model must use hardware inference')
      assert.equal(entry.runtime.deviceKind,'gpu')
      const observed=await page.evaluate('({samples:window.__mixTest.samples,events:window.__mixTest.events})')
      await writeFile(join(output, `${item.id}-samples.json`),JSON.stringify(observed))
      entry.frames=await page.evaluate('(()=>{const a=window.__mixTest.framesBefore,b=document.querySelector("video").getVideoPlaybackQuality();return {total:b.totalVideoFrames-a.totalVideoFrames,dropped:b.droppedVideoFrames-a.droppedVideoFrames}})()')
      entry.video={srcCount:new Set(observed.samples.map(s=>s.src)).size,pauses:observed.events.filter(e=>e.event==='pause'),emptied:observed.events.filter(e=>e.event==='emptied'),waitings:observed.events.filter(e=>e.event==='waiting'),advancedSeconds:observed.samples.at(-1).time-observed.samples[0].time}
      const mixed=observed.samples.filter(s=>s.gains[1]>.1&&!s.audioPaused)
      entry.mixedSamples=mixed.length
      entry.observedRatios=[.25,.5,.75,1].filter(ratio=>mixed.some(s=>Math.abs(s.gains[1]-ratio)<.01))
      entry.maximumMixedDriftMs=Math.max(0,...mixed.map(s=>Math.abs(s.time-s.audioTime)*1000))
      const produced=entry.coverage.filter(s=>s.seconds>0&&s.state==='running')
      const first=produced[0],last=produced.at(-1)
      entry.observedProducerSpeed=first&&last&&last.ms>first.ms?(last.seconds-first.seconds)/((last.ms-first.ms)/1000):null
      assert.equal(entry.video.srcCount,1);assert.equal(entry.video.pauses.length,0);assert.equal(entry.video.emptied.length,0)
      assert.ok(mixed.length>0);assert.ok(entry.video.advancedSeconds>30)
      assert.equal(entry.observedRatios.length,4,'all four mix ratios must reach the actual audio graph')
      assert.ok(entry.observedProducerSpeed>1, 'separation production did not exceed real time with video playing')
      entry.status='PASS'
    } catch(error){entry.status='FAIL';entry.error=String(error);entry.runtime=(await page.nativeRequest('plugin.getSnapshot').catch(()=>({}))).inferenceRuntime;entry.pageText=await page.evaluate('document.body.innerText').catch(()=>null)}
    finally {
      if(lease)await page.playbackRequest('artifact.release',{leaseId:lease}).catch(()=>{})
      const list=await page.playbackRequest('separation.list',{afterId:'',limit:100})
      for(const t of list.tasks.filter(t=>t.source?.videoId===item.id&&!['completed','cancelled','failed'].includes(t.state)))await page.playbackRequest('separation.cancel',{taskId:t.taskId,expectedRevision:t.revision,requestId:crypto.randomUUID()}).catch(()=>{})
      await page.navigateHash('/search');await save()
    }
    console.log('DONE',JSON.stringify(entry))
  }
  report.errors=page.errors
  report.status=report.cases.every(c=>c.status==='PASS')&&!report.errors.length?'PASS':'FAIL'
  await save();console.log(report.status,output)
  if(report.status!=='PASS')process.exitCode=1
} finally {await page.evaluate('clearInterval(window.__mixTest?.timer)').catch(()=>{});page.close()}
