import {engine,disposeEngine} from './engine.js'
import {createPitch} from './pitch.js'
import catalog from '../models.json'
const jobs=new Map(),taskRunners=new Map();let disposing=false,activating=false,playbackActive=false;const idleWaiters=new Set()
function updatePlayback(player){playbackActive=player.desired==='playing';if(!playbackActive)for(const done of [...idleWaiters])done()}
async function waitIdle(signal){while(playbackActive&&!signal.aborted)await new Promise(resolve=>{const done=()=>{idleWaiters.delete(done);signal.removeEventListener('abort',done);resolve()};idleWaiters.add(done);signal.addEventListener('abort',done,{once:true})});if(signal.aborted)throw new DOMException('Cancelled','AbortError')}
const inferStems=async(input,context,name,signal)=>(await engine(context)).request('infer',{input,name},signal)
export function createPlan(context,selection){if(selection.nodeId!=='mix')throw Error('UNKNOWN_EFFECT');return{nodes:[{id:'stems',nodeId:'stems'},{id:'blend',nodeId:'blend'}],edges:[{from:{node:'stems',port:0},to:{node:'blend',port:0}},{from:{node:'stems',port:1},to:{node:'blend',port:1}}],inputs:[{kind:'audio',to:{node:'stems',port:0}}],outputs:[{kind:'audio',from:{node:'blend',port:0}}],order:{stage:200}}}
export async function createNode(id,context,configuration={}){
 const transpose=createPitch(context.assets['pitch-dsp.mjs'])
 if(id==='blend')return{async process([voice,backing],parameters,signal){const vocal=parameters[0]??1,instrumental=parameters[1]??0,gain=parameters[2]??1,data=new Float32Array(voice.data.length);for(let i=0;i<data.length;i++)data[i]=(voice.data[i]*vocal+backing.data[i]*instrumental)*gain;return[await transpose({...voice,data},parameters[3],signal)]}}
 const name=configuration.model??context.configuration.model??'UVR_MDXNET_KARA.onnx';if(!context.assets[name]||!context.assets[`${name}.graph.json`])throw Error('MODEL_NOT_INSTALLED');await engine(context)
 if(id==='stems')return{async process([input],parameters,signal){const parts=await inferStems(input,context,name,signal);return[{...input,data:parts.vocals},{...input,data:parts.instrumental}]}}
 // Explicit diagnostic graphs may still address the complete effect directly.
 if(id==='mix')return{async process([input],parameters,signal){const parts=await inferStems(input,context,name,signal),gain=parameters[2]??1,data=new Float32Array(input.data.length);for(let i=0;i<data.length;i++)data[i]=(parts.vocals[i]*(parameters[0]??1)+parts.instrumental[i]*(parameters[1]??0))*gain;return[await transpose({...input,data},parameters[3],signal),{...input,data:parts.vocals},{...input,data:parts.instrumental}]}}
 throw Error('UNKNOWN_NODE')
}
function wavHeader(frames,sampleRate){const bytes=frames*8;if(bytes>0xffffffff-36)throw Error('WAV_SIZE_LIMIT');const buffer=new ArrayBuffer(44),view=new DataView(buffer);let at=0
 const text=s=>{for(const c of s)view.setUint8(at++,c.charCodeAt(0))},u32=n=>{view.setUint32(at,n,true);at+=4},u16=n=>{view.setUint16(at,n,true);at+=2}
 text('RIFF');u32(36+bytes);text('WAVEfmt ');u32(16);u16(3);u16(2);u32(sampleRate);u32(sampleRate*8);u16(8);u16(32);text('data');u32(bytes);return buffer}
async function exportJob(payload,context){const job=await context.storage.get(`job:${payload.jobId}`);if(!job||job.state!=='completed')throw Error('TASK_NOT_COMPLETED');if(!['vocals','instrumental'].includes(payload.stem??'vocals'))throw Error('UNKNOWN_STEM');return job}
async function frameCount(job,stem,context){if(job.chunkFrames)return job.chunkFrames.reduce((n,v)=>n+v,0);let frames=0;for(let i=0;i<job.chunks;i++)frames+=(await context.storage.get(`job-data:${job.jobId}:${stem}:${i}`)).length/2;return frames}
export async function call(method,payload,context){
 if(method==='plugin.activate'){
  if(disposing)return{enabled:false};if(activating)return{active:true};activating=true
  try{const player=await context.call('player.snapshot');updatePlayback(player);if(!context.configuration.autoPrecompute){for(const[id,abort]of jobs)if(id.startsWith('auto-'))abort.abort();return{enabled:false}}
   if(player.desired==='playing'){for(const[id,abort]of jobs)if(id.startsWith('auto-'))abort.abort();return{waiting:'playback'}}
   if([...jobs.keys()].some(id=>id.startsWith('auto-')))return{active:true}
   const app=await context.call('app.getCoreSnapshot'),ids=new Set();const walk=node=>{for(const id of node.videoIds??[])ids.add(id);for(const child of node.children??[])walk(child)};walk(app.favorites)
   const model=context.configuration.model??'UVR_MDXNET_KARA.onnx';for(const id of ids){const detail=await context.call('video.getDetail',{videoId:id});for(const part of detail.parts){const jobId=`auto-${id}-${part.id}-${context.assetHashes[model]?.slice(0,12)??model}`,record=await context.storage.get(`job:${jobId}`);if(record&&['completed','failed'].includes(record.state))continue;await call('plugin.tasks.start',{jobId,parameters:{videoId:id,partId:part.id,quality:80}},context);return{jobId}}}return{complete:true}
  }finally{activating=false}
 }
 if(method==='plugin.settings.get')return await context.storage.get('configuration')??{}
 if(method==='plugin.settings.set'){const value={...await context.storage.get('configuration'),...payload};context.configuration=value;await context.storage.put('configuration',value);void call('plugin.activate',{},context).catch(error=>context.publish('activation-error',String(error)));return value}
 if(method==='plugin.models.status'||method==='separation.status')return(await engine(context)).request('status')
 if(method==='plugin.models.list')return{items:catalog.map(item=>({name:item.filename,label:item.name,installed:!!context.assets[item.filename]&&!!context.assets[`${item.filename}.graph.json`]}))}
 if(method==='plugin.cache.list')return(await engine(context)).request('cache.list')
 if(method==='plugin.cache.clear')return(await engine(context)).request('cache.clear')
 if(method==='plugin.tasks.list')return{items:await Promise.all((await context.storage.keys()).filter(k=>k.startsWith('job:')).map(async k=>{const job=await context.storage.get(k);return !jobs.has(job.jobId)&&['running','queued'].includes(job.state)?{...job,state:'interrupted'}:job}))}
 if(method==='plugin.tasks.cancel'){const active=jobs.get(payload.jobId);if(active)active.abort();else{const job=await context.storage.get(`job:${payload.jobId}`);if(job&&['running','queued'].includes(job.state)){job.state='cancelled';await context.storage.put(`job:${payload.jobId}`,job)}}return{cancelled:true}}
 if(method==='plugin.tasks.export'){const job=await exportJob(payload,context),stem=payload.stem??'vocals',frames=await frameCount(job,stem,context);return{filename:`${payload.jobId}-${stem}.wav`,bytes:44+frames*8,stream:{method:'plugin.tasks.exportChunk',request:{jobId:payload.jobId,stem},chunks:job.chunks+1}}}
 if(method==='plugin.tasks.exportChunk'){const job=await exportJob(payload,context),stem=payload.stem??'vocals',index=Number(payload.index);if(!Number.isSafeInteger(index)||index<0||index>job.chunks)throw Error('EXPORT_CHUNK_OUT_OF_RANGE');if(index===0)return{buffer:wavHeader(await frameCount(job,stem,context),job.sampleRate??44100)};const data=await context.storage.get(`job-data:${job.jobId}:${stem}:${index-1}`);return{buffer:data.buffer.slice(data.byteOffset,data.byteOffset+data.byteLength)}}
 if(method==='plugin.tasks.start'){
  const jobId=String(payload.jobId??crypto.randomUUID());if(jobs.has(jobId))throw Error('TASK_ALREADY_RUNNING');if(disposing)throw Error('PLUGIN_DISPOSING')
  const abort=new AbortController();jobs.set(jobId,abort)
  let ready,failed
  const started=new Promise((resolve,reject)=>{ready=resolve;failed=reject})
  const runner=(async()=>{try{
  const previous=await context.storage.get(`job:${jobId}`),parameters=payload.parameters??previous?.parameters;if(!parameters?.videoId||!parameters?.partId)throw Error('TASK_SOURCE_REQUIRED')
  const state={...previous,jobId,parameters,kind:'batch',state:'running',chunks:previous?.chunks??0,sampleRate:previous?.sampleRate??(previous?.chunks?44100:48000),model:previous?.model??context.configuration.model??'UVR_MDXNET_KARA.onnx',chunkFrames:previous?.chunkFrames??(previous?.chunks?undefined:[]),positionMs:previous?.positionMs??parameters.positionMs??0,error:null};await context.storage.put(`job:${jobId}`,state)
  updatePlayback(await context.call('player.snapshot'));state.state=playbackActive?'queued':'running';await context.storage.put(`job:${jobId}`,state);
  ready(state);try{await waitIdle(abort.signal);const name=state.model;for await(const input of context.decodeAudio({...parameters,positionMs:state.positionMs,sampleRate:state.sampleRate},Math.round(state.sampleRate*5.78),abort.signal)){
    if(abort.signal.aborted)break;if(playbackActive){state.state='queued';await context.storage.put(`job:${jobId}`,state);await waitIdle(abort.signal)}state.state='running';const parts=await inferStems(input,context,name,abort.signal);if(abort.signal.aborted)break
    await context.storage.put(`job-data:${jobId}:vocals:${state.chunks}`,parts.vocals);await context.storage.put(`job-data:${jobId}:instrumental:${state.chunks}`,parts.instrumental);state.chunkFrames?.push(input.frames);state.chunks++;state.positionMs=(input.timestamp+input.frames/input.sampleRate)*1000;await context.storage.put(`job:${jobId}`,state);context.publish('tasks',state);await new Promise(r=>setTimeout(r,0))
   }state.state=abort.signal.aborted?'cancelled':'completed'}catch(error){state.state=abort.signal.aborted?'cancelled':'failed';state.error=abort.signal.aborted?null:String(error)}finally{await context.storage.put(`job:${jobId}`,state);context.publish('tasks',state)}
  }catch(error){failed(error);throw error}finally{jobs.delete(jobId);taskRunners.delete(jobId)}
  })()
  taskRunners.set(jobId,runner)
  void runner.then(()=>{if(jobId.startsWith('auto-')&&!disposing)return call('plugin.activate',{},context)}).catch(error=>context.publish('task-storage-error',String(error)))
  return started
 }
 throw Error('PLUGIN_METHOD_NOT_FOUND')
}
export async function dispose(){disposing=true;for(const abort of jobs.values())abort.abort();await Promise.allSettled([...taskRunners.values()]);await disposeEngine()}
