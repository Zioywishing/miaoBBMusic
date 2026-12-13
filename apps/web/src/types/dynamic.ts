import type {
  SpaceCollectionArchivesPage,
  SpaceCollectionKind,
  SpaceCollectionsPage,
  SpaceCollectionSummary,
  VideoCardModel,
} from '@/types/app'
import type { CommentEmoteMap } from '@/types/comments'
import type { FollowingFeedPageModel } from '@/types/following'

export type {
  SpaceCollectionArchivesPage,
  SpaceCollectionKind,
  SpaceCollectionsPage,
  SpaceCollectionSummary,
}

export type DynamicFeedType = 'all' | 'video' | 'draw'
export type DynamicItemKind = 'av' | 'draw' | 'forward' | 'word'

export interface DynamicImage {
  url: string
  width: number
  height: number
}

export interface DynamicOriginItem {
  deleted: boolean
  deletedReason: string | null
  id: string
  kind: DynamicItemKind
  authorMid: string
  authorName: string
  text: string
  emotes: CommentEmoteMap
  video: VideoCardModel | null
  images: DynamicImage[]
}

export interface DynamicFeedItem {
  id: string
  kind: DynamicItemKind
  authorMid: string
  authorName: string
  authorAvatarUrl: string
  pubTs: number
  pubTimeLabel: string
  text: string
  emotes: CommentEmoteMap
  title: string | null
  video: VideoCardModel | null
  images: DynamicImage[]
  forwardCount: number
  commentCount: number
  likeCount: number
  liked: boolean
  orig: DynamicOriginItem | null
  commentIdStr?: string | null
  commentType?: number | null
}

export interface DynamicFeedPage {
  items: DynamicFeedItem[]
  offset: string
  hasMore: boolean
}

export interface DynamicLikeResult {
  dynamicId: string
  liked: boolean
}

export interface RichFollowingFeedPageModel extends FollowingFeedPageModel {
  dynamics?: DynamicFeedItem[]
}
