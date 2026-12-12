import type { SpaceVideoOrder } from '@/types/space'

export interface SpaceProfileView {
  mid: string
  name: string
  avatarUrl: string
  topPhotoUrl: string | null
  sign: string
  level: number
  fansLabel: string
  followingCountLabel: string
  archiveCountLabel: string
  likeNumLabel: string
  following: boolean
}

export interface SpaceVideoView {
  videoId: string
  title: string
  authorName: string
  authorId?: string
  coverUrl: string
  durationLabel: string
  playCountLabel: string
  danmakuLabel?: string
}

export interface SpacePageViewModel {
  mid: string
  profileStatus: 'loading' | 'ready' | 'error'
  profile: SpaceProfileView | null
  profileError: string | null
  followPending: boolean
  followMessage: string
  followRequiresLogin: boolean
  order: SpaceVideoOrder
  keyword: string
  videosStatus: 'loading' | 'ready' | 'empty' | 'error'
  videos: SpaceVideoView[]
  total: number
  hasMore: boolean
  loadingMore: boolean
  videosError: string | null
  videosRequireLogin: boolean
}
