// Measure presented frames and process CPU with a visible player and local inference.
import { chromium } from 'playwright'
import { readFile, writeFile, mkdir } from 'node:fs/promises'
import { spawn } from 'node:child_process'
import { resolve } from 'node:path'
const root = resolve(import.meta.dirname, '../../..')
const out = resolve(root, 'artifacts/playback-quality-performance')
await mkdir(out, { recursive: true })
const tag = process.env.MIAOBB_MEASURE_TAG ?? 'before'
const browser = await chromium.connectOverCDP('http://127.0.0.1:9224')
const page = browser.contexts()[0].pages()[0]
const sleep = ms => new Promise(r => setTimeout(r, ms))
const report = { tag, phases: [] }
try {
  // Use the same video and requested resolution across runs.
  await page.evaluate(async () => { await window.miaoNative.request('video.getDetail', { videoId: 'BV1h9n96tEmf' }); location.hash = '/video/BV1h9n96tEmf' })
  await page.getByRole('button', { name: '立即播放', exact: true }).click()
  await page.waitForFunction(() => { const v = document.querySelector('video'); return v && !v.paused && v.readyState === 4 && v.currentTime > 3 }, undefined, { timeout: 60000 })
  await sleep(2000)
  await page.evaluate(() => {
    const v = document.querySelector('video')
    window.__frames = []
    const frame = (now, m) => { __frames.push({ now, media: m.mediaTime, presented: m.presentedFrames, decode: m.processingDuration }); v.requestVideoFrameCallback(frame) }
    v.requestVideoFrameCallback(frame)
  })
  const processCpu = async pid => { try { const text = await readFile(`/proc/${pid}/stat`, 'utf8'); const parts = text.slice(text.lastIndexOf(')') + 2).split(' '); return { ticks: +parts[11] + +parts[12], threads: +parts[17] } } catch { return { ticks: 0, threads: 0 } } }
  const measure = async (name, duration, pid) => {
    await page.evaluate(() => { window.__frames = [] })
    const start = await page.evaluate(() => {const v=document.querySelector('video'), q=v.getVideoPlaybackQuality();return{time:v.currentTime,total:q.totalVideoFrames,dropped:q.droppedVideoFrames}})
    const samples = []; let prev = await processCpu(pid), prevAt = Date.now()
    for(let t=0;t<duration;t++) {
      await sleep(1000)
      const now=Date.now(), cpu=await processCpu(pid)
      const gpu=Number(await readFile('/sys/class/drm/card1/device/gpu_busy_percent','utf8').catch(()=>'-1'))
      samples.push({cpuPercent:cpu.ticks ? Math.max(0,(cpu.ticks-prev.ticks)*1000/(now-prevAt)) : null,threads:cpu.threads,gpu});prev=cpu;prevAt=now
    }
    const frames=await page.evaluate(()=>window.__frames)
    const end=await page.evaluate(()=>{const v=document.querySelector('video'),q=v.getVideoPlaybackQuality();return{time:v.currentTime,total:q.totalVideoFrames,dropped:q.droppedVideoFrames,ready:v.readyState}})
    const gaps=frames.slice(1).map((f,i)=>f.now-frames[i].now).sort((a,b)=>a-b)
    const phase={name,start,end,samples,frameCount:frames.length,maxFrameGapMs:Math.max(0,...gaps),p95FrameGapMs:gaps[Math.floor(gaps.length*.95)],gapsOver100ms:gaps.filter(x=>x>100).length,frames}
    report.phases.push(phase);await writeFile(`${out}/${tag}.json`,JSON.stringify(report,null,2));console.log(JSON.stringify({...phase,frames:undefined,samples:undefined}))
  }
  await measure('playback-only',12,Number(process.env.MIAOBB_NATIVE_PID ?? 0))
  const child=spawn(process.env.MIAOBB_BENCHMARK ?? resolve(root,'target/release/examples/benchmark_separation'), [resolve(process.env.MIAOBB_MEASURE_MODEL ?? '/home/miaospring/.config/miaobbmusic-desktop/models/UVR-MDX-NET-Inst_HQ_3.onnx'),`${out}/${tag}-pcm`,resolve(root,process.env.MIAOBB_MEASURE_CLIP ?? 'artifacts/android-separation/sodagreen-90s.m4a')], {cwd:root,env:{...process.env,LD_LIBRARY_PATH:resolve(root,'target/release')}})
  let stdout='',stderr=''; child.stdout.on('data',d=>stdout+=d); child.stderr.on('data',d=>stderr+=d)
  const done=new Promise(r=>child.on('exit',r))
  await measure('playback-and-inference',Number(process.env.MIAOBB_MEASURE_SECONDS ?? 45),child.pid)
  report.exitCode=await done;report.benchmark=stdout;report.stderr=stderr
  await writeFile(`${out}/${tag}.json`,JSON.stringify(report,null,2))
} finally { await browser.close() }
