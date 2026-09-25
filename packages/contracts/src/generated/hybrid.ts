/* eslint-disable */
// Generated contract surface. Do not edit by hand.

export type HostPlatform = 'browser' | 'desktop' | 'mobile'
export type AuthStatus = 'anonymous' | 'waiting' | 'authenticated' | 'expired'
export type JobStatus = 'queued' | 'running' | 'completed' | 'cancelled' | 'failed'
export type AudioMode = 'original' | 'instrumental' | 'vocal'

export interface UserDto {
  id: string
  name: string
  avatarResourceId: string
}

export interface AuthSnapshotDto {
  status: AuthStatus
  user: UserDto | null
}

export interface VideoSummaryDto {
  id: string
  bvid: string
  title: string
  creator: string
  durationMs: number
  playCount: number
  coverResourceId: string
  tone: string
}

export interface VideoPartDto {
  id: string
  title: string
  durationMs: number
}

export interface VideoDetailDto extends VideoSummaryDto {
  description: string
  parts: VideoPartDto[]
}

export interface SearchPageDto {
  items: VideoSummaryDto[]
  nextCursor: string
  total: number
}

export interface FavoriteNodeDto {
  id: string
  name: string
  children: FavoriteNodeDto[]
  videoIds: string[]
}

export interface FavoriteVideoDto {
  id: string
  bvid: string
  title: string
  creator: string
  durationMs: number
  coverResourceId: string
}

export interface ModelDto {
  id: string
  name: string
  version: string
  sizeBytes: number
  status: 'available' | 'installing' | 'verifying' | 'installed' | 'failed'
  progressPermille: number
  active: boolean
}

export interface SettingsDto {
  wifiOnly: boolean
  resumePlayback: boolean
  autoProfile: boolean
  followSystem: boolean
}

export interface TaskDto {
  id: string
  kind: 'model' | 'separation' | 'cache'
  status: JobStatus
  progressPermille: number
  phase: 'queued' | 'downloading' | 'verifying' | 'decoding' | 'separating' | 'buffering' | 'ready' | 'failed' | 'cancelled'
  playable: boolean
  errorCode?: string
}

export interface StorageUsageDto {
  mediaCacheBytes: number
  separationBytes: number
  modelBytes: number
  totalBytes: number
}

export interface InferenceRuntimeDto {
  deviceKind: 'gpu' | 'cpu'
  provider: string
  accelerated: boolean
  fallbackReason?: string
}

export interface PlayerSessionDto {
  id: string
  videoId: string
  partId: string
  title: string
  creator: string
  durationMs: number
  positionMs: number
  playing: boolean
  quality: number
  audioMode: AudioMode
  mediaUrl: string
  videoUrl: string
  audioUrl: string
}

export interface BootstrapSnapshotDto {
  platform: HostPlatform
  auth: AuthSnapshotDto
  favorites: FavoriteNodeDto
  models: ModelDto[]
  settings: SettingsDto
  tasks: TaskDto[]
  player: PlayerSessionDto | null
  revision: string
  storage: StorageUsageDto
  favoriteVideos: FavoriteVideoDto[]
  inferenceRuntime: InferenceRuntimeDto
}

export interface HybridErrorDto {
  code: string
  category: 'validation' | 'auth' | 'source' | 'storage' | 'media' | 'model' | 'resource' | 'internal'
  retryable: boolean
  userAction?: 'login' | 'retry' | 'free_space' | 'install_model' | 'restart'
  traceId: string
}

export interface HybridEventDto {
  eventId: string
  sequence: string
  topic: string
  payloadJson: string
}

export interface HybridRequestEnvelope {
  requestId: string
  method: string
  payloadJson: string
  protocolVersion: number
}

export interface HybridResponseEnvelope {
  requestId: string
  resultJson?: string
  error?: HybridErrorDto
  protocolVersion: number
}

export interface NativeMethodMap {
  'system.handshake': {
    request: { webBuildVersion: string; protocolMinVersion: number; protocolMaxVersion: number }
    response: { selectedProtocolVersion: number; platform: HostPlatform; capabilities: string[] }
  }
  'app.getBootstrapSnapshot': { request: Record<string, never>; response: BootstrapSnapshotDto }
  'auth.startQrLogin': { request: Record<string, never>; response: { qrResourceId: string; expiresAtMs: number } }
  'auth.pollQrLogin': { request: Record<string, never>; response: AuthSnapshotDto }
  'auth.logout': { request: Record<string, never>; response: AuthSnapshotDto }
  'search.videos': { request: { query: string; cursor: string }; response: SearchPageDto }
  'video.getDetail': { request: { videoId: string }; response: VideoDetailDto }
  'favorite.createFolder': { request: { name: string; parentId: string }; response: { nodeId: string; revision: string } }
  'favorite.addVideo': { request: { folderId: string; videoId: string }; response: { revision: string } }
  'favorite.removeVideo': { request: { folderId: string; videoId: string }; response: { revision: string } }
  'favorite.renameNode': { request: { nodeId: string; name: string }; response: { revision: string } }
  'favorite.deleteNode': { request: { nodeId: string }; response: { revision: string } }
  'player.createSession': { request: { videoId: string; partId: string }; response: PlayerSessionDto }
  'player.updatePlaybackState': { request: { positionMs: number; playing: boolean }; response: PlayerSessionDto }
  'player.changeQuality': { request: { quality: number }; response: PlayerSessionDto }
  'player.setAudioMode': { request: { audioMode: AudioMode }; response: PlayerSessionDto }
  'model.install': { request: { modelId: string }; response: { taskId: string } }
  'model.remove': { request: { modelId: string }; response: { removed: boolean } }
  'separation.start': { request: { videoId: string }; response: { taskId: string } }
  'separation.cancel': { request: { taskId: string }; response: { cancelled: boolean } }
  'settings.update': { request: Partial<SettingsDto>; response: SettingsDto }
  'cache.clear': { request: Record<string, never>; response: { clearedBytes: number } }
}

export type NativeMethod = keyof NativeMethodMap
export type RequestOf<M extends NativeMethod> = NativeMethodMap[M]['request']
export type ResponseOf<M extends NativeMethod> = NativeMethodMap[M]['response']
