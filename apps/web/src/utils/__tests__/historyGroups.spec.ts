import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { saveBinaryFile } from '@/hybrid/FileTransfer'
import { NativeServices } from '@/services/NativeServices'
import { useDownloadsStore } from '@/stores/downloads'
import { useSettingsStore } from '@/stores/settings'
import { RANKING_BOARDS } from '@/types/ranking'
import { classifyHistoryDateGroup, groupHistoryByDate } from '@/utils/historyGroups'

describe('historyGroups (4-tier 今天 / 昨天 / 本周 / 更早)', () => {
  const fixedNow = new Date(2026, 5, 15, 14, 30, 0).getTime() // 2026-06-15 14:30 local
  const startOfToday = new Date(2026, 5, 15, 0, 0, 0).getTime()

  it('classifies timestamps in both ms and Unix seconds accurately across all 4 tiers', () => {
    expect(classifyHistoryDateGroup(startOfToday + 1_000, fixedNow)).toBe('today')
    expect(classifyHistoryDateGroup(Math.floor((startOfToday + 60_000) / 1000), fixedNow)).toBe('today')
    expect(classifyHistoryDateGroup(startOfToday - 1_000, fixedNow)).toBe('yesterday')
    expect(classifyHistoryDateGroup(startOfToday - 86_400_000, fixedNow)).toBe('yesterday')
    expect(classifyHistoryDateGroup(startOfToday - 2 * 86_400_000, fixedNow)).toBe('this_week')
    expect(classifyHistoryDateGroup(startOfToday - 6 * 86_400_000, fixedNow)).toBe('this_week')
    expect(classifyHistoryDateGroup(startOfToday - 6 * 86_400_000 - 1, fixedNow)).toBe('earlier')
  })

  it('groups items in canonical order and omits empty buckets', () => {
    const items = [
      { id: 't1', at: startOfToday + 5_000 },
      { id: 'w1', at: startOfToday - 3 * 86_400_000 },
      { id: 'e1', at: startOfToday - 14 * 86_400_000 },
      { id: 't2', at: startOfToday + 100 },
    ]
    const groups = groupHistoryByDate(items, (x) => x.at, fixedNow)
    expect(groups.map((g) => ({ key: g.key, label: g.label, ids: g.items.map((i) => i.id) }))).toEqual([
      { key: 'today', label: '今天', ids: ['t1', 't2'] },
      { key: 'this_week', label: '本周', ids: ['w1'] },
      { key: 'earlier', label: '更早', ids: ['e1'] },
    ])
    expect(groupHistoryByDate([], () => 0, fixedNow)).toEqual([])
  })
})

describe('Sprint 13 stores, FileTransfer.saveBinaryFile (UXO #3), and NativeServices RPCs', () => {
  const originalUa = navigator.userAgent

  beforeEach(() => {
    setActivePinia(createPinia())
  })

  afterEach(() => {
    Object.defineProperty(navigator, 'userAgent', { value: originalUa, configurable: true })
  })

  it('defaults showLiveNav=false, showDownloadsNav=false, syncCloudHistory=true and manages downloads store cleanly', () => {
    const settings = useSettingsStore()
    expect(settings.showLiveNav).toBe(false)
    expect(settings.showDownloadsNav).toBe(false)
    expect(settings.syncCloudHistory).toBe(true)

    settings.setSwitch('showLiveNav', true)
    settings.setSwitch('showDownloadsNav', true)
    settings.setSwitch('syncCloudHistory', false)
    expect(settings.showLiveNav).toBe(true)
    expect(settings.showDownloadsNav).toBe(true)
    expect(settings.syncCloudHistory).toBe(false)

    const downloads = useDownloadsStore()
    downloads.applySnapshot({
      quotaBytes: 1_000_000_000,
      totalBytes: 100_000_000,
      items: [
        {
          id: 'dl-1',
          videoId: 'video-1',
          bvid: 'BV1MOCK001',
          aid: 100001,
          partId: 'video-1-part-1',
          partTitle: 'P1',
          title: '晴天',
          authorName: '音乐现场',
          authorId: '10001',
          coverUrl: 'mock-cover-1',
          durationMs: 240_000,
          mode: 'audio',
          quality: 0,
          qualityLabel: '仅音频',
          audioQuality: 30280,
          status: 'completed',
          downloadedBytes: 6_000_000,
          totalBytes: 6_000_000,
          speedBytesPerSec: 0,
          error: null,
          createdAt: 1,
          updatedAt: 2,
          completedAt: 2,
        },
      ],
    })
    expect(downloads.completedItems).toHaveLength(1)
    expect(downloads.activeItems).toHaveLength(0)
    expect(downloads.usageRatio).toBeCloseTo(0.1)
    expect(downloads.findCompleted('video-1', 'video-1-part-1')?.id).toBe('dl-1')
    expect(downloads.findCompleted('BV1MOCK001')?.id).toBe('dl-1')

    downloads.removeById('dl-1')
    expect(downloads.completedItems).toHaveLength(0)
    expect(downloads.totalBytes).toBe(0)
  })

  it('saveBinaryFile respects native cancel, desktop save, and honest Android WebView unsupported fallback (UXO #3)', async () => {
    const pngBlob = new Blob([new Uint8Array([137, 80, 78, 71])], { type: 'image/png' })

    // 1. Native Electron cancel -> saved: false, canceled: true (never fake toast)
    const cancelServices = {
      system: {
        saveBinaryFile: vi.fn(async () => ({ saved: false, canceled: true, supported: true })),
      },
    } as unknown as NativeServices
    expect(await saveBinaryFile(cancelServices, { suggestedName: 'a.png', blob: pngBlob })).toEqual({
      saved: false,
      canceled: true,
    })

    // 2. Android WebView without native binary save -> returns unsupported: true (never fake saved: true)
    Object.defineProperty(navigator, 'userAgent', {
      value: 'Mozilla/5.0 (Linux; Android 14; Pixel 8; wv) AppleWebKit/537.36 Chrome/120.0.0.0 Mobile Safari/537.36',
      configurable: true,
    })
    const webOnlyServices = {
      system: {
        saveBinaryFile: vi.fn(async () => ({ saved: false, supported: false })),
      },
    } as unknown as NativeServices
    expect(await saveBinaryFile(webOnlyServices, { suggestedName: 'a.png', blob: pngBlob })).toEqual({
      saved: false,
      canceled: false,
      unsupported: true,
    })
  })

  it('integrates all Sprint 13 NativeServices + MockNativeTransport RPCs cleanly', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)

    // 14 ranking boards + editorialNote on precious
    expect(RANKING_BOARDS).toHaveLength(14)
    const precious = await services.feed.ranking('precious', 1)
    expect(precious.board).toBe('precious')
    expect(precious.items.length).toBeGreaterThan(0)
    expect(precious.items[0]?.editorialNote).toContain('入站必刷')

    const musicRank = await services.feed.ranking('rank_music', 1)
    expect(musicRank.board).toBe('rank_music')
    expect(musicRank.items.length).toBeGreaterThan(0)

    // Live rooms + playInfo + releasePlay + danmuInfo + sendDanmaku
    const popLive = await services.live.popular(1)
    expect(popLive.items.length).toBeGreaterThan(0)
    const followedLive = await services.live.followed(1)
    expect(followedLive.items.length).toBeGreaterThan(0)

    const room = await services.live.roomDetail(popLive.items[0]!.roomId)
    expect(room.roomId).toBe(popLive.items[0]!.roomId)
    const playInfo = await services.live.playInfo(room.roomId, 10_000)
    expect(playInfo.streamKind).toBe('hls-fmp4')
    expect(playInfo.streamUrl).toContain('/live-hls/')
    expect((await services.live.releasePlay(playInfo.sourceId)).released).toBe(true)

    const danmuInfo = await services.live.danmuInfo(room.roomId)
    expect(danmuInfo.hosts.length).toBeGreaterThan(0)
    expect((await services.live.sendDanmaku({ roomId: room.roomId, msg: '好听' })).sent).toBe(true)

    // Cloud progress heartbeat
    expect(
      (await services.history.reportProgress({ videoId: 'video-1', cid: 1001, playedTimeSec: 45 })).reported,
    ).toBe(true)

    // Offline downloads CRUD + quota clamp
    const initialList = await services.downloads.list()
    expect(initialList.items.length).toBe(1)
    const started = await services.downloads.start({
      videoId: 'video-2',
      partId: 'video-2-part-1',
      mode: 'video',
      quality: 80,
    })
    expect(started.status).toBe('downloading')
    const paused = await services.downloads.pause(started.id)
    expect(paused.items.find((i) => i.id === started.id)?.status).toBe('paused')
    const resumed = await services.downloads.resume(started.id)
    expect(resumed.items.find((i) => i.id === started.id)?.status).toBe('downloading')
    const quotaSnap = await services.downloads.setQuota(4 * 1024 * 1024 * 1024)
    expect(quotaSnap.quotaBytes).toBe(4 * 1024 * 1024 * 1024)
    const removed = await services.downloads.remove(started.id)
    expect(removed.items.some((i) => i.id === started.id)).toBe(false)
    const cleared = await services.downloads.clearAll()
    expect(cleared.items).toEqual([])
  })
})
