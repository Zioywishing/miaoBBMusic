import type { VideoCardModel } from '@/types/app'

export type CloudFavoriteOwnership = 'created' | 'collected'
export type CloudFavoriteSortOrder = 'mtime' | 'view' | 'pubtime'

export interface CloudFavoriteFolder {
  id: number
  fid: number
  mid: string
  title: string
  intro?: string | null
  coverId: string | null
  mediaCount: number
  attr: number
  isPrivate: boolean
  isDefault: boolean
  favState: boolean
  ownership?: CloudFavoriteOwnership
  ownerName?: string | null
}

export interface CloudFavoriteCreateInput {
  title: string
  intro?: string
  isPrivate?: boolean
}

export interface CloudFavoriteEditInput {
  folderId: number
  title: string
  intro?: string
  isPrivate?: boolean
  ownership?: CloudFavoriteOwnership
  isDefault?: boolean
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
  intro?: string | null
  coverId: string | null
  mediaCount: number
  isSubscribed?: boolean
  items: CloudFavoriteResourceItem[]
  page: number
  pageSize: number
  hasMore: boolean
}

export interface CloudFavoriteMoveCopyInput {
  srcFolderId: number
  targetFolderId: number
  aids: number[]
}

export interface CloudFavoriteDealResult {
  aid: number
  addedFolderIds: number[]
  removedFolderIds: number[]
  favorited: boolean
  prompt: boolean
}
