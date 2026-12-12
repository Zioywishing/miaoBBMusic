import type { VideoCardModel } from '@/types/app'

export interface CloudFavoriteFolder {
  id: number
  fid: number
  mid: string
  title: string
  coverId: string | null
  mediaCount: number
  attr: number
  isPrivate: boolean
  isDefault: boolean
  favState: boolean
}

export type CloudFavoriteFolderModel = CloudFavoriteFolder

export interface CloudFavoriteResourceItem extends VideoCardModel {
  invalid: boolean
  favTime?: number | null
}

export type CloudFavoriteVideoModel = CloudFavoriteResourceItem

export interface CloudFavoriteResourcesPageModel {
  folderId: number
  title: string
  coverId: string | null
  mediaCount: number
  items: CloudFavoriteResourceItem[]
  page: number
  pageSize: number
  hasMore: boolean
}

export interface CloudFavoriteDealResult {
  aid: number
  addedFolderIds: number[]
  removedFolderIds: number[]
  favorited: boolean
  prompt: boolean
}
