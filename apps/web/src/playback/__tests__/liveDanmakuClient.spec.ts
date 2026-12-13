import { zlibSync } from 'fflate'
import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  LIVE_WS_OP_AUTH,
  LIVE_WS_OP_HEARTBEAT,
  LIVE_WS_OP_HEARTBEAT_REPLY,
  LIVE_WS_OP_NOTIFICATION,
  LiveDanmakuClient,
  decodeLivePackets,
  encodeLivePacket,
  parseLiveCommand,
} from '@/playback/LiveDanmakuClient'
import type { LiveChatMessage, LiveDanmuInfo } from '@/types/live'

class FakeWebSocket {
  static instances: FakeWebSocket[] = []
  readonly url: string
  binaryType: BinaryType = 'blob'
  sent: Uint8Array[] = []
  closedWith: { code?: number; reason?: string } | null = null
  onopen: ((ev: Event) => void) | null = null
  onmessage: ((ev: MessageEvent) => void) | null = null
  onerror: ((ev: Event) => void) | null = null
  onclose: ((ev: CloseEvent) => void) | null = null

  constructor(url: string) {
    this.url = url
    FakeWebSocket.instances.push(this)
  }

  send(data: ArrayBufferLike | ArrayBufferView | string) {
    if (data instanceof Uint8Array) this.sent.push(new Uint8Array(data))
    else if (ArrayBuffer.isView(data)) this.sent.push(new Uint8Array(data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength)))
    else if (data instanceof ArrayBuffer) this.sent.push(new Uint8Array(data.slice(0)))
  }

  close(code?: number, reason?: string) {
    this.closedWith = { code, reason }
  }

  triggerOpen() {
    this.onopen?.(new Event('open'))
  }

  triggerMessage(data: ArrayBuffer) {
    this.onmessage?.({ data } as MessageEvent)
  }

  triggerClose() {
    this.onclose?.({ code: 1006 } as CloseEvent)
  }
}

function concatUint8(parts: Uint8Array[]): Uint8Array {
  const total = parts.reduce((sum, p) => sum + p.byteLength, 0)
  const out = new Uint8Array(total)
  let offset = 0
  for (const part of parts) {
    out.set(part, offset)
    offset += part.byteLength
  }
  return out
}

describe('LiveDanmakuClient binary packet codec', () => {
  it('encodes 16-byte BE header packets and decodes ver=0 JSON, OP=3 popularity, and ver=2 zlib batches', () => {
    const dm1 = encodeLivePacket(
      LIVE_WS_OP_NOTIFICATION,
      JSON.stringify({
        cmd: 'DANMU_MSG',
        info: [[0, 1, 25, 0xffd966, 1710000000000], '现场好听！', [10086, '听众A']],
      }),
      0,
    )
    const dm2 = encodeLivePacket(
      LIVE_WS_OP_NOTIFICATION,
      JSON.stringify({
        cmd: 'ONLINE_RANK_COUNT',
        data: { count: 18420 },
      }),
      0,
    )

    // Compress both notification packets into a single protoVer=2 zlib wrapper
    const compressed = zlibSync(concatUint8([dm1, dm2]))
    const wrapped = encodeLivePacket(LIVE_WS_OP_NOTIFICATION, compressed, 2)

    const popBody = new Uint8Array(4)
    new DataView(popBody.buffer).setUint32(0, 9999, false)
    const popPacket = encodeLivePacket(LIVE_WS_OP_HEARTBEAT_REPLY, popBody, 1)

    const combined = concatUint8([popPacket, wrapped])
    const decoded = decodeLivePackets(combined)

    expect(decoded).toHaveLength(3)
    expect(decoded[0]).toEqual({ op: 3, popularity: 9999 })

    const ev1 = parseLiveCommand(decoded[1]?.op === 5 ? decoded[1].payload : null)
    expect(ev1?.type).toBe('danmaku')
    if (ev1?.type === 'danmaku') {
      expect(ev1.message.uname).toBe('听众A')
      expect(ev1.message.text).toBe('现场好听！')
      expect(ev1.message.color).toBe('#ffd966')
    }

    const ev2 = parseLiveCommand(decoded[2]?.op === 5 ? decoded[2].payload : null)
    expect(ev2).toEqual({ type: 'online', count: 18420 })
  })

  it('safely ignores truncated or corrupted frames without throwing', () => {
    expect(decodeLivePackets(new Uint8Array([0, 0, 0, 5]))).toEqual([])
    const badLen = new Uint8Array(20)
    new DataView(badLen.buffer).setUint32(0, 0, false)
    expect(decodeLivePackets(badLen)).toEqual([])
  })
})

describe('LiveDanmakuClient lifecycle & zero-leak teardown (UXO #2)', () => {
  afterEach(() => {
    vi.useRealTimers()
    FakeWebSocket.instances = []
  })

  const sampleInfo: LiveDanmuInfo = {
    roomId: 21452505,
    uid: 10001,
    token: 'tok-xyz',
    buvid: 'BUVID-TEST',
    hosts: [
      { host: 'host-a.chat.bilibili.com', port: 2243, wssPort: 443, wsPort: 2244 },
      { host: 'host-b.chat.bilibili.com', port: 2243, wssPort: 443, wsPort: 2244 },
    ],
  }

  it('sends OP=7 auth with protover=2, sends 30s OP=2 heartbeats, emits messages, and guarantees 0 open sockets & 0 timers after disconnect()', () => {
    vi.useFakeTimers()
    const messages: LiveChatMessage[] = []
    const onlineCounts: number[] = []
    const statuses: string[] = []

    const client = new LiveDanmakuClient({
      webSocketCtor: FakeWebSocket as unknown as typeof WebSocket,
      onMessage: (m) => messages.push(m),
      onOnlineChange: (c) => onlineCounts.push(c),
      onStatusChange: (s) => statuses.push(s),
    })

    client.connect(sampleInfo)
    expect(FakeWebSocket.instances).toHaveLength(1)
    const ws = FakeWebSocket.instances[0]!
    expect(ws.url).toBe('wss://host-a.chat.bilibili.com:443/sub')
    expect(client.activeSocketCount).toBe(1)

    ws.triggerOpen()
    expect(statuses).toContain('connected')
    expect(ws.sent).toHaveLength(1)

    // Verify OP=7 auth packet header & JSON body
    const authBuf = ws.sent[0]!
    const authView = new DataView(authBuf.buffer, authBuf.byteOffset, authBuf.byteLength)
    expect(authView.getUint32(8, false)).toBe(LIVE_WS_OP_AUTH)
    const authJson = JSON.parse(new TextDecoder().decode(authBuf.subarray(16)))
    expect(authJson).toMatchObject({
      uid: 10001,
      roomid: 21452505,
      protover: 2,
      key: 'tok-xyz',
      buvid: 'BUVID-TEST',
    })

    // Advance 30s -> OP=2 heartbeat sent
    expect(client.hasActiveTimers).toBe(true)
    vi.advanceTimersByTime(30_000)
    expect(ws.sent).toHaveLength(2)
    const hbView = new DataView(ws.sent[1]!.buffer)
    expect(hbView.getUint32(8, false)).toBe(LIVE_WS_OP_HEARTBEAT)

    // Receive zlib-compressed DANMU_MSG + ONLINE_RANK_COUNT
    const inner = concatUint8([
      encodeLivePacket(
        LIVE_WS_OP_NOTIFICATION,
        JSON.stringify({ cmd: 'DANMU_MSG', info: [[0, 1, 25, 16777215, 1710000001], '弹幕测试', [42, '观众B']] }),
        0,
      ),
      encodeLivePacket(
        LIVE_WS_OP_NOTIFICATION,
        JSON.stringify({ cmd: 'ONLINE_RANK_COUNT', data: { count: 777 } }),
        0,
      ),
    ])
    const compressedPacket = encodeLivePacket(LIVE_WS_OP_NOTIFICATION, zlibSync(inner), 2)
    ws.triggerMessage(compressedPacket.slice().buffer as ArrayBuffer)

    expect(messages).toHaveLength(1)
    expect(messages[0]).toMatchObject({ uname: '观众B', text: '弹幕测试', color: '#ffffff' })
    expect(onlineCounts).toEqual([777])

    // Disconnect -> ZERO open sockets, ZERO timers, closed with 1000
    client.disconnect()
    expect(client.activeSocketCount).toBe(0)
    expect(client.hasActiveTimers).toBe(false)
    expect(client.status).toBe('disconnected')
    expect(ws.closedWith?.code).toBe(1000)
    expect(ws.onopen).toBeNull()
    expect(ws.onmessage).toBeNull()
    expect(ws.onclose).toBeNull()

    // Advancing 5 minutes produces ZERO heartbeats and ZERO reconnect sockets
    vi.advanceTimersByTime(300_000)
    expect(ws.sent).toHaveLength(2)
    expect(FakeWebSocket.instances).toHaveLength(1)
  })

  it('rotates hosts on unexpected close and stops reconnecting cleanly if disconnect() is called mid-backoff', () => {
    vi.useFakeTimers()
    const client = new LiveDanmakuClient({
      webSocketCtor: FakeWebSocket as unknown as typeof WebSocket,
    })

    client.connect(sampleInfo)
    FakeWebSocket.instances[0]!.triggerClose()
    expect(client.hasActiveTimers).toBe(true)

    vi.advanceTimersByTime(1_000)
    expect(FakeWebSocket.instances).toHaveLength(2)
    expect(FakeWebSocket.instances[1]!.url).toBe('wss://host-b.chat.bilibili.com:443/sub')

    // Trigger close again, then disconnect during backoff -> 0 sockets & 0 timers
    FakeWebSocket.instances[1]!.triggerClose()
    client.disconnect()
    expect(client.activeSocketCount).toBe(0)
    expect(client.hasActiveTimers).toBe(false)
    vi.advanceTimersByTime(60_000)
    expect(FakeWebSocket.instances).toHaveLength(2)
  })

  it('parses SUPER_CHAT_MESSAGE and SUPER_CHAT_MESSAGE_JPN into superchat LiveChatMessage and ignores empty messages', () => {
    const parsed = parseLiveCommand({
      cmd: 'SUPER_CHAT_MESSAGE',
      data: {
        id: 880123,
        uid: 42001,
        price: 50,
        ts: 1_710_000_500,
        message: '今晚不插电音色太顶了！',
        user_info: { uname: '木吉他听众' },
      },
    })
    expect(parsed).toEqual({
      type: 'danmaku',
      message: {
        id: 'live-sc-880123',
        kind: 'superchat',
        uid: '42001',
        uname: '木吉他听众',
        text: '今晚不插电音色太顶了！',
        color: '',
        timestamp: 1_710_000_500_000,
        price: 50,
      },
    })

    const jpn = parseLiveCommand({
      cmd: 'SUPER_CHAT_MESSAGE_JPN',
      data: {
        uid: 99,
        price: -10,
        message: '応援しています',
        user_info: { uname: '' },
      },
    })
    expect(jpn?.type).toBe('danmaku')
    if (jpn?.type === 'danmaku') {
      expect(jpn.message.kind).toBe('superchat')
      expect(jpn.message.uname).toBe('观众')
      expect(jpn.message.price).toBe(0)
    }

    expect(
      parseLiveCommand({
        cmd: 'SUPER_CHAT_MESSAGE',
        data: { id: 1, uid: 2, price: 30, message: '   ', user_info: { uname: '空消息' } },
      }),
    ).toBeNull()
  })
})
