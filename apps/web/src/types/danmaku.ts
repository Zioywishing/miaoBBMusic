export interface DanmakuOverlayItem {
  id: string
  timeMs: number
  mode: number
  fontSize: number
  color: string
  text: string
  timestamp?: number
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
}

export interface DanmakuListModel {
  cid: number
  items: DanmakuOverlayItem[]
}

export const DEFAULT_DANMAKU_SETTINGS: Readonly<DanmakuSettings> = Object.freeze({
  enabled: true,
  opacity: 0.85,
  area: 0.5,
  fontSize: 20,
  speed: 1,
  blockTop: false,
  blockBottom: false,
  blockScroll: false,
})
