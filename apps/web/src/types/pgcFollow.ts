export type PgcFollowType = 1 | 2
export type PgcFollowStatus = 1 | 2 | 3
export type PgcFollowStatusFilter = 0 | 1 | 2 | 3

export interface PgcFollowItem {
  seasonId: number
  mediaId: number
  title: string
  coverId: string
  seasonType: number
  seasonTypeName: string
  areas: string[]
  badge: string | null
  isFinish: boolean
  totalCount: number
  indexShow: string
  progress: string
  firstEpId: number | null
  followStatus?: PgcFollowStatusFilter
}

export interface PgcFollowPage {
  followType: PgcFollowType
  followStatus?: PgcFollowStatusFilter
  items: PgcFollowItem[]
  page: number
  pageSize: number
  total: number
  hasMore: boolean
}

export type PgcTimelineType = 1 | 4

export interface PgcTimelineEpisode {
  seasonId: number
  epId: number
  title: string
  coverUrl: string
  pubTime: string
  pubTs: number
  pubIndex: string
  published: boolean
  delayed: boolean
  delayIndex: string
  delayReason: string
  follows: string
}

export interface PgcTimelineDay {
  date: string
  dateTs: number
  dayOfWeek: number
  isToday: boolean
  episodes: PgcTimelineEpisode[]
}

export interface PgcTimelineResult {
  timelineType: PgcTimelineType
  days: PgcTimelineDay[]
}
