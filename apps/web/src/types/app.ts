export type HostPlatform = 'browser' | 'desktop' | 'mobile'
export type AuthStatus = 'anonymous' | 'waiting' | 'authenticated' | 'expired'
export type AudioMode = 'original' | 'instrumental' | 'vocal'
export type JobStatus = 'queued' | 'running' | 'completed' | 'cancelled' | 'failed'

export interface AppUser {
  userId: string
  displayName: string
  avatarId: string
}

export interface AuthState {
  status: AuthStatus
  user: AppUser | null
}

export interface VideoCardModel {
  videoId: string
  bvid: string
  title: string
  authorName: string
  durationMs: number
  plays: number
  coverId: string
  tone: string
}

export interface VideoPartModel {
  partId: string
  label: string
  durationMs: number
}

export interface VideoDetailModel extends VideoCardModel {
  description: string
  parts: VideoPartModel[]
}

export interface SearchResultModel {
  videos: VideoCardModel[]
  nextCursor: string
  total: number
}

export interface FavoriteTreeNode {
  nodeId: string
  label: string
  nodes: FavoriteTreeNode[]
  videoIds: string[]
}

export interface FavoriteVideoModel {
  videoId: string
  bvid: string
  title: string
  authorName: string
  durationMs: number
  coverId: string
}

export interface ModelItem {
  modelId: string
  label: string
  version: string
  sizeBytes: number
  status: 'available' | 'installing' | 'verifying' | 'installed' | 'failed'
  progress: number
  active: boolean
}

export interface InferenceRuntime {
  deviceKind: 'gpu' | 'cpu'
  provider: string
  accelerated: boolean
  fallbackReason?: string
}

export interface AppSettings {
  wifiOnly: boolean
  resumePlayback: boolean
  autoProfile: boolean
  followSystem: boolean
}

export interface AppTask {
  taskId: string
  kind: 'model' | 'separation' | 'cache'
  status: JobStatus
  progress: number
  phase: 'queued' | 'downloading' | 'verifying' | 'decoding' | 'separating' | 'buffering' | 'ready' | 'failed' | 'cancelled'
  playable: boolean
  errorCode?: string
}

export interface StorageUsage {
  mediaCacheBytes: number
  separationBytes: number
  modelBytes: number
  totalBytes: number
}

export interface PlayerSession {
  sessionId: string
  videoId: string
  partId: string
  title: string
  authorName: string
  durationMs: number
  positionMs: number
  playing: boolean
  quality: number
  audioMode: AudioMode
  mediaUrl: string
  videoUrl: string
  audioUrl: string
}

export interface AppSnapshot {
  platform: HostPlatform
  authStatus: AuthStatus
  user: AppUser | null
  favoriteTree: FavoriteTreeNode
  favoriteVideos: FavoriteVideoModel[]
  models: ModelItem[]
  settings: AppSettings
  tasks: AppTask[]
  player: PlayerSession | null
  revision: string
  storage: StorageUsage
  inferenceRuntime: InferenceRuntime
}

export interface AppEvent {
  topic: string
  sequence: string
}

export class AppError extends Error {
  readonly code: string
  readonly canRetry: boolean

  constructor(code: string, canRetry: boolean) {
    super(code)
    this.name = 'AppError'
    this.code = code
    this.canRetry = canRetry
  }
}
