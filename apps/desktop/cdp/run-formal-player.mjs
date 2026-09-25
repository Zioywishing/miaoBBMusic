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
const records=[],errors=[];let app,page
try{
 app=await electron.launch({args:[join(root,'apps/desktop')],env:{...process.env,PULSE_SINK:sink,MIAOBB_WEB_URL:url+'/?host=desktop#/video/BV1LeWwz3EZU',MIAOBB_NATIVE_SIDECAR:join(root,'target/release/miaobb-native-host'),MIAOBB_DATA_DIR:join(output,'native'),MIAOBB_SOURCE_MODE:'bilibili'}})
 page=await app.firstWindow();page.on('pageerror',e=>errors.push(String(e)))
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
 const seek=page.getByRole('slider',{name:'播放进度'});await seek.fill('10000')
 await page.waitForFunction(()=>Math.abs(document.querySelector('video').currentTime-10)<.1,{},{timeout:15000})
 records.push({id:'FORMAL-PAUSE-SEEK',status:'PASS'})
 await page.getByRole('button',{name:'伴奏',exact:true}).click()
 await page.waitForFunction(()=>document.querySelector('.mode button.active')?.textContent==='伴奏'||document.querySelector('[role="alert"]'),{},{timeout:120000})
 assert.equal(await page.locator('[role="alert"]').count(),0,await page.locator('[role="alert"]').allTextContents())
 assert.equal(await page.locator('.mode button.active').textContent(),'伴奏')
 assert.ok(Math.abs(await page.locator('video').evaluate(m=>m.currentTime)-10)<.1)
 await page.locator('.controls button').first().click()
 await page.waitForFunction(()=>document.querySelector('video').currentTime>10.5,{},{timeout:10000})
 await page.waitForTimeout(250);const audioStart=pcmBytes;await page.waitForTimeout(1500);const audioEnd=pcmBytes
 records.push({id:'FORMAL-KTV-SWITCH',status:'PASS',audioStart,audioEnd,position:await page.locator('video').evaluate(m=>m.currentTime)})
 await page.screenshot({path:join(output,'player.png')})
 await page.getByRole('button',{name:'原声',exact:true}).click();await page.waitForFunction(()=>document.querySelector('.mode button.active')?.textContent==='原声')
 records.push({id:'FORMAL-RETURN-ORIGINAL',status:'PASS'})
 assert.deepEqual(errors,[])
}catch(error){records.push({id:'runner',status:'FAIL',error:String(error)});process.exitCode=1;if(page)await page.screenshot({path:join(output,'failure.png')}).catch(()=>{})}
finally{if(page)await writeFile(join(output,'page.txt'),await page.locator('body').innerText().catch(()=>''));await app?.close();recorder.kill('SIGINT');await new Promise(done=>{recorder.once('exit',done);setTimeout(done,3000).unref()});await writeFile(join(output,'output.s16'),Buffer.concat(pcm));await writeFile(join(output,'results.json'),JSON.stringify({scope:'Built production Vue page and production Native Host, isolated live-source data directory; debug Electron launch, not packaged release or quality acceptance',records,errors},null,2));if(sinkId)spawnSync('pw-cli',['destroy',String(sinkId)]);await new Promise(done=>server.close(done))}
console.log(JSON.stringify(records))
