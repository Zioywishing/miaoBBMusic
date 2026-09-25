// The built production Vue page, Electron main/preload and production Native Host.
import {_electron as electron} from 'playwright'
import {createServer} from 'node:http'
import {readFile,mkdir,copyFile,writeFile} from 'node:fs/promises'
import {join,resolve,extname} from 'node:path'
import {fileURLToPath} from 'node:url'
import {spawn,spawnSync} from 'node:child_process'
import assert from 'node:assert/strict'
const root=fileURLToPath(new URL('../../../',import.meta.url))
const output=resolve(process.env.MIAOBB_FORMAL_OUTPUT ?? join(root,'artifacts/playback-v1/formal-desktop'))
await mkdir(join(output,'native/models'),{recursive:true})
for(const file of ['UVR_MDXNET_KARA.onnx','UVR_MDXNET_KARA.LICENSE']) await copyFile(join(process.env.HOME,'.config/miaobbmusic-desktop/models',file),join(output,'native/models',file))
const web=join(root,'apps/web/dist')
const server=createServer(async(req,res)=>{try{const path=resolve(web,'.'+new URL(req.url,'http://localhost').pathname);if(!path.startsWith(web+'/')&&path!==web)throw Error('invalid path');const file=path===web?join(web,'index.html'):path;res.setHeader('Content-Type',({'.html':'text/html','.js':'text/javascript','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'})[extname(file)]??'application/octet-stream');res.end(await readFile(file))}catch{res.writeHead(404).end()}})
await new Promise(done=>server.listen(0,'127.0.0.1',done));const url='http://127.0.0.1:'+server.address().port
const sink='miaobb_formal_'+Date.now();assert.equal(spawnSync('pw-cli',['create-node','adapter',`{ factory.name=support.null-audio-sink node.name=${sink} media.class=Audio/Sink object.linger=true node.virtual=true priority.session=0 audio.position=[ FL FR ] }`]).status,0)
const sinkId=JSON.parse(spawnSync('pw-dump').stdout).find(n=>n.info?.props?.['node.name']===sink)?.id
const recorder=spawn('ffmpeg',['-v','error','-f','pulse','-i',sink+'.monitor','-ac','1','-ar','48000','-f','s16le','pipe:1']);const pcm=[];let pcmBytes=0;recorder.stdout.on('data',b=>{pcm.push(b);pcmBytes+=b.length})
const records=[],errors=[],progress=[];let app,page
const videoId=process.env.MIAOBB_FORMAL_VIDEO??'BV1dB4y1H7Y8'
let observeTimer,observing=false
try{
 app=await electron.launch({...(process.env.MIAOBB_FORMAL_EXECUTABLE?{executablePath:resolve(process.env.MIAOBB_FORMAL_EXECUTABLE),args:[]}:{args:[join(root,'apps/desktop')]}),env:{...process.env,PULSE_SINK:sink,MIAOBB_WEB_URL:url+'/?host=desktop#/video/'+videoId,MIAOBB_NATIVE_SIDECAR:join(root,'target/release/miaobb-native-host'),MIAOBB_DATA_DIR:join(output,'native'),MIAOBB_SOURCE_MODE:'bilibili'}})
 page=await app.firstWindow();page.on('pageerror',e=>errors.push(String(e)))
 if(process.env.MIAOBB_FORMAL_EXECUTABLE){await page.waitForFunction(()=>window.miaoNative);await page.evaluate(id=>{location.hash='#/video/'+id},videoId)}
 await page.getByRole('button',{name:'立即播放',exact:true}).waitFor({timeout:60000})
 await page.getByRole('button',{name:'立即播放',exact:true}).click()
 await page.locator('[data-player-media]').waitFor()
 await page.waitForFunction(()=>{const m=document.querySelector('video');return m?.videoWidth>0&&m.currentTime>1},{},{timeout:60000})
 assert.equal(await page.locator('video').count(),1);assert.equal(await page.locator('audio').count(),0)
 assert.ok((await page.locator('video').getAttribute('src')).startsWith('blob:'))
 const first=await page.evaluate(()=>{const m=document.querySelector('video');return {time:m.currentTime,width:m.videoWidth,frames:m.getVideoPlaybackQuality().totalVideoFrames}})
 await page.waitForTimeout(1200)
 const last=await page.evaluate(()=>{const m=document.querySelector('video');return {time:m.currentTime,width:m.videoWidth,frames:m.getVideoPlaybackQuality().totalVideoFrames}})
 assert.ok(last.time>first.time+.8&&last.frames>first.frames)
 records.push({id:'FORMAL-ORIGINAL-FRAMES',status:'PASS',first,last})
 await page.getByRole('button',{name:'暂停',exact:true}).click();const paused=await page.locator('video').evaluate(m=>m.currentTime);await page.waitForTimeout(500);assert.ok(Math.abs(await page.locator('video').evaluate(m=>m.currentTime)-paused)<.05)
 const seek=page.getByRole('slider',{name:'播放进度'});await seek.fill('0')
 await page.waitForFunction(()=>Math.abs(document.querySelector('video').currentTime-0)<.1,{},{timeout:15000})
 records.push({id:'FORMAL-PAUSE-SEEK',status:'PASS'})
 await page.getByRole('button',{name:'伴奏',exact:true}).click()
 await page.waitForFunction(()=>document.querySelector('.mode button.active')?.textContent==='伴奏'||document.querySelector('[role="alert"]'),{},{timeout:120000})
 assert.equal(await page.locator('[role="alert"]').count(),0,await page.locator('[role="alert"]').allTextContents())
 assert.equal(await page.locator('.mode button.active').textContent(),'伴奏')
 assert.ok(Math.abs(await page.locator('video').evaluate(m=>m.currentTime))<.1)
 const stateAtSwitch=await page.evaluate(async()=>{
   const tasks=await window.miaoNative.requestPlayback('separation.list',{afterId:'',limit:100});
   const task=tasks.tasks[0];const artifact=await window.miaoNative.requestPlayback('artifact.acquire',{artifactKey:task.artifactKey});
   window.proofLease=artifact.leaseId;return {task,artifact};
 })
 assert.equal(stateAtSwitch.task.state,'running');assert.equal(stateAtSwitch.artifact.finalized,false)
 await writeFile(join(output,'at-switch.json'),JSON.stringify(stateAtSwitch,null,2))
 // Known vocal windows are selected from source-content inspection, before this run.
 const proofPosition=({'BV1dB4y1H7Y8':18.5,'BV194EMzrELX':3,'BV1cQtvePE9D':1})[videoId]??1
 await seek.fill(String(proofPosition*1000))
 await page.waitForFunction(p=>Math.abs(document.querySelector('video').currentTime-p)<.1,proofPosition,{timeout:120000})
 await page.locator('.controls button').first().click()
 await page.waitForFunction(p=>document.querySelector('video').currentTime>p+.25,proofPosition,{timeout:10000})
 const capturePosition=await page.locator('video').evaluate(m=>m.currentTime),audioStart=pcmBytes
 await page.waitForTimeout(1500);const audioEnd=pcmBytes
 const afterCapture=await page.evaluate(async id=>({task:await window.miaoNative.requestPlayback('separation.get',{taskId:id}),artifact:await window.miaoNative.requestPlayback('artifact.get',{leaseId:window.proofLease})}),stateAtSwitch.task.taskId)
 assert.equal(afterCapture.task.state,'running');assert.equal(afterCapture.artifact.finalized,false)
 records.push({id:'FORMAL-KTV-SWITCH',status:'PASS',audioStart,audioEnd,capturePosition,position:await page.locator('video').evaluate(m=>m.currentTime),producer:afterCapture.task,finalized:afterCapture.artifact.finalized})
 // The voiced output proof precedes a complete accompaniment play-through from zero.
 await page.getByRole('button',{name:'暂停',exact:true}).click()
 await seek.fill('0');await page.waitForFunction(()=>document.querySelector('video').currentTime<.1,{},{timeout:15000})
 await page.locator('.controls button').first().click()
 observeTimer=setInterval(async()=>{if(observing)return;observing=true;try{
   const state=await page.evaluate(()=>{const m=document.querySelector('video');return {at:Date.now(),position:m.currentTime,duration:m.duration,paused:m.paused,ended:m.ended,frames:m.getVideoPlaybackQuality().totalVideoFrames,width:m.videoWidth,buffered:Array.from({length:m.buffered.length},(_,i)=>[m.buffered.start(i),m.buffered.end(i)])}})
   progress.push(state);await writeFile(join(output,'full-progress.json'),JSON.stringify(progress,null,2))
 }catch(e){errors.push(String(e))}finally{observing=false}},1000)
 const duration=await page.locator('video').evaluate(m=>m.duration)
 await page.waitForFunction(()=>document.querySelector('video').ended||document.querySelector('[role="alert"]'),{},{timeout:duration*2000+120000})
 clearInterval(observeTimer);observeTimer=undefined
 assert.equal(await page.locator('[role="alert"]').count(),0,await page.locator('[role="alert"]').allTextContents())
 assert.equal(await page.locator('video').evaluate(m=>m.ended),true)
 assert.ok(progress.length>duration*.8)
 assert.ok(progress.at(-1).position>duration-2)
 records.push({id:'FORMAL-FULL-SONG-PROGRESSIVE',status:'PASS',videoId,duration,samples:progress.length})
 await page.evaluate(()=>window.miaoNative.requestPlayback('artifact.release',{leaseId:window.proofLease}))
 await page.screenshot({path:join(output,'player.png')})
 await seek.fill('0');await page.waitForFunction(()=>document.querySelector('video').currentTime<.1,{},{timeout:15000})
 await page.getByRole('button',{name:'原声',exact:true}).click();await page.waitForFunction(()=>document.querySelector('.mode button.active')?.textContent==='原声')
 records.push({id:'FORMAL-RETURN-ORIGINAL',status:'PASS'})
 assert.deepEqual(errors,[])
}catch(error){records.push({id:'runner',status:'FAIL',error:String(error)});process.exitCode=1;if(page)await page.screenshot({path:join(output,'failure.png')}).catch(()=>{})}
finally{clearInterval(observeTimer);if(page)await writeFile(join(output,'page.txt'),await page.locator('body').innerText().catch(()=>''));await app?.close();recorder.kill('SIGINT');await new Promise(done=>{recorder.once('exit',done);setTimeout(done,3000).unref()});await writeFile(join(output,'output.s16'),Buffer.concat(pcm));await writeFile(join(output,'results.json'),JSON.stringify({scope:process.env.MIAOBB_FORMAL_EXECUTABLE?'Packaged production Vue/Electron/Native with public complete-song video; actual capture and task truth; package hashes recorded separately':'Development launch of production code with live source; not packaged release',videoId,records,errors},null,2));if(sinkId)spawnSync('pw-cli',['destroy',String(sinkId)]);await new Promise(done=>server.close(done))}
console.log(JSON.stringify(records))
