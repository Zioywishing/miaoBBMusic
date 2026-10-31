export interface ProcessingNodeSelection { pluginId: string; nodeId: string; instanceId?: string; parameters?: Record<string, number>; configuration?: Record<string, unknown> }
export interface ProcessingGraphEdge { from: { node: string; port: number }; to: { node: string; port: number } }
export interface NativePlayerSnapshot {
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
export interface NativePlayerOpen {
  videoId: string; partId: string; quality: number; audioQuality?: number
  positionMs?: number; autoplay?: boolean; nodes?: ProcessingNodeSelection[]; edges?: ProcessingGraphEdge[] | null
}
export interface NativePlayerMethods {
  'nativePlayer.open': { request: NativePlayerOpen; response: NativePlayerSnapshot & { selection?: { videoQuality: number; audioQuality: number; videoQualities: number[]; audioQualities: number[] } } }
  'nativePlayer.snapshot': { request: Record<string, never>; response: NativePlayerSnapshot }
  'nativePlayer.reportOutputFailure': { request: { error: string }; response: NativePlayerSnapshot }
  'nativePlayer.metrics': { request: Record<string, never>; response: { snapshot: NativePlayerSnapshot; process: { pid: number; uid?: number; available: boolean; cpuTimeUs?: number; maxRssKiB?: number; voluntarySwitches?: number; involuntarySwitches?: number }; tasks: { active: number; running: number } } }
  'nativePlayer.diagnostics': { request: { enabled: boolean }; response: NativePlayerSnapshot }
  'nativePlayer.play': { request: Record<string, never>; response: NativePlayerSnapshot }
  'nativePlayer.pause': { request: Record<string, never>; response: NativePlayerSnapshot }
  'nativePlayer.stop': { request: Record<string, never>; response: NativePlayerSnapshot }
  'nativePlayer.seek': { request: { positionMs: number }; response: NativePlayerSnapshot }
  'nativePlayer.volume': { request: { volume: number }; response: NativePlayerSnapshot }
  'nativePlayer.rate': { request: { rate: number }; response: NativePlayerSnapshot }
  'nativePlayer.setNodes': { request: { nodes: ProcessingNodeSelection[]; expectedRevision?: number }; response: NativePlayerSnapshot }
  'nativePlayer.setGraph': { request: { nodes: ProcessingNodeSelection[]; edges: ProcessingGraphEdge[]; expectedRevision?: number }; response: NativePlayerSnapshot }
  'nativePlayer.getGraph': { request: Record<string, never>; response: { nodes: ProcessingNodeSelection[]; edges?: ProcessingGraphEdge[] | null; graphRevision: number; source?: NativePlayerOpen | null } }
  'nativePlayer.attachVideo': { request: Record<string, never>; response: { attached: boolean } }
  'nativePlayer.visibility': { request: { visible: boolean }; response: NativePlayerSnapshot }
  'nativePlayer.fullscreen': { request: { fullscreen: boolean }; response: { fullscreen: boolean } }
  'nativePlayer.detachVideo': { request: Record<string, never>; response: { attached: boolean } }
  'nativePlayer.videoLayout': { request: { x: number; y: number; width: number; height: number; visible: boolean }; response: { attached: boolean } }
}
