export type CommentSort = 'hot' | 'time'

export type CommentEmoteMap = Record<string, { text: string; url: string }>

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
  likeCount: number
  liked: boolean
  replyCount: number
  ctime: number
  location: string | null
  repliesPreview: CommentModel[]
}

export interface CommentsPageModel {
  aid: number
  total: number
  next: number
  nextOffset: string | null
  isEnd: boolean
  pinned: CommentModel | null
  items: CommentModel[]
}

export interface CommentRepliesPageModel {
  aid: number
  root: CommentModel | null
  items: CommentModel[]
  page: number
  pageSize: number
  total: number
  hasMore: boolean
}
