/** miaoBBMusic Web Plugin SDK v1. All timestamps are seconds in content time. */
export interface AudioFrame { kind: 'audio'; timestamp: number; sampleRate: number; channels: number; frames: number; data: Float32Array; contentIdentity?: unknown }
export interface VideoPacket { kind: 'video'; timestamp: number; frame: VideoFrame }
export type MediaFrame = AudioFrame | VideoPacket
export interface PluginContext {
  id: string
  assets: Record<string, string>
  assetHashes: Record<string, string>
  configuration: Record<string, unknown>
  media?: { audio: { sampleRate: number; channels: number }; video: boolean; source?: Record<string, unknown> }
  call(method: string, payload?: Record<string, unknown>): Promise<any>
  storage: { get<T>(key: string): Promise<T | undefined>; put(key: string, value: unknown): Promise<void>; delete(key: string): Promise<void>; keys(): Promise<string[]>; close?(): Promise<void> }
  decodeAudio(source: Record<string, unknown>, frames: number, signal?: AbortSignal): AsyncGenerator<AudioFrame>
  publish(topic: string, value: unknown): void
}
export interface WebNode {
  process(inputs: MediaFrame[], parameters: Record<string, number>, signal?: AbortSignal): Promise<MediaFrame[]> | MediaFrame[]
  dispose?(): Promise<void> | void
}
export interface WebPlugin {
  createPlan?(context: PluginContext, selection: PluginSelection): Promise<PluginPlan> | PluginPlan
  createNode(id: string, context: PluginContext, configuration?: Record<string, unknown>): Promise<WebNode> | WebNode
  call?(method: string, payload: Record<string, unknown>, context: PluginContext): Promise<unknown>
  dispose?(): Promise<void> | void
}

export interface PlanPort { node: string; port: number }
export interface PlanOrder { stage?: number; before?: string[]; after?: string[] }
export interface PluginPlan {
  /** Local ids are namespaced by the host. Only this plugin and $host nodes are allowed. */
  nodes: { id: string; nodeId: string; host?: boolean; inheritParameters?: boolean; parameters?: Record<string, number>; configuration?: Record<string, unknown> }[]
  edges: { from: PlanPort; to: PlanPort }[]
  inputs: { kind: 'audio' | 'video'; to: PlanPort }[]
  outputs: { kind: 'audio' | 'video'; from: PlanPort }[]
  order?: PlanOrder
}
export interface PluginSelection { pluginId: string; nodeId: string; instanceId: string; parameters?: Record<string, number>; configuration?: Record<string, unknown> }
