// Run after build-web-plugins.mjs to exercise the actual packaged DSP and graph node.
import assert from 'node:assert/strict'
import {readFile, mkdtemp, writeFile, rm} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {pathToFileURL} from 'node:url'
import {createRequire} from 'node:module'

const require = createRequire(new URL('../../apps/web/package.json', import.meta.url))
const {unzipSync} = require('fflate')
const root = new URL('../../', import.meta.url)
const {version} = JSON.parse(await readFile(new URL('plugins/separation/plugin.json',root)))
const files = unzipSync(await readFile(new URL(`target/plugins/web/org.miaobb.separation-${version}-web.mbplugin`,root)))
const dir = await mkdtemp(join(tmpdir(),'miaobb-pitch-'))
try {
  for (const name of ['index.mjs','pitch-dsp.mjs']) await writeFile(join(dir,name),files[name])
  const plugin = await import(pathToFileURL(join(dir,'index.mjs')))
  const node = await plugin.createNode('blend',{assets:{'pitch-dsp.mjs':pathToFileURL(join(dir,'pitch-dsp.mjs')).href}})
  for (const rate of [44100,48000]) {
    for (const key of [-6,-1,0,1,6]) {
      const counts = [0,0], last = [0,0], frequencies = [440,330]
      for (let start = 0; start < rate; start += 1920) {
        const frames = Math.min(1920,rate-start)
        const data = Float32Array.from({length:frames*2},(_,i)=>Math.sin(2*Math.PI*frequencies[i%2]*(start+(i>>1))/rate))
        const frame = {kind:'audio',frames,sampleRate:rate,channels:2,timestamp:start/rate,data}
        const [out] = await node.process([frame,frame],{0:.25,1:.75,3:key})
        assert.equal(out.timestamp,frame.timestamp)
        assert.equal(out.frames,frames)
        assert.equal(out.data.length,frames*2)
        if (!key) assert.deepEqual(out.data,data)
        for(let i=0;i<out.data.length;i++) {
          const ch=i%2, sample=out.data[i]
          assert.ok(Number.isFinite(sample))
          if(start+(i>>1)>=rate/2 && last[ch]<=0 && sample>0) counts[ch]++
          last[ch]=sample
        }
      }
      for(const [ch,count] of counts.entries()) assert.ok(Math.abs(count*2-frequencies[ch]*2**(key/12))<6,`rate=${rate} key=${key} frequency=${count*2}`)
    }
  }
  const silence = {kind:'audio',frames:1920,sampleRate:48000,channels:2,timestamp:50,data:new Float32Array(3840)}
  const [afterSeek] = await node.process([silence,silence],{3:3})
  assert.deepEqual(afterSeek.data,silence.data)
  console.log('Packaged stereo pitch, duration, dry bypass, tail block and seek checks passed.')

  const job={jobId:'race',parameters:{videoId:'1',partId:'1'}}
  const storage=new Map()
  const context={configuration:{},storage:{get:key=>storage.get(key),put:(key,value)=>storage.set(key,structuredClone(value))},publish(){},async call(){throw Error('snapshot unavailable')},async *decodeAudio(){}}
  const begin=()=>plugin.call('plugin.tasks.start',job,context)
  const first=begin()
  await assert.rejects(begin(),/TASK_ALREADY_RUNNING/)
  await assert.rejects(first,/snapshot unavailable/)
  context.call=async()=>({desired:'paused'})
  await begin()
  await plugin.dispose()
  assert.ok(['cancelled','completed'].includes(storage.get('job:race').state))
  console.log('Concurrent start, initialization failure, retry and disposal passed.')
} finally {
  await rm(dir,{recursive:true,force:true})
}
