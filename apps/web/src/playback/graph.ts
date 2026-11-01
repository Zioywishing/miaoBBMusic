import type { ProcessingNodeSelection, ProcessingGraphEdge } from '@contracts/player'
import type { PluginManifest } from '@contracts/plugin-methods'
import type { AudioFrame, MediaFrame, WebNode } from '@plugin-sdk'
type Descriptor = PluginManifest['nodes'][number]
type Loaded = { selection: ProcessingNodeSelection; descriptor: Descriptor; node: WebNode; owner?: string; defaults?: Record<string, number> }
export class WebGraph {
  readonly edges: ProcessingGraphEdge[]; readonly blockFrames: number
  private readonly byId: Map<string, Loaded>
  private readonly incomingEdges = new Map<string, ProcessingGraphEdge>()
  private readonly portsByKind = new Map<string, Record<'audio'|'video',{indices:number[];inputs:ProcessingGraphEdge[]}>>()
  private readonly outputs = new Map<string, ProcessingGraphEdge>()
  constructor(readonly nodes: Loaded[], connections?: ProcessingGraphEdge[] | null) {
    this.byId = new Map(nodes.map(n => [n.selection.instanceId!, n]))
    const ids = new Set<string>()
    for (const n of nodes) { const id = n.selection.instanceId!; if (!id || id.startsWith('$') || ids.has(id)) throw Error('GRAPH_DUPLICATE_INSTANCE'); ids.add(id) }
    this.edges = connections ? structuredClone(connections) : []
    const ports = (id: string, direction: 'inputs' | 'outputs') => id === '$source' ? direction === 'outputs' ? [{ kind: 'audio' }, { kind: 'video' }] : [] : ['$output', '$audioOutput', '$videoOutput'].includes(id) ? direction === 'inputs' ? [{ kind: id === '$videoOutput' ? 'video' : 'audio' }] : [] : this.byId.get(id)?.descriptor.ports?.[direction]
    const incoming = new Set<string>()
    for (const e of this.edges) {
      const from = ports(e.from.node, 'outputs')?.[e.from.port], to = ports(e.to.node, 'inputs')?.[e.to.port], key = `${e.to.node}:${e.to.port}`
      if (!from || !to || from.kind !== to.kind || incoming.has(key)) throw Error('GRAPH_PORT_MISMATCH'); incoming.add(key); this.incomingEdges.set(key, e)
    }
    for (const n of nodes) n.descriptor.ports!.inputs.forEach((_, port) => { if (!incoming.has(`${n.selection.instanceId}:${port}`)) throw Error('GRAPH_INPUT_MISSING') })
    for (const kind of ['audio', 'video']) if (!incoming.has(`${kind === 'audio' ? '$audioOutput' : '$videoOutput'}:0`) && !(kind === 'audio' && incoming.has('$output:0'))) this.edges.push({ from: { node: '$source', port: kind === 'audio' ? 0 : 1 }, to: { node: kind === 'audio' ? '$audioOutput' : '$videoOutput', port: 0 } })
    for (const edge of this.edges) if (['$audioOutput', '$output', '$videoOutput'].includes(edge.to.node)) this.outputs.set(edge.to.node === '$videoOutput' ? 'video' : 'audio', edge)
    const visiting = new Set<string>(), done = new Set<string>()
    const visit = (id: string) => { if (visiting.has(id)) throw Error('GRAPH_CYCLE'); if (done.has(id)) return; visiting.add(id); for (const e of this.edges.filter(e => e.to.node === id)) visit(e.from.node); visiting.delete(id); done.add(id) }
    for (const n of nodes) visit(n.selection.instanceId!)
    for(const n of nodes){const id=n.selection.instanceId!;const compile=(kind:'audio'|'video')=>({indices:n.descriptor.ports!.outputs.flatMap((p,i)=>p.kind===kind?[i]:[]),inputs:n.descriptor.ports!.inputs.flatMap((p,i)=>p.kind===kind?[this.incomingEdges.get(`${id}:${i}`)!]:[])});this.portsByKind.set(id,{audio:compile('audio'),video:compile('video')})}
    this.blockFrames = Math.max(4096, ...nodes.map(n => n.descriptor.blockFrames ?? 4096))
  }
  parameters(nodes: ProcessingNodeSelection[]) { for (const node of this.nodes) node.selection.parameters = { ...node.defaults, ...nodes.find(n => n.instanceId === (node.owner ?? node.selection.instanceId))?.parameters } }
  private runtime(frame: MediaFrame, signal?: AbortSignal, memo = new Map<string, Promise<MediaFrame[]>>(), cuts?: Map<string, Promise<MediaFrame[]>>, offset = 0) {
    const owned = new Set<VideoFrame>()
    const pull = async (id: string, port: number): Promise<MediaFrame> => {
      if (id === '$source') { if (port !== (frame.kind === 'audio' ? 0 : 1)) throw Error('GRAPH_CROSS_MEDIA_DEPENDENCY'); return frame }
      const n = this.byId.get(id); if (!n) throw Error('GRAPH_NODE_MISSING')
      const compiled = this.portsByKind.get(id)![frame.kind], indices = compiled.indices
      if (!memo.has(id)) {
        const cut = cuts?.get(id)
        memo.set(id, cut && frame.kind === 'audio' ? cut.then(values => values.map(value => {
          if(value.kind!=='audio')throw Error('GRAPH_AUDIO_CUT_MISMATCH')
          return {...value,timestamp:frame.timestamp,frames:frame.frames,data:value.data.subarray(offset*2,(offset+frame.frames)*2)}
        })) : (async () => {
          const inputs = await Promise.all(compiled.inputs.map(edge => pull(edge.from.node,edge.from.port)))
          if(signal?.aborted)throw new DOMException('Cancelled','AbortError')
          const output = await n.node.process(inputs,n.selection.parameters??{},signal)
          if(output.length!==indices.length||output.some(value=>value.kind!==frame.kind||Math.abs(value.timestamp-frame.timestamp)>.001))throw Error(`PLUGIN_INVALID_OUTPUT:${n.selection.pluginId}`)
          for(const value of output){if(value.kind==='video')owned.add(value.frame);else if(frame.kind!=='audio'||value.frames!==frame.frames||value.channels!==2||value.sampleRate!==frame.sampleRate||value.data.length!==value.frames*2)throw Error('PLUGIN_INVALID_AUDIO')}
          return output
        })())
      }
      return (await memo.get(id)!)[indices.indexOf(port)]!
    }
    return {pull,owned}
  }
  async process(frame: MediaFrame, signal?: AbortSignal): Promise<MediaFrame> {
    const runtime = this.runtime(frame,signal);let result:MediaFrame|undefined
    try{const edge=this.outputs.get(frame.kind)!;result=await runtime.pull(edge.from.node,edge.from.port);return result}
    finally{for(const f of runtime.owned)if(result?.kind!=='video'||f!==result.frame)f.close()}
  }
  /** Compute windowed ancestors ahead; parameter-sensitive tails execute just before small-block delivery. */
  async audioWindow(frame: AudioFrame, signal?: AbortSignal) {
    const windows = new Map<string, Promise<MediaFrame[]>>(), runtime = this.runtime(frame,signal,windows)
    const reachable=new Set<string>(),visit=(id:string)=>{if(id==='$source'||reachable.has(id))return;reachable.add(id);for(const e of this.portsByKind.get(id)!.audio.inputs)visit(e.from.node)}
    const sink=this.outputs.get('audio')!;visit(sink.from.node)
    for(const id of reachable){const n=this.byId.get(id)!;if((n.descriptor.blockFrames??4096)>4096){const output=this.portsByKind.get(id)!.audio.indices[0];if(output!==undefined)await runtime.pull(id,output)}}
    return async(offset:number,frames:number):Promise<AudioFrame>=>{
      const packet={...frame,timestamp:frame.timestamp+offset/frame.sampleRate,frames,data:frame.data.subarray(offset*2,(offset+frames)*2)},chunk=this.runtime(packet,signal,new Map(),windows,offset),result=await chunk.pull(sink.from.node,sink.from.port)
      if(result.kind!=='audio')throw Error('GRAPH_AUDIO_OUTPUT_MISSING');return result
    }
  }
  async dispose() { for (const n of this.nodes) await n.node.dispose?.() }
}
export function hostNode(id: string, count: number): { descriptor: Descriptor; node: WebNode } {
  const kind = id === 'mix' ? 'audio' : 'video'; let canvas: OffscreenCanvas | undefined
  return { descriptor: { id, name: id, interface: `web-${kind}`, abi: 1, ports: { inputs: Array.from({ length: count }, (_, i) => ({ id: String(i), kind })), outputs: [{ id: 'output', kind }] } }, node: { process(inputs, gains) {
    if (kind === 'audio') { const first = inputs[0]!; if (first.kind !== 'audio') throw Error('MIX_INPUT'); const data = new Float32Array(first.data.length); for (const [j, input] of inputs.entries()) { if (input.kind !== 'audio' || input.frames !== first.frames) throw Error('MIX_ALIGNMENT'); const gain = gains[j] ?? 1 / inputs.length; for (let i = 0; i < data.length; i++) data[i] += input.data[i]! * gain } return [{ ...first, data }] }
    const first = inputs[0]!; if (first.kind !== 'video') throw Error('COMPOSE_INPUT'); canvas ??= new OffscreenCanvas(first.frame.displayWidth, first.frame.displayHeight); if (canvas.width !== first.frame.displayWidth || canvas.height !== first.frame.displayHeight) { canvas.width = first.frame.displayWidth; canvas.height = first.frame.displayHeight }
    const ctx = canvas.getContext('2d')!; ctx.globalAlpha = 1; ctx.fillStyle = '#000'; ctx.fillRect(0, 0, canvas.width, canvas.height); for (const [i, input] of inputs.entries()) { if (input.kind !== 'video') throw Error('COMPOSE_INPUT'); ctx.globalAlpha = gains[i] ?? 1 / inputs.length; ctx.drawImage(input.frame, 0, 0, canvas.width, canvas.height) } return [{ ...first, frame: new VideoFrame(canvas, { timestamp: first.frame.timestamp, duration: first.frame.duration ?? undefined }) }]
  } } }
}
