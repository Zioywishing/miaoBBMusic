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
