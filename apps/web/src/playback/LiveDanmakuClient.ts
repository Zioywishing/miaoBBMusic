import { unzlibSync } from 'fflate'
import type { LiveChatMessage, LiveDanmuInfo } from '@/types/live'

export type LiveDanmakuStatus = 'disconnected' | 'connecting' | 'connected' | 'error'

export const LIVE_WS_OP_HEARTBEAT = 2
export const LIVE_WS_OP_HEARTBEAT_REPLY = 3
export const LIVE_WS_OP_NOTIFICATION = 5
export const LIVE_WS_OP_AUTH = 7
export const LIVE_WS_OP_AUTH_REPLY = 8

export type DecodedLivePacket =
  | { op: 3; popularity: number }
  | { op: 5; payload: unknown }
  | { op: 8 }

export type ParsedLiveEvent =
  | { type: 'danmaku'; message: LiveChatMessage }
  | { type: 'online'; count: number }

export interface LiveDanmakuClientOptions {
  onMessage?: (message: LiveChatMessage) => void
  onOnlineChange?: (count: number) => void
  onStatusChange?: (status: LiveDanmakuStatus) => void
  webSocketCtor?: typeof WebSocket
  heartbeatIntervalMs?: number
}

const HEADER_LENGTH = 16
const MAX_DECODE_DEPTH = 4
const MAX_RECONNECT_ATTEMPTS = 5
const DEFAULT_HEARTBEAT_MS = 30_000

const textEncoder = new TextEncoder()
const textDecoder = new TextDecoder('utf-8')
let chatMsgSeq = 0

export function encodeLivePacket(
  op: number,
  body: Uint8Array | string = '',
  protoVer = 1,
  seq = 1,
): Uint8Array {
  const payload = typeof body === 'string' ? textEncoder.encode(body) : body
  const packetLen = HEADER_LENGTH + payload.byteLength
  const out = new Uint8Array(packetLen)
  const view = new DataView(out.buffer, out.byteOffset, out.byteLength)
  view.setUint32(0, packetLen, false)
  view.setUint16(4, HEADER_LENGTH, false)
  view.setUint16(6, protoVer, false)
  view.setUint32(8, op, false)
  view.setUint32(12, seq, false)
  out.set(payload, HEADER_LENGTH)
  return out
}

export function decodeLivePackets(
  input: ArrayBuffer | Uint8Array,
  depth = 0,
): DecodedLivePacket[] {
  if (depth > MAX_DECODE_DEPTH) return []
  const bytes = input instanceof Uint8Array ? input : new Uint8Array(input)
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const results: DecodedLivePacket[] = []

  let offset = 0
  while (offset + HEADER_LENGTH <= bytes.byteLength) {
    const packetLen = view.getUint32(offset, false)
    const headerLen = view.getUint16(offset + 4, false)
    const protoVer = view.getUint16(offset + 6, false)
    const op = view.getUint32(offset + 8, false)

    if (
      headerLen < HEADER_LENGTH
      || packetLen < headerLen
      || offset + packetLen > bytes.byteLength
    ) {
      break
    }

    const bodyStart = offset + headerLen
    const bodyEnd = offset + packetLen
    const body = bytes.subarray(bodyStart, bodyEnd)

    if (op === LIVE_WS_OP_HEARTBEAT_REPLY && body.byteLength >= 4) {
      const popView = new DataView(body.buffer, body.byteOffset, body.byteLength)
      results.push({ op: 3, popularity: popView.getUint32(0, false) })
    } else if (op === LIVE_WS_OP_AUTH_REPLY) {
      results.push({ op: 8 })
    } else if (op === LIVE_WS_OP_NOTIFICATION) {
      if (protoVer === 2) {
        try {
          const inflated = unzlibSync(body)
          results.push(...decodeLivePackets(inflated, depth + 1))
        } catch {
          // Ignore malformed compressed frame
        }
      } else if (protoVer === 0) {
        try {
          const jsonText = textDecoder.decode(body)
          const parsed = JSON.parse(jsonText) as unknown
          results.push({ op: 5, payload: parsed })
        } catch {
          // Ignore malformed JSON frame
        }
      }
    }

    offset += packetLen
  }

  return results
}

function formatHexColor(raw: unknown): string {
  if (typeof raw === 'number' && Number.isFinite(raw) && raw >= 0 && raw <= 0xffffff) {
    return `#${Math.floor(raw).toString(16).padStart(6, '0')}`
  }
  if (typeof raw === 'string' && /^#[0-9a-fA-F]{6}$/.test(raw.trim())) {
    return raw.trim().toLowerCase()
  }
  return '#ffffff'
}

export function parseLiveCommand(payload: unknown): ParsedLiveEvent | null {
  if (!payload || typeof payload !== 'object') return null
  const record = payload as Record<string, unknown>
  const cmd = typeof record.cmd === 'string' ? record.cmd : ''
  if (!cmd) return null

  if (cmd === 'DANMU_MSG' || cmd.startsWith('DANMU_MSG:')) {
    const info = Array.isArray(record.info) ? record.info : null
    if (!info) return null
    const text = typeof info[1] === 'string' ? info[1].trim() : ''
    if (!text) return null
    const meta = Array.isArray(info[0]) ? info[0] : []
    const user = Array.isArray(info[2]) ? info[2] : []
    const uid = user[0] !== undefined && user[0] !== null ? String(user[0]) : '0'
    const uname = typeof user[1] === 'string' && user[1].trim() ? user[1].trim() : '观众'
    const color = formatHexColor(meta[3])
    const rawTs = typeof meta[4] === 'number' && Number.isFinite(meta[4]) && meta[4] > 0 ? meta[4] : Date.now()
    const timestamp = rawTs < 1_000_000_000_000 ? rawTs * 1000 : rawTs
    chatMsgSeq += 1
    return {
      type: 'danmaku',
      message: {
        id: `live-dm-${timestamp}-${chatMsgSeq}`,
        kind: 'danmaku',
        uid,
        uname,
        text,
        color,
        timestamp,
      },
    }
  }

  if (cmd === 'SUPER_CHAT_MESSAGE' || cmd === 'SUPER_CHAT_MESSAGE_JPN') {
    const data = record.data as Record<string, unknown> | undefined
    if (!data || typeof data !== 'object') return null
    const text = typeof data.message === 'string' ? data.message.trim() : ''
    if (!text) return null
    const userInfo = data.user_info as Record<string, unknown> | undefined
    const rawUid = data.uid ?? userInfo?.uid
    const uid = rawUid !== undefined && rawUid !== null ? String(rawUid) : '0'
    const uname =
      typeof userInfo?.uname === 'string' && userInfo.uname.trim()
        ? userInfo.uname.trim()
        : '观众'
    const rawPrice = Number(data.price ?? 0)
    const price = Number.isFinite(rawPrice) ? Math.max(0, Math.round(rawPrice)) : 0
    const rawTs = Number(data.ts ?? data.start_time ?? 0)
    const timestamp =
      Number.isFinite(rawTs) && rawTs > 0
        ? rawTs < 1_000_000_000_000
          ? rawTs * 1000
          : rawTs
        : Date.now()
    const rawId =
      data.id !== undefined && data.id !== null && String(data.id).trim()
        ? String(data.id).trim()
        : ''
    chatMsgSeq += 1
    return {
      type: 'danmaku',
      message: {
        id: rawId ? `live-sc-${rawId}` : `live-sc-${timestamp}-${chatMsgSeq}`,
        kind: 'superchat',
        uid,
        uname,
        text,
        color: '',
        timestamp,
        price,
      },
    }
  }

  if (cmd === 'ONLINE_RANK_COUNT') {
    const data = record.data as Record<string, unknown> | undefined
    const count = typeof data?.count === 'number' && Number.isFinite(data.count) ? Math.max(0, Math.floor(data.count)) : null
    if (count !== null) return { type: 'online', count }
  }

  if (cmd === 'WATCHED_CHANGE') {
    const data = record.data as Record<string, unknown> | undefined
    const num = typeof data?.num === 'number' && Number.isFinite(data.num) ? Math.max(0, Math.floor(data.num)) : null
    if (num !== null) return { type: 'online', count: num }
  }

  return null
}

export class LiveDanmakuClient {
  readonly #onMessage?: (message: LiveChatMessage) => void
  readonly #onOnlineChange?: (count: number) => void
  readonly #onStatusChange?: (status: LiveDanmakuStatus) => void
  readonly #webSocketCtor?: typeof WebSocket
  readonly #heartbeatIntervalMs: number

  #status: LiveDanmakuStatus = 'disconnected'
  #disposed = true
  #ws: WebSocket | null = null
  #heartbeatTimer: ReturnType<typeof setInterval> | null = null
  #reconnectTimer: ReturnType<typeof setTimeout> | null = null
  #info: LiveDanmuInfo | null = null
  #hostIndex = 0
  #reconnectAttempts = 0

  constructor(options: LiveDanmakuClientOptions = {}) {
    this.#onMessage = options.onMessage
    this.#onOnlineChange = options.onOnlineChange
    this.#onStatusChange = options.onStatusChange
    this.#webSocketCtor = options.webSocketCtor ?? (typeof WebSocket !== 'undefined' ? WebSocket : undefined)
    this.#heartbeatIntervalMs = Math.max(1_000, options.heartbeatIntervalMs ?? DEFAULT_HEARTBEAT_MS)
  }

  get status(): LiveDanmakuStatus {
    return this.#status
  }

  get activeSocketCount(): number {
    return this.#ws ? 1 : 0
  }

  get hasActiveTimers(): boolean {
    return this.#heartbeatTimer !== null || this.#reconnectTimer !== null
  }

  #setStatus(next: LiveDanmakuStatus) {
    if (this.#status === next) return
    this.#status = next
    this.#onStatusChange?.(next)
  }

  #clearTimers() {
    if (this.#heartbeatTimer !== null) {
      clearInterval(this.#heartbeatTimer)
      this.#heartbeatTimer = null
    }
    if (this.#reconnectTimer !== null) {
      clearTimeout(this.#reconnectTimer)
      this.#reconnectTimer = null
    }
  }

  #closeSocketOnly() {
    const socket = this.#ws
    this.#ws = null
    if (!socket) return
    socket.onopen = null
    socket.onmessage = null
    socket.onerror = null
    socket.onclose = null
    try {
      socket.close(1000, 'client disconnect')
    } catch {
      // Ignore close errors on already-closed sockets
    }
  }

  connect(info: LiveDanmuInfo): void {
    this.disconnect()
    if (!info || !info.roomId || !info.hosts?.length || !this.#webSocketCtor) {
      this.#setStatus('error')
      return
    }
    this.#disposed = false
    this.#info = info
    this.#hostIndex = 0
    this.#reconnectAttempts = 0
    this.#openSocket()
  }

  disconnect(): void {
    this.#disposed = true
    this.#clearTimers()
    this.#closeSocketOnly()
    this.#info = null
    this.#reconnectAttempts = 0
    this.#setStatus('disconnected')
  }

  #openSocket() {
    if (this.#disposed || !this.#info || !this.#webSocketCtor) return
    this.#clearTimers()
    this.#closeSocketOnly()

    const info = this.#info
    const hostEntry = info.hosts[this.#hostIndex % info.hosts.length]!
    const useWss = hostEntry.wssPort > 0 || hostEntry.wsPort <= 0
    const port = useWss ? (hostEntry.wssPort || 443) : hostEntry.wsPort
    const url = `${useWss ? 'wss' : 'ws'}://${hostEntry.host}:${port}/sub`

    this.#setStatus('connecting')

    let ws: WebSocket
    try {
      ws = new this.#webSocketCtor(url)
    } catch {
      this.#scheduleReconnect()
      return
    }

    this.#ws = ws
    ws.binaryType = 'arraybuffer'

    ws.onopen = () => {
      if (this.#disposed || this.#ws !== ws) return
      this.#reconnectAttempts = 0
      const authPayload: Record<string, unknown> = {
        uid: info.uid || 0,
        roomid: info.roomId,
        protover: 2,
        platform: 'web',
        type: 2,
        key: info.token,
      }
      if (info.buvid) authPayload.buvid = info.buvid
      try {
        ws.send(encodeLivePacket(LIVE_WS_OP_AUTH, JSON.stringify(authPayload), 1))
      } catch {
        this.#scheduleReconnect()
        return
      }
      this.#startHeartbeat(ws)
      this.#setStatus('connected')
    }

    ws.onmessage = (event: MessageEvent) => {
      if (this.#disposed || this.#ws !== ws) return
      const data = event.data
      if (data instanceof ArrayBuffer) {
        this.#handleBinaryMessage(data)
      } else if (typeof Blob !== 'undefined' && data instanceof Blob) {
        void data.arrayBuffer().then((buf) => {
          if (!this.#disposed && this.#ws === ws) {
            this.#handleBinaryMessage(buf)
          }
        })
      }
    }

    ws.onerror = () => {
      if (this.#disposed || this.#ws !== ws) return
      // Close event handles reconnect cleanly
    }

    ws.onclose = () => {
      if (this.#disposed || this.#ws !== ws) return
      this.#clearTimers()
      this.#ws = null
      this.#scheduleReconnect()
    }
  }

  #startHeartbeat(ws: WebSocket) {
    if (this.#heartbeatTimer !== null) {
      clearInterval(this.#heartbeatTimer)
      this.#heartbeatTimer = null
    }
    this.#heartbeatTimer = setInterval(() => {
      if (this.#disposed || this.#ws !== ws) {
        this.#clearTimers()
        return
      }
      try {
        ws.send(encodeLivePacket(LIVE_WS_OP_HEARTBEAT, '[object Object]', 1))
      } catch {
        // Let onclose handle reconnect
      }
    }, this.#heartbeatIntervalMs)
  }

  #scheduleReconnect() {
    if (this.#disposed || !this.#info) return
    if (this.#reconnectAttempts >= MAX_RECONNECT_ATTEMPTS) {
      this.#setStatus('error')
      return
    }
    const delayMs = Math.min(15_000, 1_000 * 2 ** this.#reconnectAttempts)
    this.#reconnectAttempts += 1
    this.#hostIndex += 1
    this.#setStatus('connecting')
    this.#reconnectTimer = setTimeout(() => {
      this.#reconnectTimer = null
      if (!this.#disposed) this.#openSocket()
    }, delayMs)
  }

  #handleBinaryMessage(buffer: ArrayBuffer) {
    const packets = decodeLivePackets(buffer)
    for (const pkt of packets) {
      if (this.#disposed) return
      if (pkt.op === LIVE_WS_OP_NOTIFICATION) {
        const parsed = parseLiveCommand(pkt.payload)
        if (!parsed) continue
        if (parsed.type === 'danmaku') {
          this.#onMessage?.(parsed.message)
        } else if (parsed.type === 'online') {
          this.#onOnlineChange?.(parsed.count)
        }
      }
    }
  }
}
