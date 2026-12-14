export type MessageKind = 'reply' | 'at' | 'like' | 'system'
export type MessageTargetKind = 'video' | 'dynamic' | 'other'

export interface MessagesUnread {
  reply: number
  at: number
  like: number
  system: number
  total: number
}

export interface MessageTarget {
  kind: MessageTargetKind
  bvid: string | null
  aid: number | null
  oidStr?: string | null
  replyType?: number | null
  rpid: number | null
  rootRpid: number | null
  title: string
  coverUrl: string | null
  uri: string | null
  liked?: boolean
}

export interface MessageItem {
  id: number
  kind: MessageKind
  actorMid: string | null
  actorName: string
  actorAvatarUrl: string | null
  extraActorsCount: number
  title: string | null
  content: string
  sourceExcerpt: string | null
  time: number
  target: MessageTarget | null
}

export interface MessagesPage {
  items: MessageItem[]
  cursorId: number | null
  cursorTime: number | null
  hasMore: boolean
}

export function createEmptyMessagesUnread(): MessagesUnread {
  return { reply: 0, at: 0, like: 0, system: 0, total: 0 }
}
