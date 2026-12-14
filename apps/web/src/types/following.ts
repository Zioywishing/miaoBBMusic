import type { VideoCardModel } from '@/types/app'

export interface FollowingUp {
  mid: string
  name: string
  avatarId: string
  hasUpdate: boolean
}

export interface FollowingVideoItem extends VideoCardModel {
  dynamicId: string
  pubTs: number
  pubTimeLabel: string
}

export interface FollowingFeedPageModel {
  items: FollowingVideoItem[]
  offset: string
  hasMore: boolean
}

export interface FollowingLiveUser {
  mid: string
  name: string
  avatarId: string
  roomId: number
  title: string
}

export interface FollowingPortalModel {
  ups: FollowingUp[]
  liveUsers: FollowingLiveUser[]
}
