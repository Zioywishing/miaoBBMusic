import { VideoSampleSink } from 'mediabunny'
import { mediaInput, audioFrames, AUDIO_RATE } from '@/playback/decode'
import { WebGraph, hostNode } from '@/playback/graph'
import { compilePlans } from '@/playback/planner'
import { pluginStorage } from '@/playback/storage'
import type { WebPlugin, PluginContext, MediaFrame, PluginPlan } from '@plugin-sdk'
import type { ProcessingNodeSelection } from '@contracts/player'
const scope = self as unknown as { postMessage(value: unknown, transfer?: Transferable[]): void; onmessage: ((event: MessageEvent) => void) | null }
const post = (value: unknown, transfer?: Transferable[]) => scope.postMessage(value, transfer)
let visible = true
let requestId = 0, epoch = 0
interface ActiveDecode {
  abort: AbortController
  videoAbort?: AbortController
  videoTrack?: any
  audioOnly?: boolean
  videoGeneration: number
  pendingVideoStart?: number
  pendingVideoSingleFrame?: boolean
  fail?: (error: unknown) => void
  inputs: ReturnType<typeof mediaInput>[]
}
let active: ActiveDecode | undefined, graph = new WebGraph([])
const pending = new Map<number, { resolve: (value: any) => void; reject: (error: Error) => void }>()
const call = (method: string, payload: Record<string, unknown> = {}): Promise<any> => new Promise((resolve, reject) => { const id = ++requestId; pending.set(id, { resolve, reject }); post({ type: 'host', id, method, payload }) })
let moduleGeneration = 0
const plugins = new Map<string, Promise<{ module: WebPlugin; context: PluginContext; manifest: any }>>()
async function plugin(id: string) {
  let loaded = plugins.get(id)
  if (!loaded) { loaded = (async () => {
    const { manifest, assets } = await call('plugins.assets', { id })
    const entry = new URL(assets[manifest.entry]); entry.searchParams.set('instance', String(++moduleGeneration))
    const module = await import(/* @vite-ignore */ entry.href) as WebPlugin
    const storage = pluginStorage(id)
    const context: PluginContext = { id, assets, assetHashes: manifest.files, storage, configuration: await storage.get('configuration') ?? {}, call: (method, payload = {}) => call('plugins.call', { id, method, payload }),
      async *decodeAudio(source, frames, signal) { const resolved = await call('media.resolve', source), input = mediaInput(resolved.audioUrl); try { yield* audioFrames(input, Number(source.positionMs ?? 0) / 1000, frames, resolved.contentIdentity, signal, typeof source.endMs==='number'?source.endMs/1000:Infinity,undefined,typeof source.sampleRate==='number'?source.sampleRate:AUDIO_RATE) } finally { input.dispose(); await call('media.release', { sourceId: resolved.sourceId }) } },
      publish: (topic, value) => post({ type: 'plugin-event', id, topic, value }) }
    return { module, context, manifest }
  })(); plugins.set(id, loaded); loaded.catch(() => plugins.delete(id)) }
  return loaded
}
let prepared: WebGraph | undefined
async function prepare(nodes: ProcessingNodeSelection[], edges: any, source?: Record<string, unknown>) {
  const entries: {selection: ProcessingNodeSelection; descriptor: any; node: import('@plugin-sdk').WebNode; owner?: string; defaults?: Record<string,number>; initialize?: () => Promise<import('@plugin-sdk').WebNode> | import('@plugin-sdk').WebNode}[] = []
  try {
    let expanded: {selection:ProcessingNodeSelection;owner?:string;defaults:Record<string,number>}[] = nodes.map(selection => ({selection, owner: selection.instanceId!, defaults: {}})), connections = edges, selections = nodes
    if (!edges) {
      const plans = []
      for (const selection of nodes) {
        if (selection.pluginId === '$host') throw Error('HOST_NODES_REQUIRE_EXPLICIT_GRAPH')
        const {module,context,manifest} = await plugin(selection.pluginId)
        let plan: PluginPlan
        if (module.createPlan) plan = await module.createPlan({...context,media:{audio:{sampleRate:AUDIO_RATE,channels:2},video:true,source},call:(method,payload)=>method.startsWith('player.')&&!['player.snapshot','player.getGraph','player.metrics'].includes(method)?Promise.reject(Error('CONTROL_MUTATION_FROM_MEDIA_CALLBACK')):context.call(method,payload)}, {...selection, instanceId: selection.instanceId!})
        else {
          const descriptor = manifest.nodes.find((n: any) => n.id === selection.nodeId)
          if (!descriptor?.ports) throw Error('PLUGIN_NODE_NOT_DECLARED')
          const kinds = new Set<'audio'|'video'>(), outputs: PluginPlan['outputs'] = []
          descriptor.ports.outputs.forEach((p:any,port:number) => { if (!kinds.has(p.kind)) {kinds.add(p.kind);outputs.push({kind:p.kind,from:{node:'effect',port}})} })
          plan = {nodes:[{id:'effect',nodeId:selection.nodeId}],edges:[],inputs:descriptor.ports.inputs.map((p:any,port:number)=>({kind:p.kind,to:{node:'effect',port}})),outputs}
        }
        plans.push({selection,plan})
      }
      const compiled = compilePlans(plans); expanded = compiled.nodes; connections = compiled.edges; selections = compiled.selections
    }
    for (const {selection,owner,defaults} of expanded) {
      if (selection.pluginId === '$host') { const count = Math.max(2, ...Object.keys(selection.parameters ?? {}).map(Number).filter(Number.isFinite).map(n => n + 1)); entries.push({selection,owner,defaults,...hostNode(selection.nodeId,count)}); continue }
      const { module, context, manifest } = await plugin(selection.pluginId), descriptor = manifest.nodes.find((n: any) => n.id === selection.nodeId)
      if (!descriptor?.ports) throw Error('PLUGIN_NODE_NOT_DECLARED')
      entries.push({selection,owner,defaults,descriptor,node:{process(){throw Error('GRAPH_NOT_PREPARED')}},initialize:()=>module.createNode(selection.nodeId,{...context,call:(method,payload)=>method.startsWith('player.')&&!['player.snapshot','player.getGraph','player.metrics'].includes(method)?Promise.reject(Error('CONTROL_MUTATION_FROM_MEDIA_CALLBACK')):context.call(method,payload)},selection.configuration)})
    }
    const candidate = new WebGraph(entries, connections)
    for (const entry of entries) if(entry.initialize) entry.node = await entry.initialize()
    await prepared?.dispose(); prepared = candidate
    return {blockFrames:candidate.blockFrames,nodes:selections,resolvedGraph:{nodes:entries.map(e=>e.selection),edges:candidate.edges}}
  } catch (error) { for (const entry of entries) await entry.node.dispose?.(); throw error }
}

let serial = 0
const credits = new Map<number, { release: () => void; kind: 'audio' | 'video' }>()
function releaseVideoCredits() {
  for (const [id, entry] of credits) {
    if (entry.kind === 'video') {
      entry.release()
      credits.delete(id)
    }
  }
}
function stopVideoLoop() {
  if (!active) return
  active.videoAbort?.abort()
  active.videoAbort = undefined
  releaseVideoCredits()
}
function stop() {
  stopVideoLoop()
  active?.abort.abort()
  for (const input of active?.inputs ?? []) input.dispose()
  active = undefined
  for (const entry of credits.values()) entry.release()
  credits.clear()
}
async function emit(frame: MediaFrame, current: number, signal: AbortSignal, videoGeneration?: number) {
  if (signal.aborted || current !== epoch) { if (frame.kind === 'video') frame.frame.close(); return }
  const id = ++serial
  const consumed = new Promise<void>(resolve => credits.set(id, { release: resolve, kind: frame.kind }))
  if (frame.kind === 'audio') post({ type: 'audio', epoch: current, id, ...frame }, [frame.data.buffer as ArrayBuffer])
  else post({ type: 'video', epoch: current, id, videoGeneration, ...frame }, [frame.frame])
  return consumed
}
function startVideoLoop(
  videoTrack: any,
  start: number,
  current: number,
  masterSignal: AbortSignal,
  videoAbort: AbortController,
  videoGeneration: number,
  fail: (error: unknown) => void,
  singleFrame = false,
) {
  const videoSignal = videoAbort.signal
  const resumePos = Math.max(0, start)
  const isAborted = () => masterSignal.aborted || videoSignal.aborted || current !== epoch
  const iterator = new VideoSampleSink(videoTrack).samples(resumePos)[Symbol.asyncIterator]()
  const closeIterator = () => {
    if (typeof iterator.return === 'function') void Promise.resolve(iterator.return()).catch(() => {})
  }
  masterSignal.addEventListener('abort', closeIterator, { once: true })
  videoSignal.addEventListener('abort', closeIterator, { once: true })
  void (async () => {
    const queue: Promise<void>[] = []
    try {
      while (!isAborted()) {
        const next = await iterator.next()
        if (next.done) break
        const sample = next.value
        let raw: VideoFrame | undefined, result: MediaFrame | undefined
        try {
          if (isAborted()) break
          raw = sample.toVideoFrame()
          result = await graph.process({ kind: 'video', timestamp: sample.timestamp, frame: raw }, videoSignal)
          if (isAborted()) {
            if (result.kind === 'video') result.frame.close()
            break
          }
          const frameDurationUs = result.kind === 'video' ? (result.frame.duration ?? 33333) : 33333
          const frameEnd = sample.timestamp + frameDurationUs / 1e6
          if (singleFrame && frameEnd < resumePos - 0.05) {
            if (result.kind === 'video') result.frame.close()
            continue
          }
          queue.push(emit(result, current, videoSignal, videoGeneration))
          if (singleFrame) break
          if (queue.length >= 6) await queue.shift()
        } finally {
          sample.close()
          if (raw && (result?.kind !== 'video' || result.frame !== raw)) raw.close()
        }
      }
      if (!isAborted() && !singleFrame) {
        post({ type: 'video-end', epoch: current, videoGeneration })
        await Promise.all(queue)
      }
    } finally {
      masterSignal.removeEventListener('abort', closeIterator)
      videoSignal.removeEventListener('abort', closeIterator)
      closeIterator()
    }
  })().catch(error => { if (!isAborted()) fail(error) })
}
function pauseVideo(targetEpoch?: number) {
  visible = false
  if (active && (targetEpoch === undefined || targetEpoch === epoch)) {
    active.pendingVideoStart = undefined
    active.pendingVideoSingleFrame = undefined
    stopVideoLoop()
  }
}
function resumeVideoAt(position: number, targetEpoch?: number, nextGen?: number, singleFrame = false) {
  visible = true
  const resumePos = Math.max(0, Number.isFinite(position) ? position : 0)
  if (active && (targetEpoch === undefined || targetEpoch === epoch) && !active.abort.signal.aborted) {
    const videoGeneration = typeof nextGen === 'number' ? nextGen : active.videoGeneration + 1
    active.videoGeneration = videoGeneration
    stopVideoLoop()
    if (active.audioOnly) {
      post({ type: 'video-end', epoch, videoGeneration })
    } else if (active.videoTrack && active.fail) {
      const videoAbort = new AbortController()
      active.videoAbort = videoAbort
      startVideoLoop(active.videoTrack, resumePos, epoch, active.abort.signal, videoAbort, videoGeneration, active.fail, singleFrame)
    } else {
      active.pendingVideoStart = resumePos
      active.pendingVideoSingleFrame = singleFrame
    }
  }
}
async function decode(source: any, start: number, current: number, initialVisible?: boolean, initialVideoGeneration = 0) {
  stop()
  if (typeof initialVisible === 'boolean') visible = initialVisible
  epoch = current
  const abort = new AbortController(), signal = abort.signal
  const isAudioOnly = Boolean(source?.audioOnly) || (!source?.videoUrl && Boolean(source?.audioUrl))
  const videoInput = isAudioOnly ? null : mediaInput(source.videoUrl)
  const audioInput = !isAudioOnly && source.audioUrl === source.videoUrl ? videoInput! : mediaInput(source.audioUrl)
  const inputs = [...new Set([videoInput, audioInput].filter((input): input is ReturnType<typeof mediaInput> => Boolean(input)))]
  const currentActive: ActiveDecode = { abort, audioOnly: isAudioOnly, videoGeneration: initialVideoGeneration, inputs }
  active = currentActive
  const [videoTrack, audioTrack] = await Promise.all([
    videoInput ? videoInput.getPrimaryVideoTrack() : Promise.resolve(null),
    audioInput.getPrimaryAudioTrack(),
  ])
  if (signal.aborted || active !== currentActive) return
  if (!isAudioOnly && !videoTrack) throw Error('VIDEO_TRACK_MISSING')
  if (isAudioOnly && !audioTrack) throw Error('AUDIO_TRACK_MISSING')
  currentActive.videoTrack = videoTrack
  const durations = await Promise.all([videoTrack?.getDurationFromMetadata(), audioTrack?.getDurationFromMetadata()])
  const duration = Math.max(...durations.map(value => value ?? 0)) || source.durationMs / 1000
  if (signal.aborted || active !== currentActive) return
  post({type:'metadata',epoch:current,durationMs:duration*1000})
  const fail = (error: unknown) => { if (!signal.aborted) { post({ type: 'failure', epoch: current, error: String(error) }); stop() } }
  currentActive.fail = fail
  void (async () => {
    const packets:Promise<void>[]=[],windows:Promise<void>[]=[];let delivery=Promise.resolve(),end=start
    const enqueue=async(frame:import('@plugin-sdk').AudioFrame)=>{
      const skip=Math.min(frame.frames,Math.max(0,Math.ceil((start-frame.timestamp)*AUDIO_RATE)));if(skip===frame.frames)return
      const render=await graph.audioWindow(frame,signal)
      const next=delivery.then(async()=>{for(let offset=skip;offset<frame.frames&&!signal.aborted;offset+=1920){const count=Math.min(1920,frame.frames-offset),chunk=await render(offset,count)
        // Own each small transport buffer; never detach the retained window or a shared branch.
        packets.push(emit({...chunk,data:chunk.data.slice()},current,signal));if(packets.length>=6)await packets.shift()
      }})
      void next.catch(fail);delivery=next;windows.push(next);if(windows.length>=2)await windows.shift()
    }
    const audioStart=Math.floor(start*AUDIO_RATE/graph.blockFrames)*graph.blockFrames/AUDIO_RATE
    for await(const frame of audioTrack?audioFrames(audioInput,audioStart,graph.blockFrames,source.contentIdentity,signal,Infinity,duration):[]){if(signal.aborted)break;end=frame.timestamp+frame.frames/frame.sampleRate;await enqueue(frame)}
    while(!signal.aborted&&end+1/AUDIO_RATE<duration){const frames=Math.min(graph.blockFrames,Math.ceil((duration-end)*AUDIO_RATE));await enqueue({kind:'audio',timestamp:end,sampleRate:AUDIO_RATE,channels:2,frames,data:new Float32Array(frames*2),contentIdentity:source.contentIdentity});end+=frames/AUDIO_RATE}
    await delivery
    if(!signal.aborted){post({type:'audio-end',epoch:current});await Promise.all(packets)}
  })().catch(fail)
  if (isAudioOnly) {
    if (!signal.aborted) {
      post({ type: 'video-end', epoch: current, videoGeneration: currentActive.videoGeneration })
    }
  } else if (visible && !signal.aborted && videoTrack) {
    const videoStart = currentActive.pendingVideoStart ?? start
    const singleFrame = Boolean(currentActive.pendingVideoSingleFrame)
    currentActive.pendingVideoStart = undefined
    currentActive.pendingVideoSingleFrame = undefined
    const videoAbort = new AbortController()
    currentActive.videoAbort = videoAbort
    startVideoLoop(videoTrack, videoStart, current, signal, videoAbort, currentActive.videoGeneration, fail, singleFrame)
  }
}
scope.onmessage = async ({ data: d }) => {
  if (d.type === 'host-result') { const p = pending.get(d.id); pending.delete(d.id); if (d.error) p?.reject(Error(d.error)); else p?.resolve(d.value); return }
  if (d.type === 'video-pause') { pauseVideo(d.epoch); return }
  if (d.type === 'video-resume') { resumeVideoAt(Number(d.position ?? 0), d.epoch, d.videoGeneration, Boolean(d.singleFrame)); return }
  if (d.type === 'visibility') { if (d.visible) resumeVideoAt(Number(d.position ?? 0), d.epoch, d.videoGeneration, Boolean(d.singleFrame)); else pauseVideo(d.epoch); return }
  if (d.type === 'credit') { if (d.epoch === epoch) { credits.get(d.id)?.release(); credits.delete(d.id) } return }
  try {
    let value: unknown
    if (d.type === 'prepare') value = await prepare(d.nodes, d.edges, d.source)
    if (d.type === 'parameters') { graph.parameters(d.nodes); value = {} }
    if (d.type === 'open') { if (prepared) { const old = graph; graph = prepared; prepared = undefined; stop(); await old.dispose() } await decode(d.source, d.position, d.epoch, d.visible, d.videoGeneration); value = {} }
    if (d.type === 'stop') { stop(); value = {} }
    if (d.type === 'plugin-call') { const { module, context } = await plugin(d.pluginId); if (!module.call) throw Error('PLUGIN_METHOD_NOT_FOUND'); value = await module.call(d.method, d.payload, context) }
    if (d.type === 'activate') {const{module,context}=await plugin(d.pluginId);value=await module.call?.('plugin.activate',{topic:d.topic},context)}
    if (d.type === 'unload') { stop(); await graph.dispose(); graph = new WebGraph([]); await prepared?.dispose(); prepared = undefined; const loaded = await plugins.get(d.pluginId); await loaded?.module.dispose?.();await loaded?.context.storage.close?.(); plugins.delete(d.pluginId); value = {} }
    if (d.id !== undefined) { const buffer=(value as {buffer?:ArrayBuffer}|undefined)?.buffer; post({ type: 'result', id: d.id, value },buffer instanceof ArrayBuffer?[buffer]:undefined) }
  } catch (error) { post({ type: 'result', id: d.id, error: String(error) }) }
}
