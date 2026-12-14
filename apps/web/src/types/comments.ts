export type CommentSort = 'hot' | 'time'

export interface CommentEmote {
  text: string
  url: string
  size?: 1 | 2
}

export type CommentEmoteMap = Record<string, CommentEmote>

export interface CommentModel {
  rpid: number
  root: number
  parent: number
  memberMid: string
  memberName: string
  memberAvatar: string
  memberLevel: number
  isUp: boolean
  isPinned: boolean
  message: string
  emotes: CommentEmoteMap
  pictures: string[]
  mentions?: Record<string, string>
  likeCount: number
  liked: boolean
  upLiked?: boolean
  replyCount: number
  ctime: number
  location: string | null
  repliesPreview: CommentModel[]
}

export interface CommentTargetInput {
  videoId?: string
  aid?: number
  oidStr?: string
  replyType?: number
}

export interface CommentsPageModel {
  aid: number
  oidStr?: string
  replyType?: number
  total: number
  next: number
  nextOffset: string | null
  isEnd: boolean
  pinned: CommentModel | null
  items: CommentModel[]
}

export interface CommentRepliesPageModel {
  aid: number
  oidStr?: string
  replyType?: number
  root: CommentModel | null
  items: CommentModel[]
  page: number
  pageSize: number
  total: number
  hasMore: boolean
}
