import type { MessageItem, MessageKind } from '@/types/messages'

export type MessagesTabStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

export interface ActiveDynamicDrawer {
  oidStr: string
  replyType: 11 | 17
  rpid: number | null
  rootRpid: number | null
  title: string
}

export interface MessageRowView {
  id: number
  kind: MessageKind
  actorMid: string | null
  actorName: string
  actorInitial: string
  actorAvatarUrl: string | null
  actionSummary: string
  title: string | null
  content: string
  sourceExcerpt: string | null
  timeLabel: string
  targetCoverUrl: string | null
  targetTitle: string
  clickable: boolean
  canInlineInteract: boolean
  liked: boolean
  likePending: boolean
  replied: boolean
  raw: MessageItem
}

export interface MessagesPageViewModel {
  loggedIn: boolean
  activeTab: MessageKind
  tabUnread: Record<MessageKind, boolean>
  status: MessagesTabStatus
  items: MessageRowView[]
  hasMore: boolean
  refreshing: boolean
  loadingMore: boolean
  errorMessage: string | null
  loadMoreError: string | null
  activeDynamicDrawer: ActiveDynamicDrawer | null
  feedbackNotice: string
  activeReplyId: number | null
  replyDraft: string
  replySubmitting: boolean
  replyError: string | null
}
