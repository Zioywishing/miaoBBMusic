// Audible real-device regression: original, quality changes, mix ratios and return navigation.
import { connectPage } from '#cdp-client'
import { writeFile, mkdir } from 'node:fs/promises'
import { resolve } from 'node:path'
import assert from 'node:assert/strict'
const out = resolve(process.env.MIAOBB_QUALITY_OUTPUT ?? resolve(import.meta.dirname, '../../../artifacts/playback-quality-performance'))
await mkdir(out, { recursive: true })
const page = await connectPage('http://127.0.0.1:9225', 90000)
const report = { cases: [], errors: [], status: 'RUNNING' }
const save = () => writeFile(`${out}/android-quality-audio.json`, JSON.stringify(report, null, 2))
const sleep = ms => new Promise(r => setTimeout(r, ms))
try {
  await page.evaluate(`(() => {
    window.__sound = {contexts:[], gains:[], sources:[]};
    const Base = AudioContext;
    window.AudioContext = class extends Base {
      constructor(...args) { super(...args); __sound.contexts.push(this) }
      createGain() { const gain=super.createGain(), analyser=this.createAnalyser();gain.connect(analyser);__sound.gains.push({gain,analyser});return gain }
      createMediaElementSource(media) { const source=super.createMediaElementSource(media);__sound.sources.push({media,source});return source }
    };
    window.__sampleSound = () => {const v=document.querySelector('video');return {time:v?.currentTime,muted:v?.muted,volume:v?.volume,paused:v?.paused,state:v?.readyState,contexts:__sound.contexts.map(c=>c.state),gains:__sound.gains.slice(-3).map(({gain,analyser})=>{const data=new Float32Array(analyser.fftSize);analyser.getFloatTimeDomainData(data);return {gain:gain.gain.value,rms:Math.sqrt(data.reduce((s,x)=>s+x*x,0)/data.length)}})}};
  })()`)
  for (const id of ['BV1Ph41147d7', 'BV1aF41177Zk']) {
    const entry = { id, samples: [], selections: [], toggles: 0 }
    report.cases.push(entry); await save()
    await page.nativeRequest('video.getDetail', { videoId: id }); await page.navigateHash(`/video/${id}`)
    await page.waitFor("document.querySelector('[aria-label=立即播放]')", 'detail', {forceRender:false}); await page.clickByAria('立即播放')
    await page.waitFor("document.querySelector('video')?.currentTime>3 && document.querySelector('[aria-label=音轨质量]')", 'original playback', {forceRender:false})
    entry.original = await page.evaluate('__sampleSound()')
    assert.equal(entry.original.muted,false); assert.equal(entry.original.volume,1)
    entry.options = await page.evaluate(`Object.fromEntries(['分辨率','音轨质量'].map(name=>[name,[...document.querySelector('[aria-label="'+name+'"]').options].map(o=>({value:o.value,label:o.textContent}))]))`)
    for (const label of ['音轨质量', '分辨率']) {
      const options=entry.options[label]
      for (const option of options.length > 1 ? [options.at(-1), options[0]] : [options[0]]) {
        await page.evaluate(`(()=>{const s=document.querySelector('[aria-label="${label}"]');s.value='${option.value}';s.dispatchEvent(new Event('change',{bubbles:true}))})()`)
        await page.waitFor(`!document.querySelector('.quality-pending') && document.querySelector('[aria-label="${label}"]').value === '${option.value}' && !document.querySelector('video').paused && document.querySelector('video').readyState===4`, 'selected track playing', {forceRender:false})
        entry.selections.push({label,...option,sample:await page.evaluate('__sampleSound()')}); await save()
      }
    }
    await page.clickByAria('音频增强'); await page.clickByAria('启用人声分离')
    await page.waitFor("__sampleSound().gains[1]?.gain>.9 && __sampleSound().gains[2]?.rms>0.001", 'audible accompaniment', {forceRender:false})
    for(const ratio of [0,.25,.5,.75,1]) {
      await page.fillByAria('人声消除比例',String(ratio)); await sleep(600)
      const samples=[];for(let i=0;i<5;i++){samples.push(await page.evaluate('__sampleSound()'));await sleep(100)}
      assert.ok(samples.some(s=>s.gains[2].rms>.001),`silent mix at ${ratio}`)
      entry.samples.push({ratio,samples});await save()
    }
    for(let i=0;i<10;i++) {
      await page.clickByAria('启用人声分离');await sleep(120); await page.clickByAria('启用人声分离');entry.toggles++
    }
    await page.waitFor('__sampleSound().gains[2]?.rms>.001','audible after toggles',{forceRender:false})
    await page.clickByAria('启用人声分离')
    await page.waitFor('__sampleSound().gains[0]?.rms>.001 && __sampleSound().gains[2]?.rms>.001','audible original after disabling',{forceRender:false})
    entry.originalAfter=await page.evaluate('__sampleSound()')
    // Reproduce the reported lifecycle: leave this video, reenter it, enable again.
    await page.clickByAria('关闭音频增强设置');await page.clickByAria('返回')
    await page.waitFor("document.querySelector('[aria-label=立即播放]')",'return to detail',{forceRender:false})
    await page.clickByAria('立即播放')
    await page.waitFor("document.querySelector('video')?.currentTime>2 && !document.querySelector('video').paused",'same video reentry',{forceRender:false})
    await page.clickByAria('音频增强')
    await page.waitFor("document.querySelector('[aria-label=启用人声分离]:not(:disabled)')",'hardware remains available',{forceRender:false})
    entry.reentryRuntime=(await page.nativeRequest('plugin.getSnapshot')).inferenceRuntime
    assert.equal(entry.reentryRuntime.accelerated,true)
    assert.equal(entry.reentryRuntime.deviceKind,'gpu')
    await page.clickByAria('启用人声分离')
    await page.waitFor('__sampleSound().gains[1]?.gain>.9 && __sampleSound().gains[2]?.rms>.001','audible after same video reentry',{forceRender:false})
    entry.reentry=await page.evaluate('__sampleSound()');assert.equal(entry.reentry.paused,false);assert.equal(entry.reentry.muted,false)
    await page.clickByAria('启用人声分离')
    entry.status='PASS';await save()
    console.log(JSON.stringify({id,status:entry.status,options:entry.options,toggles:entry.toggles,originalRms:entry.originalAfter.gains[2].rms}))
    await page.navigateHash('/search')
  }
  report.errors=page.errors;assert.equal(page.errors.length,0);report.status='PASS'
} catch(error) { report.status='FAIL';report.error=String(error);console.error(error);process.exitCode=1 }
finally {await save();await page.close();process.exit(process.exitCode??0)}
