// Concentrated verification only: real application playback, never an inference cache benchmark.
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {createHash} from 'node:crypto'
import {mkdir,writeFile} from 'node:fs/promises'
import {resolve,join} from 'node:path'
import {execFileSync} from 'node:child_process'
const root=resolve(new URL('../../',import.meta.url).pathname),{chromium}=createRequire(join(root,'apps/desktop/package.json'))('playwright')
const options=Object.fromEntries(process.argv.slice(2).map(s=>{const at=s.indexOf('=');return[s.slice(2,at),s.slice(at+1)]})),android=options.platform==='android',serial=options.serial
if(android&&!serial)throw Error('Exact Android serial required')
const positionMs=Number(options.position??121380)
const output=resolve(options.output??`artifacts/plugin-pipeline/live-final/${options.platform??'linux'}`);await mkdir(output,{recursive:true})
const adb=(...args)=>execFileSync('adb',['-s',serial,...args],{encoding:'utf8'}),sleep=ms=>new Promise(r=>setTimeout(r,ms));let awake,browser,cleanup
const report={platform:options.platform??'linux',status:'RUNNING',positionMs,startedAt:new Date().toISOString()}
try{
 if(android){awake=adb('shell','settings','get','global','stay_on_while_plugged_in').trim();adb('shell','settings','put','global','stay_on_while_plugged_in','7');adb('shell','input','keyevent','KEYCODE_WAKEUP');adb('shell','wm','dismiss-keyguard');adb('shell','am','start','-W','-n','com.miaobb.music.miaobbmusic_mobile/.MainActivity')}
 browser=await chromium.connectOverCDP(`http://127.0.0.1:${android?9225:9222}`);const page=browser.contexts()[0].pages()[0],request=(method,payload={})=>page.evaluate(({method,payload})=>window.miaoWeb.request(method,payload),{method,payload}),call=(method,payload={})=>request('plugins.call',{id:'org.miaobb.separation',method,payload})
 cleanup=async()=>{await request('player.pause').catch(()=>{});await request('player.setNodes',{nodes:[]}).catch(()=>{});await request('player.diagnostics',{enabled:false}).catch(()=>{})}
 report.build=await page.evaluate(()=>fetch('./build-provenance.json',{cache:'no-store'}).then(r=>r.json()));report.plugin=await request('plugins.assets',{id:'org.miaobb.separation'}).then(r=>({id:r.manifest.id,version:r.manifest.version,files:r.manifest.files}));
 const sample=()=>page.evaluate(async()=>{const snapshot=await window.miaoWeb.request('player.snapshot');return{snapshot,time:performance.now()}})
 let current=await request('player.getGraph')
 if(!current.source){await page.evaluate(()=>location.hash='/search');await page.getByRole('searchbox',{name:'搜索关键词'}).fill('BV1MRo5BwEru');await page.getByRole('button',{name:'搜索',exact:true}).click();await page.getByTestId('video-card').first().click();await page.getByRole('button',{name:'立即播放'}).click();await page.locator('[data-player-media] canvas').waitFor();for(let i=0;i<300;i++){current=await request('player.getGraph');if(current.source)break;await sleep(100)}}
 await request('player.pause');await request('player.setNodes',{nodes:[]});await call('plugin.cache.clear');await request('player.seek',{positionMs})
 const selection={pluginId:'org.miaobb.separation',nodeId:'mix',instanceId:'live-performance',parameters:{0:1,1:0,2:1},configuration:{model:'UVR_MDXNET_KARA.onnx'}}
 await request('player.setNodes',{nodes:[selection]});await request('player.diagnostics',{enabled:true});report.modelsBeforePlay=await call('separation.status');const start=await sample();report.mediaIdentitySha256=createHash('sha256').update(JSON.stringify(start.snapshot.contentIdentity)).digest('hex');await request('player.play');let first
 for(let i=0;i<300;i++){const value=await sample();if(value.snapshot.state==='error')throw Error(value.snapshot.error);if(value.snapshot.state==='playing'&&value.snapshot.positionMs>positionMs){first=value;break}await sleep(100)}
 assert(first,'No first output');report.firstOutputMs=first.time-start.time;const before=await sample(),statsBefore=await call('separation.status');report.observed=[]
 for(let i=0;i<Number(options.seconds??45)*2;i++){await sleep(500);const value=await sample();assert.notEqual(value.snapshot.state,'error',value.snapshot.error);report.observed.push({time:value.time,positionMs:value.snapshot.positionMs,state:value.snapshot.state,bufferingCount:value.snapshot.bufferingCount})}
 const after=await sample();report.playback={wallMs:after.time-before.time,advancedMs:after.snapshot.positionMs-before.snapshot.positionMs,renderedFrames:after.snapshot.renderedFrames-before.snapshot.renderedFrames,droppedFrames:after.snapshot.droppedFrames-before.snapshot.droppedFrames,bufferingEpisodes:after.snapshot.bufferingCount-before.snapshot.bufferingCount};const statsAfter=await call('separation.status');report.processing={before:statsBefore,after:statsAfter}
 assert(report.playback.advancedMs>=report.playback.wallMs*.98,'Cold playback did not sustain real time');assert.equal(report.playback.bufferingEpisodes,0,'Cold playback rebuffered');assert(report.playback.renderedFrames>=report.playback.wallMs/1000*27,'Video drawing fell below 27fps')
 const anchor=await sample();selection.parameters={0:0,1:0,2:1};const controlStart=await page.evaluate(()=>performance.now());await request('player.setNodes',{nodes:[selection]});let muted
 for(let i=0;i<30;i++){const value=await page.evaluate(async()=>{const metrics=await window.miaoWeb.request('player.metrics');return{rms:metrics.audioRms,time:performance.now(),epoch:metrics.snapshot.epoch,positionMs:metrics.snapshot.positionMs}});if(value.rms<1e-7){muted=value;break}await sleep(50)}
 assert(muted,'Live gains did not reach output');assert.equal(muted.epoch,anchor.snapshot.epoch);report.controlLatencyMs=muted.time-controlStart;assert(report.controlLatencyMs<600,'Live gain update exceeded 600ms');assert(muted.positionMs>=anchor.snapshot.positionMs,'Control update reset time')
 selection.parameters={0:1,1:0,2:1};await request('player.setNodes',{nodes:[selection]});await request('player.pause');await request('player.setNodes',{nodes:[]});await request('player.diagnostics',{enabled:false})
 report.build=await page.evaluate(()=>fetch('./build-provenance.json',{cache:'no-store'}).then(r=>r.json()));report.plugin=await request('plugins.assets',{id:'org.miaobb.separation'}).then(r=>({id:r.manifest.id,version:r.manifest.version,files:r.manifest.files}));report.status='PASS'
}catch(error){report.status='FAIL';report.failure=error.stack;throw error}
finally{await cleanup?.();report.finishedAt=new Date().toISOString();await writeFile(join(output,'report.json'),JSON.stringify(report,null,2)+'\n');await browser?.close();if(android&&awake!==undefined)adb('shell','settings','put','global','stay_on_while_plugged_in',awake)}
console.log(JSON.stringify({status:report.status,playback:report.playback,firstOutputMs:report.firstOutputMs,controlLatencyMs:report.controlLatencyMs}))
