import type { VideoCardModel } from '@/types/app'
import type { CloudFavoriteFolder } from '@/types/cloudFavorites'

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

export type SpaceRelationTab = 'followings' | 'followers'

export interface SpaceRelationUser {
  mid: string
  name: string
  avatarId: string
  sign: string
  following: boolean
  mutual: boolean
  mtime: number
}

export interface SpaceRelationsPage {
  items: SpaceRelationUser[]
  page: number
  total: number
  hasMore: boolean
  privacyHidden: boolean
  limitedByPrivacy: boolean
}

export interface SpaceFavoriteFoldersPage {
  items: CloudFavoriteFolder[]
  page: number
  total: number
  hasMore: boolean
  privacyHidden: boolean
}

export interface RelationTag {
  tagId: number
  name: string
  count: number
  tip: string
  isSpecial: boolean
  isDefault: boolean
}

export interface SpaceVideoCollectionPage {
  mid: string
  items: VideoCardModel[]
  privacyHidden: boolean
}
