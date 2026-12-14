import type { DanmakuSettings } from '@/types/danmaku'
import type { FeedCategory } from '@/types/feed'
import type { PlayMode } from '@/types/queue'

export type HostPlatform = 'browser' | 'desktop' | 'mobile'
export type AuthStatus = 'anonymous' | 'waiting' | 'authenticated' | 'expired'
export type JobStatus = 'queued' | 'running' | 'completed' | 'cancelled' | 'failed'
export type ThemeMode = 'system' | 'light' | 'dark'
export type MobileNavPosition = 'auto' | 'bottom' | 'top'
export type PracticeStudioTab = 'plugins' | 'loop' | 'lyrics' | 'sleep'
export type PreferredVideoQuality = 'auto' | '2160p' | '1080p60' | '1080p' | '720p' | '480p'
export type PreferredAudioQuality = 'auto' | 'flac' | 'high' | 'standard'
export type SearchTab = 'video' | 'bangumi' | 'ft' | 'live' | 'user'
export type SearchPgcType = 'media_bangumi' | 'media_ft'
export type SearchOrder = 'totalrank' | 'click' | 'pubdate' | 'dm' | 'stow'
export type SearchPubtimeRange = 'all' | '1d' | '7d' | '180d'
export type SearchUserOrder = 'default' | 'fans' | 'level'
export type SearchUserType = 0 | 1 | 2 | 3
export type SearchVideoOrder = SearchOrder
export type SearchDuration = 0 | 1 | 2 | 3 | 4
export type SearchVideoDuration = SearchDuration
export type SearchTid = 0 | 1 | 4 | 36 | 188 | 3 | 160 | 211 | 181 | 177 | 119 | 129 | 234 | 223

export interface SearchVideoTidOption {
  readonly id: SearchTid
  readonly label: string
}

export const SEARCH_VIDEO_TIDS: readonly SearchVideoTidOption[] = Object.freeze([
  { id: 0, label: '全部' },
  { id: 1, label: '动画' },
  { id: 4, label: '游戏' },
  { id: 36, label: '知识' },
  { id: 188, label: '科技' },
  { id: 3, label: '音乐' },
  { id: 160, label: '生活' },
  { id: 211, label: '美食' },
  { id: 181, label: '影视' },
  { id: 177, label: '纪录片' },
  { id: 119, label: '鬼畜' },
  { id: 129, label: '舞蹈' },
  { id: 234, label: '运动' },
  { id: 223, label: '汽车' },
])



export interface AppUser {
  userId: string
  displayName: string
  avatarId: string
}

export interface AuthState {
  status: AuthStatus
  user: AppUser | null
}

export interface VideoStatsModel {
  view: number
  like: number
  coin: number
  favorite: number
  reply: number
  danmaku: number
  share: number
}

export interface VideoRelationModel {
  liked: boolean
  coined: number
  favorited: boolean
  following: boolean
}

export type VideoInteractAction = 'like' | 'unlike' | 'coin' | 'triple' | 'follow' | 'unfollow'

export interface VideoInteractInput {
  videoId?: string
  action: VideoInteractAction
  multiply?: number
  selectLike?: boolean
  targetMid?: string
}

export interface VideoInteractResult {
  action: string
  liked: boolean | null
  coined: number | null
  favorited: boolean | null
  following: boolean | null
  message: string | null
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
  aid?: number | null
  authorId?: string | null
  authorAvatar?: string | null
  danmakuCount?: number | null
  pubdate?: number | null
  rcmdReason?: string | null
  editorialNote?: string | null
}

export interface VideoPartModel {
  partId: string
  label: string
  durationMs: number
}

export interface VideoSeasonEpisode {
  epId: number
  aid: number
  videoId: string
  partId: string
  title: string
  durationMs: number
  coverId: string
  badge?: string | null
  isPgc?: boolean
}

export interface VideoSeasonSection {
  sectionId: number
  title: string
  episodes: VideoSeasonEpisode[]
}

export interface VideoSeason {
  seasonId: number
  title: string
  coverId: string | null
  epCount: number
  sections: VideoSeasonSection[]
}

export type VideoSeasonEpisodeModel = VideoSeasonEpisode
export type VideoSeasonSectionModel = VideoSeasonSection
export type VideoSeasonModel = VideoSeason

export interface PgcMeta {
  seasonId: number
  epId: number
  mediaId: number
  seasonType: number
  seasonTitle: string
  epTitle: string
  badge: string | null
  publishStatus: string
  ratingScore: string | null
  following: boolean
  isPreview: boolean
  canInteract: boolean
  lastEpId?: number | null
  lastTimeMs?: number | null
  lastFinished?: boolean
  followStatus?: 1 | 2 | 3 | null
  seasons?: PgcSeasonRef[]
}

export interface PgcSeasonRef {
  seasonId: number
  seasonTitle: string
  badge: string
  coverUrl: string
}

export interface VideoStaffMember {
  mid: string
  title: string
  name: string
  avatarUrl: string
  follower: number
}

export interface VideoDetailModel extends VideoCardModel {
  description: string
  parts: VideoPartModel[]
  stats?: VideoStatsModel | null
  relation?: VideoRelationModel | null
  season?: VideoSeason | null
  pgc?: PgcMeta | null
  staff?: VideoStaffMember[]
}

export type VideoSummary = VideoCardModel
export type VideoDetail = VideoDetailModel

export interface SearchResultModel {
  videos: VideoCardModel[]
  nextCursor: string
  total: number
}

export interface SearchUserItem {
  mid: string
  name: string
  avatarId: string
  sign: string
  fans: number
  videos: number
  level: number
  officialDesc: string | null
  isLive: boolean
  isFollowing: boolean
}

export type SearchUserModel = SearchUserItem

export interface SearchUsersPageModel {
  items: SearchUserItem[]
  page: number
  total: number
  nextCursor: string
  hasMore: boolean
}

export interface SearchPgcItem {
  seasonId: number
  mediaId: number
  title: string
  orgTitle: string
  coverId: string
  seasonType: number
  seasonTypeName: string
  areas: string
  styles: string[]
  pubtime: number
  indexShow: string
  epCount: number
  score: string | null
  scoreUsers: number
  desc: string
  badge: string | null
}

export interface SearchPgcPage {
  searchType: SearchPgcType
  items: SearchPgcItem[]
  page: number
  total: number
  hasMore: boolean
}

export interface SearchLiveRoomItem {
  roomId: number
  uid: string
  title: string
  uname: string
  avatarUrl: string
  coverUrl: string
  online: number
  cateName: string
  liveStatus: number
}

export interface SearchLiveRoomsPage {
  items: SearchLiveRoomItem[]
  page: number
  total: number
  hasMore: boolean
}

export type ResolvedShortLinkKind = 'video' | 'pgc' | 'live' | 'space' | 'unsupported'

export interface ResolvedShortLink {
  resolvedUrl: string
  targetKind: ResolvedShortLinkKind
  videoId?: string | null
  epId?: number | null
  seasonId?: number | null
  roomId?: number | null
  mid?: string | null
  page?: number | null
  startSeconds?: number | null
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

export type FeatureSwitchKey =
  | 'showHomeCategories'
  | 'showSearchDiscovery'
  | 'showDanmaku'
  | 'showSubtitles'
  | 'autoPlayNext'
  | 'enableMiniPlayer'
  | 'showComments'
  | 'showRelated'
  | 'showCommentBadges'
  | 'showResumePrompt'
  | 'showFollowingNav'
  | 'showRankingNav'
  | 'restoreQueueOnLaunch'
  | 'showVideoChapters'
  | 'showMessagesNav'
  | 'showLiveNav'
  | 'showDownloadsNav'
  | 'syncCloudHistory'
  | 'enablePlayerGestures'

export interface AppSettings {
  resumePlayback: boolean
  followSystem: boolean
  themeMode: ThemeMode
  autoNext: boolean
  autoPlayNext: boolean
  playMode: PlayMode
  danmaku: DanmakuSettings
  subtitleEnabled: boolean
  showSubtitles: boolean
  subtitlePreferredLan: string
  showHomeCategories: boolean
  showSearchDiscovery: boolean
  showDanmaku: boolean
  enableMiniPlayer: boolean
  showComments: boolean
  showRelated: boolean
  showCommentBadges: boolean
  showResumePrompt: boolean
  showFollowingNav: boolean
  showRankingNav: boolean
  lastFeedCategory: FeedCategory
  mobileNavPosition: MobileNavPosition
  preferredVideoQuality: PreferredVideoQuality
  preferredAudioQuality: PreferredAudioQuality
  preferredLiveQuality: number
  restoreQueueOnLaunch: boolean
  showVideoChapters: boolean
  showMessagesNav: boolean
  showLiveNav: boolean
  showDownloadsNav: boolean
  syncCloudHistory: boolean
  enablePlayerGestures?: boolean
}

export type SettingsState = AppSettings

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
  rate?: number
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
  payload?: unknown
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

export interface MediaPlayerExposed {
  togglePlayback: () => void
  playNext: () => void
  playPrev: () => void
  selectPart: (partId: string) => void | Promise<void>
  selectQueueItem: (index: number) => void
  toggleDanmaku: () => void
  toggleSubtitles: () => void
  toggleAudioFocus: () => void
  selectSleepPreset: (preset: 0 | 15 | 30 | 45 | 60 | 'end-of-track' | 'end-of-queue') => void
  toggleMiniMode?: () => Promise<void>
  startSimilarRadio?: () => void | Promise<void>
  stopSimilarRadio?: () => void
  moveQueueItem?: (fromIndex: number, toIndex: number) => void
  setNodes?: (nodes: AudioNodeSelection[]) => Promise<void>
  getActiveNodes?: () => AudioNodeSelection[]
}

export interface AudioNodeSelection {
  pluginId: string
  nodeId: string
  instanceId?: string
  parameters?: Record<string, number>
  configuration?: Record<string, unknown>
}

export interface AudioSceneNode {
  pluginId: string
  nodeId: string
  parameters?: Record<string, number>
  configuration?: Record<string, unknown>
}

export interface AudioScene {
  id: string
  name: string
  createdAt: number
  updatedAt: number
  nodes: AudioSceneNode[]
}

export interface AudioSceneSaveInput {
  id?: string
  name: string
  nodes: AudioSceneNode[]
}

export interface DiagnosticPluginEntry {
  name: string
  version: string
  enabled: boolean
}

export interface DiagnosticsCounts {
  folders: number
  favoriteVideos: number
  watchHistory: number
  bookmarks: number
  audioScenes: number
  localLyrics: number
}

export interface DiagnosticsSummary {
  appName: string
  appVersion: string
  platform: string
  storageBytes: number
  counts: DiagnosticsCounts
  plugins: DiagnosticPluginEntry[]
}

export interface VideoShotData {
  available: boolean
  imgXLen: number
  imgYLen: number
  imgXSize: number
  imgYSize: number
  images: string[]
  index: number[]
}

export interface VideoTag {
  tagId: number
  tagName: string
}

export type SpaceCollectionKind = 'season' | 'series'

export interface SpaceCollectionSummary {
  kind: SpaceCollectionKind
  id: number
  mid: string
  title: string
  coverUrl: string
  coverId: string
  description: string
  total: number
  updatedAt: number
}

export interface SpaceCollectionsPage {
  items: SpaceCollectionSummary[]
  page: number
  pageSize: number
  total: number
  hasMore: boolean
}

export interface SpaceCollectionArchivesPage {
  kind: SpaceCollectionKind
  id: number
  title: string
  items: VideoCardModel[]
  page: number
  pageSize: number
  total: number
  hasMore: boolean
}

export type VideoAiSummaryStatus = 'available' | 'empty' | 'unsupported'

export interface AiSummaryPartOutline {
  timestamp: number
  content: string
}

export interface AiSummaryOutline {
  title: string
  timestamp: number
  partOutline: AiSummaryPartOutline[]
}

export interface VideoAiSummary {
  status: VideoAiSummaryStatus
  summary: string
  outline: AiSummaryOutline[]
}
