export type LiveStreamKind = 'hls-fmp4' | 'hls-ts' | 'flv'

export interface LiveSubArea {
  id: number
  parentId: number
  name: string
  hot: boolean
}

export interface LiveParentArea {
  id: number
  name: string
  subAreas?: LiveSubArea[]
}

export interface LiveRoomSummary {
  roomId: number
  uid: string
  title: string
  uname: string
  avatarUrl: string
  coverUrl: string
  online: number
  areaName: string
  parentAreaName: string
  liveStatus: number
}

export interface LiveRoomsPage {
  items: LiveRoomSummary[]
  page: number
  hasMore: boolean
}

export interface LiveRoomDetail {
  roomId: number
  shortId: number
  uid: string
  title: string
  uname: string
  avatarUrl: string
  coverUrl: string
  keyframeUrl: string | null
  areaName: string
  online: number
  liveStatus: number
  description: string
  liveStartTs?: number | null
  following?: boolean | null
}

export interface LiveQualityOption {
  qn: number
  label: string
}

export interface LivePlayLine {
  index: number
  label: string
  sourceId: string
  streamUrl: string
  streamKind?: LiveStreamKind
  codec?: string
}

export interface LivePlayInfo {
  sourceId: string
  roomId: number
  currentQn: number
  acceptQn: LiveQualityOption[]
  streamKind: LiveStreamKind
  streamUrl: string
  lines?: LivePlayLine[]
}

export interface LiveDanmuHost {
  host: string
  port: number
  wssPort: number
  wsPort: number
}

export interface LiveDanmuInfo {
  roomId: number
  uid: number
  token: string
  buvid: string
  hosts: LiveDanmuHost[]
}

export interface LiveChatMessage {
  id: string
  kind: 'danmaku' | 'system' | 'superchat'
  uid: string
  uname: string
  text: string
  color: string
  timestamp: number
  isSelf?: boolean
  price?: number
}
