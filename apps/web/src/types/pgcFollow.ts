export type PgcFollowType = 1 | 2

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
}

export interface PgcFollowPage {
  followType: PgcFollowType
  items: PgcFollowItem[]
  page: number
  pageSize: number
  total: number
  hasMore: boolean
}
