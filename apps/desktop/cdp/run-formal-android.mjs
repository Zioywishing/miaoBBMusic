// The built production Vue page, Electron main/preload and production Native Host.
import {chromium} from 'playwright'
import {createServer} from 'node:http'
import {readFile,mkdir,copyFile,writeFile} from 'node:fs/promises'
import {join,resolve,extname} from 'node:path'
import {fileURLToPath} from 'node:url'
import {spawn,spawnSync} from 'node:child_process'
import assert from 'node:assert/strict'
const root=fileURLToPath(new URL('../../../',import.meta.url))
const output=resolve(process.env.MIAOBB_FORMAL_OUTPUT ?? join(root,'artifacts/playback-v1/formal-android'))
await mkdir(output,{recursive:true})
const device=process.env.MIAOBB_ANDROID_DEVICE??'192.168.124.10:46381';const pkg='com.miaobb.music.miaobbmusic_mobile.mediaprobe'
const adb=(...args)=>{const r=spawnSync('adb',['-s',device,...args],{maxBuffer:512*1024*1024});assert.equal(r.status,0,r.stderr.toString());return r.stdout}
const probe=(action,...args)=>{const r=spawnSync('python3',[join(root,'tool/playback-v1/android-probe.py'),device,action,...args],{timeout:60000});assert.equal(r.status,0,r.stderr.toString())}
const capturedBytes=()=>Number(adb('shell','run-as',pkg,'stat','-c','%s','files/probe-output.s16').toString().trim())
const web=join(root,'apps/web/dist')
const server=createServer(async(req,res)=>{try{const path=resolve(web,'.'+new URL(req.url,'http://localhost').pathname);if(!path.startsWith(web+'/')&&path!==web)throw Error('invalid path');const file=path===web?join(web,'index.html'):path;res.setHeader('Content-Type',({'.html':'text/html','.js':'text/javascript','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'})[extname(file)]??'application/octet-stream');res.end(await readFile(file))}catch{res.writeHead(404).end()}})
await new Promise(done=>server.listen(18765,'127.0.0.1',done));const url='http://127.0.0.1:18765'
const records=[],errors=[];let app,page
try{
 probe('connect')
 app=await chromium.connectOverCDP('http://127.0.0.1:9228')
 const targets=await (await fetch('http://127.0.0.1:9228/json/list')).json()
 const visible=targets.filter(t=>{const d=JSON.parse(t.description||'{}');return d.attached&&d.visible&&d.width>0&&d.height>0});assert.equal(visible.length,1)
 for(const candidate of app.contexts()[0].pages()){const session=await candidate.context().newCDPSession(candidate);const {targetInfo}=await session.send('Target.getTargetInfo');await session.detach();if(targetInfo.targetId===visible[0].id)page=candidate}
 assert.ok(page);page.on('pageerror',e=>errors.push(String(e)))
 await page.goto(url+'/?host=mobile#/video/BV1LeWwz3EZU')
 probe('capture')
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
 await page.waitForTimeout(250);const audioStart=capturedBytes();await page.waitForTimeout(1500);const audioEnd=capturedBytes()
 records.push({id:'FORMAL-KTV-SWITCH',status:'PASS',audioStart,audioEnd,position:await page.locator('video').evaluate(m=>m.currentTime)})
 await page.screenshot({path:join(output,'player.png')})
 await page.getByRole('button',{name:'原声',exact:true}).click();await page.waitForFunction(()=>document.querySelector('.mode button.active')?.textContent==='原声')
 records.push({id:'FORMAL-RETURN-ORIGINAL',status:'PASS'})
 assert.deepEqual(errors,[])
}catch(error){records.push({id:'runner',status:'FAIL',error:String(error)});process.exitCode=1;if(page)await page.screenshot({path:join(output,'failure.png')}).catch(()=>{})}
finally{
 if(page)await writeFile(join(output,'page.txt'),await page.locator('body').innerText().catch(()=>''));
 try{probe('stop','--output',join(output,'output.s16'))}catch(e){records.push({id:'capture-stop',status:'FAIL',error:String(e)});process.exitCode=1}
 await app?.close();
 await mkdir(join(output,'native'),{recursive:true});
 await writeFile(join(output,'native.tar'),adb('exec-out','run-as',pkg,'tar','-C','files','-cf','-','separation-v2'));
 assert.equal(spawnSync('tar',['-xf',join(output,'native.tar'),'-C',join(output,'native')]).status,0);
 await writeFile(join(output,'results.json'),JSON.stringify({scope:'Built production Vue page and production optimized Native in debug Android capture host; not packaged release or quality acceptance',records,errors},null,2));
 await new Promise(done=>server.close(done))
}
console.log(JSON.stringify(records))
