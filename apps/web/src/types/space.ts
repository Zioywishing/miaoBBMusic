import type { VideoCardModel } from '@/types/app'

export type SpaceVideoOrder = 'pubdate' | 'click' | 'stow'

export interface SpaceProfileModel {
  mid: string
  name: string
  avatarId: string
  sign: string
  level: number
  fans: number
  followingCount: number
  archiveCount: number
  likeNum: number
  topPhotoId: string | null
  following: boolean
}

export interface SpaceVideosPageModel {
  mid: string
  items: VideoCardModel[]
  page: number
  pageSize: number
  total: number
  hasMore: boolean
}
