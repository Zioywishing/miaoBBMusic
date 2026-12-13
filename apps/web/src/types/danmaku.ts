export type DanmakuMode = 1 | 4 | 5

export interface DanmakuOverlayItem {
  id: string
  timeMs: number
  mode: number
  fontSize: number
  color: string
  text: string
  timestamp?: number
  isSelf?: boolean
}

export interface DanmakuSettings {
  enabled: boolean
  opacity: number
  area: number
  fontSize: number
  speed: number
  blockTop: boolean
  blockBottom: boolean
  blockScroll: boolean
  preventOverlap?: boolean
}

export interface DanmakuListModel {
  cid: number
  items: DanmakuOverlayItem[]
}

export interface DanmakuSendInput {
  cid?: number | string
  partId?: string
  videoId?: string
  bvid?: string
  text: string
  timeMs: number
  color?: string | number
  mode?: DanmakuMode
  fontSize?: number
}

export interface DanmakuSendResult {
  cid: number
  dmid: string
  item: DanmakuOverlayItem
}

export const DEFAULT_DANMAKU_SETTINGS: Readonly<Required<DanmakuSettings>> = Object.freeze({
  enabled: false,
  opacity: 0.85,
  area: 0.5,
  fontSize: 20,
  speed: 1,
  blockTop: false,
  blockBottom: false,
  blockScroll: false,
  preventOverlap: true,
})
