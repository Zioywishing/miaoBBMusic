export type HostPlatform = 'browser' | 'desktop' | 'mobile'
export type AuthStatus = 'anonymous' | 'waiting' | 'authenticated' | 'expired'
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

export interface AppSettings {
  resumePlayback: boolean
  followSystem: boolean
}

export interface StorageUsage {
  mediaCacheBytes: number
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
}

export interface AppSnapshot {
  platform: HostPlatform
  authStatus: AuthStatus
  user: AppUser | null
  favoriteTree: FavoriteTreeNode
  favoriteVideos: FavoriteVideoModel[]
  settings: AppSettings
  player: PlayerSession | null
  revision: string
  storage: StorageUsage
}

export interface AppEvent {
  topic: string
  sequence: string
}

export class AppError extends Error {
  readonly code: string
  readonly canRetry: boolean

  constructor(code: string, canRetry: boolean, message?: string) {
    super(message ?? code)
    this.name = 'AppError'
    this.code = code
    this.canRetry = canRetry
  }
}
