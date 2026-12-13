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
export type DynamicItemKind = 'av' | 'draw' | 'forward' | 'word' | 'live' | 'pgc'

export interface DynamicImage {
  url: string
  width: number
  height: number
}

export interface DynamicLiveCard {
  roomId: number
  title: string
  coverUrl: string
  areaName: string
  liveStatus: number
  online: number
  watchedText: string
}

export interface DynamicPgcCard {
  epId: number | null
  seasonId: number | null
  title: string
  coverUrl: string
  badge: string
  playText: string
  durationText: string
}

export type DynamicArticleBlock =
  | { kind: 'heading'; text: string }
  | { kind: 'paragraph'; text: string }
  | { kind: 'quote'; text: string }
  | { kind: 'list'; ordered: boolean; items: string[] }
  | { kind: 'image'; url: string; width: number; height: number; caption: string | null }
  | { kind: 'code'; lang: string; content: string }
  | { kind: 'divider' }

export interface DynamicArticleDetail {
  id: string
  title: string
  authorMid: string
  authorName: string
  authorAvatarUrl: string
  pubTimeLabel: string
  blocks: DynamicArticleBlock[]
  commentIdStr: string | null
  commentType: number | null
  commentCount: number
  likeCount: number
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
  live?: DynamicLiveCard | null
  pgc?: DynamicPgcCard | null
  hasFullArticle?: boolean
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
  live?: DynamicLiveCard | null
  pgc?: DynamicPgcCard | null
  hasFullArticle?: boolean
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
