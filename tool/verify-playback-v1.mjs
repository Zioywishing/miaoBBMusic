#!/usr/bin/env node
// Structured gate: missing acceptance evidence is never counted as PASS.
import { spawn } from 'node:child_process'
import { readFile, writeFile, mkdir } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import { join } from 'node:path'
import { createHash } from 'node:crypto'

const root=fileURLToPath(new URL('../',import.meta.url))
const runId=new Date().toISOString().replaceAll(':','-')
const output=join(root,'artifacts/playback-v1',runId)
await mkdir(output,{recursive:true})
const records=[]
async function command(id,cmd,args,env={}) {
  const chunks=[]
  const child=spawn(cmd,args,{cwd:root,env:{...process.env,...env},stdio:['ignore','pipe','pipe']})
  child.stdout.on('data',b=>{chunks.push(b);process.stdout.write(b)})
  child.stderr.on('data',b=>{chunks.push(b);process.stderr.write(b)})
  const code=await new Promise((resolve,reject)=>{child.once('error',reject);child.once('close',resolve)})
  await writeFile(join(output,`${id}.log`),Buffer.concat(chunks))
  return code
}
let sinkId
const android=process.argv[2]==='--m0-android'
const device=process.argv[3]
try {
  if (process.argv[2] !== '--m0-desktop' && !(android && device)) throw Error('Usage: node tool/verify-playback-v1.mjs --m0-desktop | --m0-android ADB_SERIAL (full release gate is not implemented)')
  const media=join(output,'media')
  if(await command('generate','python3',['tool/playback-v1/generate-media.py',media])!==0)throw Error('media generation failed')
  if(android) {
    for(const fault of ['', 'silence','wrong-track']) {
      const id=fault||'baseline'
      const destination=join(output,id)
      await mkdir(destination,{recursive:true})
      if(await command(`${id}-connect`,'python3',['tool/playback-v1/android-probe.py',device,'connect'])!==0)throw Error('Android probe unavailable')
      try {
        if(await command(`${id}-capture`,'python3',['tool/playback-v1/android-probe.py',device,'capture'])!==0)throw Error('Own-app output capture unavailable')
        const code=await command(id,'node',['apps/desktop/cdp/run-mse-probe.mjs'],{MIAOBB_ANDROID_DEVICE:device,MIAOBB_PROBE_PORT:'18765',MIAOBB_PROBE_CDP:'http://127.0.0.1:9228',MIAOBB_M0_MEDIA:media,MIAOBB_M0_OUTPUT:destination,MIAOBB_AUDIO_FAULT:fault})
        if(code!==0)throw Error(`${id}: Android control probe failed`)
      } finally {
        if(await command(`${id}-stop`,'python3',['tool/playback-v1/android-probe.py',device,'stop','--output',join(destination,'output.s16')])!==0)throw Error('Could not stop/read Android capture')
      }
      const code=await command(`${id}-output`,'python3',['tool/playback-v1/verify-android-output.py',join(destination,'output.s16')])
      const audio=JSON.parse(await readFile(join(destination,'output.json'),'utf8'))
      const controls=JSON.parse(await readFile(join(destination,'mse-probe.json'),'utf8'))
      const expected=fault==='silence'?'M0-ANDROID-ORIGINAL-OUTPUT':'M0-ANDROID-INSTRUMENTAL-OUTPUT'
      const pass=controls.results.length===7 && controls.results.every(r=>r.status==='PASS') && (fault ? code!==0&&audio.results.some(r=>r.id===expected&&r.status==='FAIL') : code===0&&audio.results.every(r=>r.status==='PASS'))
      records.push({id,status:pass?'PASS':'FAIL',exitCode:code,evidence:[`${id}/mse-probe.json`,`${id}/output.json`],expectedFault:fault||null})
      if(!pass)throw Error(`${id}: Android output gate failed`)
    }
  } else {
  const sink=`miaobb_probe_${process.pid}`
  if(await command('sink-create','pw-cli',['create-node','adapter',`{ factory.name=support.null-audio-sink node.name=${sink} media.class=Audio/Sink object.linger=true audio.position=[ FL FR ] }`])!==0)throw Error('isolated output sink unavailable')
  const child=spawn('pw-dump',[],{stdio:['ignore','pipe','inherit']});const chunks=[]
  child.stdout.on('data',b=>chunks.push(b));await new Promise(r=>child.once('close',r))
  sinkId=JSON.parse(Buffer.concat(chunks).toString()).find(node=>node.info?.props?.['node.name']===sink)?.id
  if(sinkId===undefined)throw Error('isolated sink was not created')
  for(const fault of ['', 'silence','wrong-track']) {
    const id=fault||'baseline'
    const destination=join(output,id)
    const code=await command(id,'node',['apps/desktop/cdp/run-mse-probe.mjs'],{PULSE_SINK:sink,MIAOBB_M0_MEDIA:media,MIAOBB_M0_OUTPUT:destination,MIAOBB_AUDIO_FAULT:fault})
    const result=JSON.parse(await readFile(join(destination,'mse-probe.json'),'utf8'))
    const expected=fault==='silence'?'M0-ORIGINAL-OUTPUT':'M0-INSTRUMENTAL-OUTPUT'
    const pass=fault ? code!==0 && result.results.some(r=>r.id===expected&&r.status==='FAIL') : code===0&&result.results.length===9&&result.results.every(r=>r.status==='PASS')
    records.push({id,status:pass?'PASS':'FAIL',exitCode:code,evidence:`${id}/mse-probe.json`,expectedFault: fault||null})
    if(!pass)throw Error(`${id}: baseline or fault detection gate failed`)
  }
  }
} catch(error) {
  records.push({id:'runner',status:'FAIL',error:String(error)});process.exitCode=1
} finally {
  if(sinkId!==undefined)await command('sink-destroy','pw-cli',['destroy',String(sinkId)])
  const source=await readFile(join(root,'apps/web/src/playback/SegmentedPlayback.ts'))
  const results={runId,scope:android?'M0 Android probe only':'M0 desktop probe only',controllerHash:createHash('sha256').update(source).digest('hex'),records,releaseAcceptance:'NOT_RUN',remaining:['calibrated AV sync and offset injection','real music quality baseline','Android background execution','production integration and exact release packages','full acceptance matrix and soak']}
  await writeFile(join(output,'results.json'),JSON.stringify(results,null,2)+'\n')
  console.log(`Evidence: ${output}`)
}
