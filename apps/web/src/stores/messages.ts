import { defineStore } from 'pinia'
import {
  createEmptyMessagesUnread,
  type MessageKind,
  type MessagesUnread,
} from '@/types/messages'

function clampCount(value: unknown): number {
  if (typeof value !== 'number' || !Number.isFinite(value) || value < 0) return 0
  return Math.floor(value)
}

export const useMessagesStore = defineStore('messages', {
  state: (): {
    unread: MessagesUnread
    lastFetchedAt: number
  } => ({
    unread: createEmptyMessagesUnread(),
    lastFetchedAt: 0,
  }),
  getters: {
    totalUnread: (state): number => state.unread.total,
    hasUnread: (state): boolean => state.unread.total > 0,
  },
  actions: {
    setUnread(unread: Partial<MessagesUnread>, fetchedAt = Date.now()) {
      const reply = clampCount(unread.reply)
      const at = clampCount(unread.at)
      const like = clampCount(unread.like)
      const system = clampCount(unread.system)
      const computedSum = reply + at + like + system
      const total = typeof unread.total === 'number' && Number.isFinite(unread.total) && unread.total >= 0
        ? Math.max(Math.floor(unread.total), computedSum)
        : computedSum
      this.unread = { reply, at, like, system, total }
      this.lastFetchedAt = fetchedAt
    },
    clearUnread(kind?: MessageKind) {
      if (!kind) {
        this.unread = createEmptyMessagesUnread()
        return
      }
      const next: MessagesUnread = {
        ...this.unread,
        [kind]: 0,
      }
      next.total = next.reply + next.at + next.like + next.system
      this.unread = next
    },
    reset() {
      this.unread = createEmptyMessagesUnread()
      this.lastFetchedAt = 0
    },
  },
})
