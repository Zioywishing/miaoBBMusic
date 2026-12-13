import { defineStore } from 'pinia'
import type {
  BlockedKeywordRule,
  BlockedUpRule,
  CompiledBlocklist,
  ContentBlocklist,
} from '@/types/blocklist'
import { compileBlocklist, matchesCompiledText } from '@/utils/blocklist'

export interface BlockableVideoLike {
  title?: string | null
  authorId?: string | null
  authorName?: string | null
}

export interface BlockableCommentLike {
  message?: string | null
  memberMid?: string | null
  mid?: string | null
}

export interface BlockableDanmakuLike {
  text?: string | null
  isSelf?: boolean
}

export const useBlocklistStore = defineStore('blocklist', {
  state: (): {
    keywords: BlockedKeywordRule[]
    ups: BlockedUpRule[]
    loaded: boolean
  } => ({
    keywords: [],
    ups: [],
    loaded: false,
  }),
  getters: {
    compiled: (state): CompiledBlocklist =>
      compileBlocklist({ keywords: state.keywords, ups: state.ups }),
    totalRules: (state): number => state.keywords.length + state.ups.length,
    isUpBlocked() {
      return (mid?: string | null): boolean => {
        const normalized = typeof mid === 'string' ? mid.trim() : ''
        if (!normalized) return false
        return this.compiled.upMidSet.has(normalized)
      }
    },
    isTextBlocked() {
      return (text?: string | null): boolean => {
        if (!text) return false
        return matchesCompiledText(this.compiled, text)
      }
    },
    isVideoBlocked() {
      return (video: BlockableVideoLike | null | undefined): boolean => {
        if (!video) return false
        const mid = typeof video.authorId === 'string' ? video.authorId.trim() : ''
        if (mid && this.compiled.upMidSet.has(mid)) return true
        if (video.title && matchesCompiledText(this.compiled, video.title)) return true
        return false
      }
    },
    isCommentBlocked() {
      return (comment: BlockableCommentLike | null | undefined): boolean => {
        if (!comment) return false
        const mid = (comment.memberMid ?? comment.mid ?? '').trim()
        if (mid && this.compiled.upMidSet.has(mid)) return true
        if (comment.message && matchesCompiledText(this.compiled, comment.message)) return true
        return false
      }
    },
    isDanmakuBlocked() {
      return (item: BlockableDanmakuLike | null | undefined): boolean => {
        if (!item || item.isSelf) return false
        if (item.text && matchesCompiledText(this.compiled, item.text)) return true
        return false
      }
    },
  },
  actions: {
    hydrate(blocklist: ContentBlocklist) {
      this.keywords = [...(blocklist.keywords ?? [])]
      this.ups = [...(blocklist.ups ?? [])]
      this.loaded = true
    },
    replace(blocklist: ContentBlocklist) {
      this.hydrate(blocklist)
    },
    reset() {
      this.keywords = []
      this.ups = []
      this.loaded = false
    },
  },
})
