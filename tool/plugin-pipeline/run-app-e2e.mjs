// App/UI driver for the native pipeline. Run only after the complete code build.
import assert from 'node:assert/strict'
import { createRequire } from 'node:module'
import { mkdir, writeFile } from 'node:fs/promises'
import { createReadStream } from 'node:fs'
import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { resolve, join } from 'node:path'
import { fileURLToPath } from 'node:url'
const root = fileURLToPath(new URL('../../', import.meta.url))
const require = createRequire(join(root, 'apps/desktop/package.json'))
const { chromium } = require('playwright')
const options = Object.fromEntries(process.argv.slice(2).map(value => { const index=value.indexOf('='); if (!value.startsWith('--') || index<0) throw Error('Use --name=value arguments'); return [value.slice(2,index),value.slice(index+1)] }))
const platform = options.platform ?? 'desktop'
const application = options.package ?? 'com.miaobb.music.miaobbmusic_mobile'
const full = options.scope !== 'core'
if (full) for (const item of ['gain','clip','video','delay','separation']) if (!options[item]) throw Error(`Full acceptance requires --${item}=package.mbplugin; use --scope=core for an explicitly partial run`)
if (!['desktop','android'].includes(platform)) throw Error('INVALID_PLATFORM')
if (platform === 'android' && !options.serial) throw Error('An exact --serial is required; never select the first ADB device')
const output = resolve(options.output ?? join(root,'artifacts/plugin-pipeline/app-e2e',platform))
await mkdir(output,{recursive:true})
const browser = await chromium.connectOverCDP(options.cdp ?? `http://127.0.0.1:${platform==='android'?9225:9222}`)
const pages = browser.contexts().flatMap(context=>context.pages())
const page = pages.find(page=>/index\.html|127\.0\.0\.1:4173/.test(page.url()))
if (!page) throw Error('APP_PAGE_NOT_FOUND')
const errors=[];page.on('pageerror',error=>errors.push(error.message))
await page.evaluate(() => {
  const pending=new Map();let sequence=0;const previous=window.__miaoNativeResolve
  window.__miaoNativeResolve=(id,response)=>{previous?.(id,response);const request=pending.get(id);if(!request)return;pending.delete(id);clearTimeout(request.timer);if(response.error)request.reject(Error(response.error.message??response.error.code));else {try{request.resolve(JSON.parse(response.resultJson??'null'))}catch(error){request.reject(error)}}}
  window.__pipelineRequest=(method,payload={})=>window.miaoNative ? window.miaoNative.request(method,payload) : new Promise((resolve,reject)=>{const id=`pipeline-e2e-${++sequence}`;const timer=setTimeout(()=>{pending.delete(id);reject(Error(`RPC_TIMEOUT:${method}`))},65000);pending.set(id,{resolve,reject,timer});window.MiaoNative.postMessage(JSON.stringify({requestId:id,protocolVersion:1,method,payloadJson:JSON.stringify(payload)}))})
})
const request=(method,payload={})=>page.evaluate(({method,payload})=>window.__pipelineRequest(method,payload),{method,payload})
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms))
const report={buildId:options['build-id']??null,application,plugins:[],platform,serial:options.serial??null,startedAt:new Date().toISOString(),scope:full?'application UID, native output/UI and plugin matrix; counters are not acoustic loopback proof':'PARTIAL core-only run; not full acceptance',cases:[],samples:[],errors,status:'RUNNING'}
async function capture(filename) {
  if(platform==='android')await writeFile(join(output,filename),execFileSync('adb',['-s',options.serial,'exec-out','screencap','-p'],{maxBuffer:32*1024*1024}))
  else await page.screenshot({path:join(output,filename)})
}
async function snapshot(){const value=await request('nativePlayer.snapshot');report.samples.push({...value,sampledAt:Date.now()});return value}
async function until(predicate,timeout=30000){const end=Date.now()+timeout;let value;do{value=await snapshot();if(value.state==='error')throw Error(value.error??'PLAYER_ERROR');if(predicate(value))return value;await sleep(100)}while(Date.now()<end);throw Error(`STATE_TIMEOUT:${JSON.stringify(value)}`)}
async function phase(name,operation){const at=Date.now();await operation();report.cases.push({name,durationMs:Date.now()-at,status:'PASS'});await writeFile(join(output,'report.json'),JSON.stringify(report,null,2)+'\n')}
const originalGraph=await request('nativePlayer.getGraph'), original=await snapshot()
const node=(pluginId,nodeId,parameters={},instanceId=crypto.randomUUID())=>({pluginId,nodeId,parameters,instanceId})
async function graph(nodes,edges){const current=await request('nativePlayer.getGraph');return request(edges?'nativePlayer.setGraph':'nativePlayer.setNodes',{nodes,...(edges?{edges}:{}),expectedRevision:current.graphRevision})}
async function progress(){const before=await snapshot();await request('nativePlayer.play');const after=await until(value=>value.state==='playing'&&value.positionMs>=before.positionMs+500,120000);assert(after.audioFramesSubmitted>0);assert(after.renderedFrames>0)}
async function pauseFreeze(){await request('nativePlayer.pause');const before=await snapshot();await sleep(400);const after=await snapshot();assert.equal(after.desired,'paused');assert.equal(after.state,'paused');assert(Math.abs(after.positionMs-before.positionMs)<40,'Paused content clock advanced')}
function adb(...args){return execFileSync('adb',['-s',options.serial,...args],{encoding:'utf8',stdio:['ignore','pipe','pipe']})}
async function pickAndroid(name,path) {
  const filename=`pipeline-${name}.mbplugin`;execFileSync('adb',['-s',options.serial,'push',path,`/sdcard/Download/${filename}`],{stdio:'pipe'})
  const selected=request('plugins.pickImport');selected.catch(()=>{});let clicked=false
  function tap(labels) {
    try{adb('shell','uiautomator','dump','/sdcard/pipeline-window.xml')}catch(error){if(error.status===137)return false;throw error}const xml=adb('shell','cat','/sdcard/pipeline-window.xml')
    for(const node of xml.match(/<node\s[^>]+>/g)??[]) {
      const text=node.match(/text="([^"]*)"/)?.[1]??'',description=node.match(/content-desc="([^"]*)"/)?.[1]??''
      if(!labels.some(label=>text===label||description===label||description.startsWith(label+',')))continue
      const box=node.match(/bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/);if(!box)continue
      adb('shell','input','tap',String((Number(box[1])+Number(box[3]))>>1),String((Number(box[2])+Number(box[4]))>>1));return true
    }return false
  }
  for(let attempt=0;attempt<12;++attempt) {
    await sleep(500)
    if(tap([filename])){clicked=true;break}
    if(attempt===1)tap(['显示根目录','Show roots','显示位置','Show locations'])
    if(attempt===2||attempt===5)tap(['下载','下载内容','Downloads'])
  }
  if(!clicked)throw Error(`SAF_PICKER_FILE_NOT_FOUND:${filename}`)
  const result=await selected;if(!result.path)throw Error('PLUGIN_IMPORT_CANCELLED');return result.path
}
async function install(name){
  const path=options[name];if(!path)return false;const local=resolve(path)
  const manifest=JSON.parse(execFileSync('python3',['-c','import json,sys,zipfile;print(zipfile.ZipFile(sys.argv[1]).read("manifest.json").decode())',local],{encoding:'utf8'}));const hash=createHash('sha256');for await(const chunk of createReadStream(local))hash.update(chunk)
  report.plugins.push({name,id:manifest.id,version:manifest.version,sha256:hash.digest('hex')})
  const existing=(await request('plugins.list')).items.find(plugin=>plugin.manifest.id===manifest.id)
  if(existing&&existing.manifest.version!==manifest.version)throw Error(`PLUGIN_VERSION_CONFLICT:${manifest.id}`)
  if(!existing){const nativePath=platform==='android'?await pickAndroid(name,local):local;await request('plugins.import',{path:nativePath})}
  await request('plugins.setEnabled',{id:manifest.id,enabled:true});if(name==='separation'&&options.model)await request('plugins.call',{id:manifest.id,method:'plugin.storage.write',payload:{path:'config.json',text:JSON.stringify({model:options.model})}});return true
}
try {
  if (!await page.locator('[data-player-media]').count() || !originalGraph.source || original.state==='idle') {
    await page.evaluate(()=>{location.hash='/search'})
    await page.getByRole('searchbox',{name:'搜索关键词'}).fill(options.query??'音乐现场')
    await page.getByRole('button',{name:'搜索',exact:true}).click()
    await page.getByTestId('video-card').first().click()
    await page.getByRole('button',{name:'立即播放'}).click()
    await page.locator('[data-player-media]').waitFor()
  }
  await until(value=>value.durationMs>0&&!!value.contentIdentity?.videoId&&!['idle','ended'].includes(value.state),120000)
  await phase('without plugins: native output, pause, seek, volume, rate',async()=>{
    await graph([]);await progress();await pauseFreeze();await request('nativePlayer.seek',{positionMs:3000});await until(value=>value.desired==='paused'&&value.positionMs>=2990);await request('nativePlayer.volume',{volume:.6});await request('nativePlayer.rate',{rate:1.25});await progress();await request('nativePlayer.rate',{rate:1});await request('nativePlayer.volume',{volume:1})
  })
  const gain=await install('gain'),clip=await install('clip'),video=await install('video'),delay=await install('delay'),separation=await install('separation')
  if(gain&&clip) await phase('multiple audio plugins, duplicate instance and branch/join',async()=>{
    const a=node('org.miaobb.examples.gain','gain',{0:.8},'gain-a'),b=node('org.miaobb.examples.clip','clip',{0:.9},'clip-b'),c=node('org.miaobb.examples.gain','gain',{0:.6},'gain-c')
    await graph([a,b,c]);await progress();await graph([c,b,a]);await progress();const prior=await snapshot();a.parameters[0]=.7;await graph([c,b,a]);const updated=await until(value=>value.graphState==='ready');assert.equal(updated.epoch,prior.epoch,'Parameter-only transaction restarted the epoch')
    const mix=node('$host','mix',{0:.5,1:.5},'mix');const edges=[{from:{node:'$source',port:0},to:{node:a.instanceId,port:0}},{from:{node:'$source',port:0},to:{node:b.instanceId,port:0}},{from:{node:a.instanceId,port:0},to:{node:'mix',port:0}},{from:{node:b.instanceId,port:0},to:{node:'mix',port:1}},{from:{node:'mix',port:0},to:{node:'$output',port:0}}]
    await graph([a,b,mix],edges);await progress();await pauseFreeze();await graph([])
  })
  if(gain) await phase('invalid graph rejected before interrupting the current graph',async()=>{
    await graph([node('org.miaobb.examples.gain','gain',{0:.8},'valid')]);await progress();const before=await request('nativePlayer.getGraph'),state=await snapshot()
    await assert.rejects(()=>graph([node('org.miaobb.examples.gain','gain',{},'same'),node('org.miaobb.examples.gain','gain',{},'same')]))
    const after=await request('nativePlayer.getGraph');assert.equal(after.graphRevision,before.graphRevision);assert.equal((await snapshot()).epoch,state.epoch);await progress();await graph([])
  })
  if(video) await phase('raw audio/video plugin and GPU output',async()=>{await graph([node('org.miaobb.examples.media-gain','gain',{0:.8})]);await progress();await pauseFreeze();await graph([])})
  if(delay) await phase('slow processing uses unified buffering and preserves pause/seek',async()=>{
    await graph([node('org.miaobb.examples.delay','delay',{0:1500,1:0})]);await request('nativePlayer.play');await until(value=>['buffering','seeking','preparing'].includes(value.state),30000);await pauseFreeze();await sleep(1800);assert.equal((await snapshot()).desired,'paused');await request('nativePlayer.seek',{positionMs:8000});await graph([]);await until(value=>value.desired==='paused');await progress()
  })
  if(delay) await phase('plugin failure is explicit and does not bypass processing',async()=>{
    await graph([node('org.miaobb.examples.delay','delay',{0:0,1:1})]);await request('nativePlayer.play')
    const end=Date.now()+30000;let failed;while(Date.now()<end){failed=await snapshot();if(failed.state==='error')break;await sleep(100)}
    assert.equal(failed.state,'error');assert(failed.error);const position=failed.positionMs;await sleep(400);assert(Math.abs((await snapshot()).positionMs-position)<40);report.pluginFailure=failed;await graph([]);await request('nativePlayer.seek',{positionMs:3000});await progress()
  })
  if(separation) await phase('separation live controls and independent checkpointed task',async()=>{
    const selected=node('org.miaobb.separation','mix',{0:1,1:0,2:1});await graph([selected]);await progress();await pauseFreeze();selected.parameters[0]=.2;selected.parameters[1]=.8;const before=await snapshot();await graph([selected]);assert.equal((await until(value=>value.graphState==='ready',120000)).epoch,before.epoch);await progress()
    const source=(await request('nativePlayer.getGraph')).source;const jobId=`e2e-${Date.now()}`;await request('plugins.call',{id:'org.miaobb.separation',method:'plugin.tasks.start',payload:{kind:'batch',jobId,parameters:source}});await request('nativePlayer.seek',{positionMs:12000});await pauseFreeze();await request('plugins.call',{id:'org.miaobb.separation',method:'plugin.tasks.cancel',payload:{jobId}})
    let terminal;const end=Date.now()+120000;do {terminal=(await request('plugins.call',{id:'org.miaobb.separation',method:'plugin.tasks.list',payload:{}})).items.find(job=>job.jobId===jobId);if(terminal&&!['running','queued','cancelling'].includes(terminal.state))break;await sleep(200)}while(Date.now()<end)
    assert(terminal&&!['running','queued','cancelling'].includes(terminal.state),'Batch task failed to reach its checkpoint/cancel boundary');report.separationTask=terminal
    const record=await request('plugins.call',{id:'org.miaobb.separation',method:'plugin.storage.read',payload:{path:`jobs/${jobId}/request.json`}});assert(JSON.parse(record.text).videoId);await graph([])
  })
  await phase('UI plugin list and fullscreen',async()=>{await page.getByRole('button',{name:'插件列表',exact:true}).click();await capture('plugin-list.png');await page.keyboard.press('Escape');await request('nativePlayer.fullscreen',{fullscreen:true});await capture('fullscreen.png');await request('nativePlayer.fullscreen',{fullscreen:false})})
  if(platform==='android') await phase('Android Home, screen-off and system media controls',async()=>{
    await progress();adb('shell','input','keyevent','KEYCODE_HOME');await sleep(1200);const background=await snapshot();assert.equal(background.desired,'playing');adb('shell','input','keyevent','KEYCODE_MEDIA_PAUSE');await until(value=>value.desired==='paused');adb('shell','input','keyevent','KEYCODE_MEDIA_PLAY');await progress();const screen=await snapshot();adb('shell','input','keyevent','KEYCODE_SLEEP');await sleep(2500);adb('shell','input','keyevent','KEYCODE_WAKEUP');adb('shell','wm','dismiss-keyguard');adb('shell','am','start','-n',`${application}/com.miaobb.music.miaobbmusic_mobile.MainActivity`);await until(value=>value.positionMs>screen.positionMs+1000);await capture('android-resumed.png');report.androidMediaSession=adb('shell','dumpsys','media_session')
  })
  await phase('default and detailed diagnostic overhead',async()=>{
    report.performance=[]
    for(const scenario of [{name:'baseline',nodes:[]},{name:'baseline-diagnostics',nodes:[],diagnostics:true},...(gain?[{name:'audio-plugin',nodes:[node('org.miaobb.examples.gain','gain',{0:.8})]}]:[]),...(video?[{name:'video-plugin',nodes:[node('org.miaobb.examples.media-gain','gain',{0:.8})]}]:[]),...(separation?[{name:'separation-plugin',nodes:[node('org.miaobb.separation','mix',{0:1,1:0,2:1})]}]:[])]) {
      const enabled=scenario.diagnostics??false;await graph(scenario.nodes);await request('nativePlayer.seek',{positionMs:0});await request('nativePlayer.diagnostics',{enabled});await progress()
      const before=await request('nativePlayer.metrics'),started=Date.now();await sleep(10000);const after=await request('nativePlayer.metrics');const elapsed=Date.now()-started
      assert.notEqual(after.snapshot.state,'error');report.performance.push({scenario:scenario.name,diagnostics:enabled,wallMs:elapsed,cpuPercent:before.process.available&&after.process.available?(after.process.cpuTimeUs-before.process.cpuTimeUs)/(elapsed*10):null,maxRssKiB:after.process.maxRssKiB,renderedFrames:after.snapshot.renderedFrames-before.snapshot.renderedFrames,droppedFrames:after.snapshot.droppedFrames-before.snapshot.droppedFrames,bufferingEpisodes:(after.snapshot.bufferingCount??0)-(before.snapshot.bufferingCount??0),advancedMs:after.snapshot.positionMs-before.snapshot.positionMs,details:after.snapshot.diagnostics})
    }
    await request('nativePlayer.diagnostics',{enabled:false})
  })
  if(gain) await phase('controlled uninstall restarts the group and restores playback intent',async()=>{
    await graph([]);await pauseFreeze();const before=await snapshot();await request('plugins.uninstall',{id:'org.miaobb.examples.gain',deleteData:false});const after=await snapshot();assert.equal(after.desired,'paused');assert(Math.abs(after.positionMs-before.positionMs)<80);await install('gain');await progress()
  })
  if(options.upgrade) await phase('staged plugin update and controlled activation',async()=>{
    await graph([node('org.miaobb.examples.gain','gain',{0:.8})]);await pauseFreeze();const prior=await snapshot();const path=platform==='android'?await pickAndroid('upgrade',resolve(options.upgrade)):resolve(options.upgrade);const imported=await request('plugins.import',{path});report.upgradeImport=imported;await request('plugins.activatePending',{id:'org.miaobb.examples.gain'});assert.equal((await snapshot()).desired,'paused');assert(Math.abs((await snapshot()).positionMs-prior.positionMs)<80);await progress();await graph([])
  })
  if(platform==='android'){const identity=await request('nativePlayer.metrics');const info=adb('shell','dumpsys','package',application);const uid=Number(info.match(/userId=(\d+)/)?.[1]);assert.equal(identity.process.uid,uid,'Media pipeline did not run under the application UID');report.applicationUid=uid}
  assert.deepEqual(errors,[]);report.status='PASS'
} catch(error){report.status='FAIL';report.failure=error.stack;throw error}
finally{
  await request('nativePlayer.pause').catch(()=>{});await graph(originalGraph.nodes,originalGraph.edges??undefined).catch(()=>{});await request('nativePlayer.volume',{volume:original.volume}).catch(()=>{});await request('nativePlayer.rate',{rate:original.rate}).catch(()=>{});if(!originalGraph.source || original.state==='idle'){await request('nativePlayer.stop').catch(()=>{})}else{await request('nativePlayer.seek',{positionMs:original.positionMs}).catch(()=>{});if(original.desired==='playing')await request('nativePlayer.play').catch(()=>{})}report.finishedAt=new Date().toISOString();await writeFile(join(output,'report.json'),JSON.stringify(report,null,2)+'\n');await browser.close()
}
console.log(`${report.status}: ${join(output,'report.json')}`)
