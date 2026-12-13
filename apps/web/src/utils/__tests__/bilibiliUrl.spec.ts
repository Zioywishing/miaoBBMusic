import { describe, expect, it } from 'vitest'
import {
  buildBilibiliShareUrl,
  buildLiveRoomRoute,
  buildVideoJumpRoute,
  parseBilibiliLiveInput,
  formatTimestampClock,
  parseBilibiliVideoInput,
  parseTimestampSeconds,
} from '@/utils/bilibiliUrl'

describe('bilibiliUrl', () => {
  it('parses bare BV and AV ids', () => {
    expect(parseBilibiliVideoInput('BV1xx411c7mD')).toEqual({
      videoId: 'BV1xx411c7mD',
      idKind: 'bvid',
      partNumber: null,
      startSeconds: null,
      label: '打开视频 BV1xx411c7mD',
      isUrl: false,
    })

    expect(parseBilibiliVideoInput('  AV170001  ')).toEqual({
      videoId: 'av170001',
      idKind: 'aid',
      partNumber: null,
      startSeconds: null,
      label: '打开视频 av170001',
      isUrl: false,
    })
  })

  it('parses full desktop/mobile Bilibili URLs with p and flexible t formats', () => {
    const p1 = parseBilibiliVideoInput('https://www.bilibili.com/video/BV1xx411c7mD?p=2&t=1m23s')
    expect(p1).toEqual({
      videoId: 'BV1xx411c7mD',
      idKind: 'bvid',
      partNumber: 2,
      startSeconds: 83,
      label: '打开视频 BV1xx411c7mD（P2 · 跳至 01:23）',
      isUrl: true,
    })
    expect(buildVideoJumpRoute(p1!)).toEqual({
      path: '/video/BV1xx411c7mD',
      query: { p: '2', t: '83' },
    })

    const p2 = parseBilibiliVideoInput('http://m.bilibili.com/video/av170001/?t=1h02m03s')
    expect(p2).toMatchObject({
      videoId: 'av170001',
      idKind: 'aid',
      partNumber: null,
      startSeconds: 3723,
      label: '打开视频 av170001（跳至 1:02:03）',
      isUrl: true,
    })

    const p3 = parseBilibiliVideoInput('分享一段现场 https://bilibili.com/video/BV1xx411c7mD?t=83.8')
    expect(p3).toMatchObject({
      videoId: 'BV1xx411c7mD',
      startSeconds: 83,
      isUrl: true,
    })

    expect(parseTimestampSeconds('83')).toBe(83)
    expect(parseTimestampSeconds('83s')).toBe(83)
    expect(parseTimestampSeconds('1m23s')).toBe(83)
    expect(parseTimestampSeconds('1h02m03s')).toBe(3723)
    expect(parseTimestampSeconds('01:23')).toBe(83)
    expect(formatTimestampClock(83)).toBe('01:23')
    expect(formatTimestampClock(3723)).toBe('1:02:03')
  })

  it('rejects normal search keywords, short BV strings, and foreign domains', () => {
    expect(parseBilibiliVideoInput('晴天 live')).toBeNull()
    expect(parseBilibiliVideoInput('BV123')).toBeNull()
    expect(parseBilibiliVideoInput('av0')).toBeNull()
    expect(parseBilibiliVideoInput('https://example.com/video/BV1xx411c7mD')).toBeNull()
  })

  it('builds clean canonical Bilibili share URLs with optional part and timestamp', () => {
    expect(buildBilibiliShareUrl('BV1xx411c7mD')).toBe('https://www.bilibili.com/video/BV1xx411c7mD')
    expect(buildBilibiliShareUrl('BV1xx411c7mD', 1, 0)).toBe('https://www.bilibili.com/video/BV1xx411c7mD')
    expect(buildBilibiliShareUrl('BV1xx411c7mD', 1, 83.9)).toBe('https://www.bilibili.com/video/BV1xx411c7mD?t=83')
    expect(buildBilibiliShareUrl('BV1xx411c7mD', 3, 125)).toBe('https://www.bilibili.com/video/BV1xx411c7mD?p=3&t=125')
  })
  it('parses live.bilibili.com room URLs including /h5/ and query params, and rejects invalid inputs', () => {
    const r1 = parseBilibiliLiveInput('https://live.bilibili.com/21452505?broadcast_type=0')
    expect(r1).toEqual({
      roomId: 21452505,
      label: '进入直播间 21452505',
      isUrl: true,
    })
    expect(buildLiveRoomRoute(r1!)).toEqual({ path: '/live/21452505' })

    expect(parseBilibiliLiveInput('http://live.bilibili.com/h5/12345/')).toMatchObject({
      roomId: 12345,
      isUrl: true,
    })
    expect(parseBilibiliLiveInput('live.bilibili.com/666')).toMatchObject({
      roomId: 666,
      isUrl: true,
    })
    expect(parseBilibiliLiveInput('来看现场直播 https://live.bilibili.com/98765?from=share')).toMatchObject({
      roomId: 98765,
      isUrl: true,
    })

    expect(parseBilibiliLiveInput('https://live.bilibili.com/0')).toBeNull()
    expect(parseBilibiliLiveInput('https://live.bilibili.com/p/eden/area-tags')).toBeNull()
    expect(parseBilibiliLiveInput('https://www.bilibili.com/video/BV1xx411c7mD')).toBeNull()
    expect(parseBilibiliLiveInput('https://example.com/21452505')).toBeNull()
  })
})
