import type {
  PgcMeta,
  VideoAiSummary,
  VideoRelationModel,
  VideoSeasonModel,
  VideoStaffMember,
  VideoStatsModel,
} from '@/types/app'

export type VideoDetailErrorKind = 'network' | 'cheese' | 'region' | 'vip'

export type VideoAiSummaryPanelStatus =
  | 'idle'
  | 'loading'
  | 'available'
  | 'empty'
  | 'unsupported'
  | 'error'

export interface VideoAiSummaryState {
  visible: boolean
  open: boolean
  status: VideoAiSummaryPanelStatus
  data: VideoAiSummary | null
  errorMessage: string | null
}

export interface VideoDetailViewModel {
  videoId: string
  bvid: string
  aid?: number | null
  title: string
  coverUrl: string
  authorId?: string | null
  authorName: string
  authorAvatar?: string | null
  plays: number
  danmakuCount?: number | null
  pubdate?: number | null
  durationLabel: string
  tone: string
  description: string
  partCountLabel: string
  multipart: boolean
  parts: Array<{ partId: string; label: string; durationLabel: string }>
  stats?: VideoStatsModel | null
  relation?: VideoRelationModel | null
  season?: VideoSeasonModel | null
  pgc?: PgcMeta | null
  staff?: VideoStaffMember[]
}

export interface FavoriteFolderOption {
  nodeId: string
  label: string
  depth: number
}
