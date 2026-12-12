export interface ProcessingNodeSelection { pluginId: string; nodeId: string; instanceId?: string; parameters?: Record<string, number>; configuration?: Record<string, unknown> }
export interface ProcessingGraphEdge { from: { node: string; port: number }; to: { node: string; port: number } }
export type AudioEffectsPreset = 'flat' | 'vocal' | 'live' | 'pop' | 'rock' | 'bass' | 'edm' | 'custom'
export interface AudioEffectsConfig {
  enabled: boolean
  preset: AudioEffectsPreset
  bands: number[] // 10 bands in dB [-12, +12]: [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] Hz
  bassBoost: number // 0..100
  stereoWidth: number // 0..200 (100 = normal, 0 = mono, 200 = wide)
  reverb: number // 0..100 (synthetic studio reverb wet mix)
}
export interface WebPlayerSnapshot {
  contentIdentity?: unknown
  epoch: number
  outputGeneration?: number
  graphRevision?: number
  graphState?: string
  parameterEffectiveFromMs?: number | null
  state: 'idle' | 'preparing' | 'playing' | 'paused' | 'buffering' | 'seeking' | 'ended' | 'error'
  desired: 'playing' | 'paused'
  positionMs: number
  durationMs: number
  volume: number
  rate: number
  error?: string | null
  renderedFrames: number
  droppedFrames: number
  audioFramesSubmitted: number
  backend: string
  diagnostics?: Record<string, unknown> | null
  bufferingCount?: number
  waitingReasons?: string[]
  /** [audio, video] final contiguous ranges in content microseconds. */
  readyRanges?: [[number, number], [number, number]]
  waitReason?: string | null
  videoWidth?: number
  videoHeight?: number
  nodes?: ProcessingNodeSelection[]
  edges?: ProcessingGraphEdge[] | null
}
export interface WebPlayerOpen {
  videoId: string; partId: string; quality: number; audioQuality?: number
  positionMs?: number; autoplay?: boolean; nodes?: ProcessingNodeSelection[]; edges?: ProcessingGraphEdge[] | null
}
export interface WebPlayerMethods {
  'player.open': { request: WebPlayerOpen; response: WebPlayerSnapshot & { selection?: { videoQuality: number; audioQuality: number; videoQualities: number[]; audioQualities: number[] } } }
  'player.snapshot': { request: Record<string, never>; response: WebPlayerSnapshot }
  'player.reportOutputFailure': { request: { error: string }; response: WebPlayerSnapshot }
  'player.metrics': { request: Record<string, never>; response: { snapshot: WebPlayerSnapshot; process: { pid: number; uid?: number; available: boolean; cpuTimeUs?: number; maxRssKiB?: number; voluntarySwitches?: number; involuntarySwitches?: number }; tasks: { active: number; running: number } } }
  'player.diagnostics': { request: { enabled: boolean }; response: WebPlayerSnapshot }
  'player.play': { request: Record<string, never>; response: WebPlayerSnapshot }
  'player.pause': { request: Record<string, never>; response: WebPlayerSnapshot }
  'player.stop': { request: Record<string, never>; response: WebPlayerSnapshot }
  'player.seek': { request: { positionMs: number }; response: WebPlayerSnapshot }
  'player.volume': { request: { volume: number }; response: WebPlayerSnapshot }
  'player.rate': { request: { rate: number }; response: WebPlayerSnapshot }
  'player.audioEffects': { request: Partial<AudioEffectsConfig>; response: AudioEffectsConfig }
  'player.setNodes': { request: { nodes: ProcessingNodeSelection[]; expectedRevision?: number }; response: WebPlayerSnapshot }
  'player.setGraph': { request: { nodes: ProcessingNodeSelection[]; edges: ProcessingGraphEdge[]; expectedRevision?: number }; response: WebPlayerSnapshot }
  'player.getGraph': { request: Record<string, never>; response: { nodes: ProcessingNodeSelection[]; edges?: ProcessingGraphEdge[] | null; graphRevision: number; source?: WebPlayerOpen | null; resolvedGraph?: { nodes: ProcessingNodeSelection[]; edges: ProcessingGraphEdge[] } } }
  'player.attachVideo': { request: Record<string, never>; response: { attached: boolean } }
  'player.visibility': { request: { visible: boolean }; response: WebPlayerSnapshot }
  'player.fullscreen': { request: { fullscreen: boolean; restore?: boolean }; response: { fullscreen: boolean; locked?: boolean } }
  'player.detachVideo': { request: Record<string, never>; response: { attached: boolean } }
  'player.videoLayout': { request: { x: number; y: number; width: number; height: number; visible: boolean }; response: { attached: boolean } }
}
