import { markRaw } from 'vue'
import { defineStore } from 'pinia'

export interface VideoTileMenuTarget {
  videoId: string
  bvid?: string | null
  aid?: number | null
  partId?: string | null
  title: string
  authorName: string
  authorId?: string | null
  coverUrl: string
  durationMs?: number
  moveLabel?: string | null
  onMove?: (() => void) | null
  copyLabel?: string | null
  onCopy?: (() => void) | null
  removeLabel?: string | null
  onRemove?: (() => void) | null
}

export interface TileMenuAnchorRect {
  top: number
  right: number
  bottom: number
  left: number
  width: number
  height: number
}

export interface ActiveTileMenu {
  target: VideoTileMenuTarget
  anchorRect: TileMenuAnchorRect
  anchorEl: HTMLElement | null
  openedAt: number
  openedByKeyboard: boolean
}

export interface TileMenuToast {
  id: number
  message: string
  needsLogin: boolean
  actionLabel?: string
  onAction?: (() => void) | null
  durationMs?: number
}

let toastSeq = 0

function snapshotRect(el: HTMLElement): TileMenuAnchorRect {
  const rect = el.getBoundingClientRect()
  return {
    top: rect.top,
    right: rect.right,
    bottom: rect.bottom,
    left: rect.left,
    width: rect.width,
    height: rect.height,
  }
}

export const useTileMenuStore = defineStore('tileMenu', {
  state: (): {
    active: ActiveTileMenu | null
    toast: TileMenuToast | null
  } => ({
    active: null,
    toast: null,
  }),
  getters: {
    isOpenFor: (state) => (videoId: string, anchorEl?: HTMLElement | null): boolean => {
      if (!state.active) return false
      if (anchorEl && state.active.anchorEl) {
        return state.active.anchorEl === anchorEl
      }
      return state.active.target.videoId === videoId
    },
  },
  actions: {
    open(
      target: VideoTileMenuTarget,
      anchorEl: HTMLElement,
      options?: { openedByKeyboard?: boolean },
    ) {
      if (this.active?.anchorEl === anchorEl && this.active.target.videoId === target.videoId) {
        this.close({ restoreFocus: Boolean(options?.openedByKeyboard) })
        return
      }
      this.active = {
        target: {
          ...target,
          onRemove: target.onRemove ? markRaw(target.onRemove) : null,
        },
        anchorRect: snapshotRect(anchorEl),
        anchorEl: markRaw(anchorEl),
        openedAt: Date.now(),
        openedByKeyboard: Boolean(options?.openedByKeyboard),
      }
    },
    close(options?: { restoreFocus?: boolean }) {
      const anchor = this.active?.anchorEl ?? null
      this.active = null
      if (options?.restoreFocus && anchor && anchor.isConnected) {
        anchor.focus({ preventScroll: true })
      }
    },
    showToast(
      message: string,
      options?: {
        needsLogin?: boolean
        actionLabel?: string
        onAction?: (() => void) | null
        durationMs?: number
      },
    ) {
      toastSeq += 1
      this.toast = {
        id: toastSeq,
        message,
        needsLogin: Boolean(options?.needsLogin),
        ...(options?.actionLabel ? { actionLabel: options.actionLabel } : {}),
        ...(options?.onAction ? { onAction: markRaw(options.onAction) } : {}),
        ...(typeof options?.durationMs === 'number' && options.durationMs > 0
          ? { durationMs: options.durationMs }
          : {}),
      }
    },
    clearToast(id?: number) {
      if (id === undefined || this.toast?.id === id) {
        this.toast = null
      }
    },
  },
})
