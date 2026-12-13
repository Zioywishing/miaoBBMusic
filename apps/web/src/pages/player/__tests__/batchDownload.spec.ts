import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, h, nextTick } from 'vue'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import {
  buildBatchDownloadCandidates,
  MAX_BATCH_DOWNLOAD,
  useWebPlayerPage,
  type BatchDownloadSelectionItem,
} from '@/pages/player/hooks/useWebPlayerPage'
import type { PlayerSessionView } from '@/pages/player/types'
import { NativeServices } from '@/services/NativeServices'
import { useDownloadsStore } from '@/stores/downloads'
import { usePlayerStore } from '@/stores/player'
import { AppError, type VideoPartModel, type VideoSeason } from '@/types/app'
import type { OfflineDownloadRecord } from '@/types/downloads'

function makeSession(overrides: Partial<PlayerSessionView> = {}): PlayerSessionView {
  return {
    sessionId: 'batch-session-1',
    videoId: 'BV1BATCH001',
    partId: 'cid-1',
    title: '多集现场合辑',
    authorName: '音乐现场',
    durationMs: 240_000,
    positionMs: 0,
    playing: false,
    quality: 80,
    positionLabel: '0:00',
    durationLabel: '4:00',
    qualityLabel: '1080P',
    nextQuality: 64,
    ...overrides,
  }
}

const basePlayerProps = {
  epoch: 1,
  playbackBuffering: false,
  volume: 1,
  volumeLabel: '100%',
  playbackRateLabel: '1×',
}

function makeDownloadRecord(overrides: Partial<OfflineDownloadRecord> = {}): OfflineDownloadRecord {
  return {
    id: 'dl-1',
    videoId: 'BV1BATCH001',
    bvid: 'BV1BATCH001',
    aid: 1001,
    partId: 'cid-1',
    partTitle: 'P1',
    title: '多集现场合辑',
    authorName: '音乐现场',
    authorId: '100',
    coverUrl: 'cover-1',
    durationMs: 240_000,
    mode: 'video',
    quality: 80,
    qualityLabel: '1080P',
    audioQuality: 30280,
    status: 'completed',
    downloadedBytes: 12_000_000,
    totalBytes: 12_000_000,
    speedBytesPerSec: 0,
    error: null,
    createdAt: 1000,
    updatedAt: 2000,
    completedAt: 2000,
    ...overrides,
  }
}

async function openDownloadPanel(wrapper: ReturnType<typeof mount>) {
  wrapper.get('button[aria-label="播放器设置"]').element.dispatchEvent(new MouseEvent('click', { bubbles: true }))
  await nextTick()
  const hubDownload = document.body.querySelector<HTMLButtonElement>('[data-testid="hub-download-btn"]')
    ?? wrapper.find<HTMLButtonElement>('[data-testid="hub-download-btn"]').element
  hubDownload.click()
  await nextTick()
}

describe('Sprint 19 Pillar 3 — Multi-P / Collection / PGC Batch Offline Download', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('keeps single-P video download panel 100% unchanged with 0 batch selection DOM', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const wrapper = mount(PlayerView, {
      attachTo: document.body,
      global: { plugins: [pinia], stubs: { WebVideoSurface: true } },
      props: {
        ...basePlayerProps,
        session: makeSession(),
        parts: [{ partId: 'cid-1', label: '完整版', durationMs: 240_000 }],
        season: null,
      },
    })

    await openDownloadPanel(wrapper)

    expect(wrapper.find('[data-testid="download-panel"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="download-video-btn"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="download-audio-btn"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="batch-dl-list"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="batch-dl-select-all"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="batch-dl-submit"]').exists()).toBe(false)

    wrapper.unmount()
  })

  it('renders multi-P batch selector, disables completed/active items, pre-selects current, and emits selected batch', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const downloadsStore = useDownloadsStore(pinia)
    downloadsStore.applySnapshot({
      items: [
        makeDownloadRecord({ id: 'dl-p1', partId: 'cid-1', status: 'completed' }),
        makeDownloadRecord({ id: 'dl-p2', partId: 'cid-2', status: 'downloading', completedAt: null }),
        makeDownloadRecord({ id: 'dl-p4', partId: 'cid-4', status: 'failed', error: '网络中断', completedAt: null }),
      ],
      totalBytes: 12_000_000,
      quotaBytes: 2 * 1024 * 1024 * 1024,
    })

    const parts: VideoPartModel[] = [
      { partId: 'cid-1', label: '序曲', durationMs: 120_000 },
      { partId: 'cid-2', label: '第一乐章', durationMs: 240_000 },
      { partId: 'cid-3', label: '第二乐章', durationMs: 300_000 },
      { partId: 'cid-4', label: '终章', durationMs: 180_000 },
    ]

    const wrapper = mount(PlayerView, {
      attachTo: document.body,
      global: { plugins: [pinia], stubs: { WebVideoSurface: true } },
      props: {
        ...basePlayerProps,
        session: makeSession({ partId: 'cid-3' }),
        parts,
      },
    })

    await openDownloadPanel(wrapper)

    expect(wrapper.find('[data-testid="download-panel"]').attributes('data-batch')).toBe('true')
    const items = wrapper.findAll('[data-testid="batch-dl-item"]')
    expect(items).toHaveLength(4)

    // P1 completed -> disabled with 已缓存; P2 downloading -> disabled with 下载中
    expect(items[0]!.attributes('disabled')).toBeDefined()
    expect(items[0]!.text()).toContain('已缓存')
    expect(items[1]!.attributes('disabled')).toBeDefined()
    expect(items[1]!.text()).toContain('下载中')

    // Current P3 is pre-selected by default; failed P4 is selectable
    expect(items[2]!.attributes('aria-checked')).toBe('true')
    expect(items[3]!.attributes('disabled')).toBeUndefined()
    expect(wrapper.get('[data-testid="batch-dl-counter"]').text()).toContain('已选 1 / 30')

    // Clicking disabled P1/P2 cannot toggle selection
    await items[0]!.trigger('click')
    await items[1]!.trigger('click')
    expect(wrapper.get('[data-testid="batch-dl-counter"]').text()).toContain('已选 1 / 30')

    // Select all uncached -> selects P3 + P4 (2 items) and flips button to 取消全选
    await wrapper.get('[data-testid="batch-dl-select-all"]').trigger('click')
    expect(wrapper.get('[data-testid="batch-dl-counter"]').text()).toContain('已选 2 / 30')
    expect(wrapper.get('[data-testid="batch-dl-select-all"]').text().trim()).toBe('取消全选')

    // Switch to 仅音频 mode and submit batch
    await wrapper.get('[data-testid="batch-dl-mode-audio"]').trigger('click')
    expect(wrapper.find('[aria-label="缓存画质"]').exists()).toBe(false)
    expect(wrapper.get('[data-testid="batch-dl-submit"]').text()).toContain('开始缓存 (2)')

    await wrapper.get('[data-testid="batch-dl-submit"]').trigger('click')
    const emitted = wrapper.emitted('startBatchDownload')
    expect(emitted).toHaveLength(1)
    expect(emitted![0]![1]).toBe('audio')
    expect(emitted![0]![2]).toBeUndefined()
    expect((emitted![0]![0] as BatchDownloadSelectionItem[]).map((i) => i.partId)).toEqual(['cid-3', 'cid-4'])

    wrapper.unmount()
  })

  it('builds candidates for UGC collections and PGC active section episodes accurately', () => {
    const ugcSeason: VideoSeason = {
      seasonId: 901,
      title: '吉他教学合集',
      coverId: 'season-cover',
      epCount: 3,
      sections: [
        {
          sectionId: 1,
          title: '正课',
          episodes: [
            { epId: 1, aid: 11, videoId: 'BV1UGC01', partId: 'c1', title: '第1课 和弦', durationMs: 180_000, coverId: 'c1-img' },
            { epId: 2, aid: 12, videoId: 'BV1UGC02', partId: 'c2', title: '第2课 扫弦', durationMs: 200_000, coverId: 'c2-img' },
            { epId: 3, aid: 13, videoId: 'BV1UGC03', partId: 'c3', title: '第3课 指弹', durationMs: 220_000, coverId: 'c3-img' },
          ],
        },
      ],
    }

    const ugcCandidates = buildBatchDownloadCandidates({
      session: { videoId: 'BV1UGC02', partId: 'c2', title: '第2课 扫弦' },
      parts: [{ partId: 'c2', label: '单P', durationMs: 200_000 }],
      season: ugcSeason,
      findDownload: () => null,
    })
    expect(ugcCandidates.map((c) => c.videoId)).toEqual(['BV1UGC01', 'BV1UGC02', 'BV1UGC03'])
    expect(ugcCandidates[1]!.isCurrent).toBe(true)

    // PGC season keeps active main-episode section separate from trailers/PVs
    const pgcSeason: VideoSeason = {
      seasonId: 5001,
      title: '测试番剧',
      coverId: 'pgc-cover',
      epCount: 5,
      sections: [
        {
          sectionId: 10,
          title: '正片',
          episodes: [
            { epId: 199612, aid: 201, videoId: 'ep199612', partId: 'p-199612', title: '第1话 启程', durationMs: 1_440_000, coverId: 'e1', isPgc: true },
            { epId: 199613, aid: 202, videoId: 'ep199613', partId: 'p-199613', title: '第2话 相遇', durationMs: 1_440_000, coverId: 'e2', isPgc: true },
            { epId: 199614, aid: 203, videoId: 'ep199614', partId: 'p-199614', title: '第3话 约定', durationMs: 1_440_000, coverId: 'e3', isPgc: true },
          ],
        },
        {
          sectionId: 11,
          title: '预告',
          episodes: [
            { epId: 199701, aid: 204, videoId: 'ep199701', partId: 'p-199701', title: '先导 PV', durationMs: 90_000, coverId: 'pv1', isPgc: true },
            { epId: 199702, aid: 205, videoId: 'ep199702', partId: 'p-199702', title: '终极预告', durationMs: 90_000, coverId: 'pv2', isPgc: true },
          ],
        },
      ],
    }

    const pgcCandidates = buildBatchDownloadCandidates({
      session: { videoId: 'ep199612', partId: 'p-199612', title: '第1话 启程' },
      parts: [{ partId: 'p-199612', label: '第1话', durationMs: 1_440_000 }],
      season: pgcSeason,
      findDownload: (vid) => (vid === 'ep199613' ? makeDownloadRecord({ videoId: 'ep199613', partId: 'p-199613', status: 'completed' }) : null),
    })
    expect(pgcCandidates.map((c) => c.videoId)).toEqual(['ep199612', 'ep199613', 'ep199614'])
    expect(pgcCandidates[1]!.status).toBe('completed')
  })

  it('clamps batch selection to MAX_BATCH_DOWNLOAD (30) in both UI and startBatchOfflineDownload()', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const manyParts: VideoPartModel[] = Array.from({ length: 36 }, (_, idx) => ({
      partId: `cid-${idx + 1}`,
      label: `分集 ${idx + 1}`,
      durationMs: 60_000,
    }))

    const wrapper = mount(PlayerView, {
      attachTo: document.body,
      global: { plugins: [pinia], stubs: { WebVideoSurface: true } },
      props: {
        ...basePlayerProps,
        session: makeSession({ partId: 'cid-1' }),
        parts: manyParts,
      },
    })

    await openDownloadPanel(wrapper)
    await wrapper.get('[data-testid="batch-dl-select-all"]').trigger('click')
    expect(wrapper.get('[data-testid="batch-dl-counter"]').text()).toContain(`已选 ${MAX_BATCH_DOWNLOAD} / ${MAX_BATCH_DOWNLOAD}`)
    expect(wrapper.get('[data-testid="batch-dl-notice"]').text()).toContain('30')
    wrapper.unmount()

    // Hook also enforces <= 30 hard clamp even if called directly with 36 items
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const startSpy = vi.spyOn(services.downloads, 'start')
    const playerStore = usePlayerStore(pinia)
    playerStore.replace({
      sessionId: 'batch-cap',
      videoId: 'BV1CAP001',
      partId: 'cid-1',
      title: '长篇课程',
      authorName: '讲师',
      durationMs: 60_000,
      positionMs: 0,
      playing: false,
      quality: 80,
    })

    let wp!: ReturnType<typeof useWebPlayerPage>
    const host = mount(
      defineComponent({
        setup() {
          wp = useWebPlayerPage(services)
          return () => h('div')
        },
      }),
      { global: { plugins: [pinia] } },
    )
    await flushPromises()

    const items: BatchDownloadSelectionItem[] = manyParts.map((part) => ({
      videoId: 'BV1CAP001',
      partId: part.partId,
      title: '长篇课程',
      partTitle: part.label,
      durationMs: part.durationMs,
    }))

    const summary = await wp.actions.startBatchOfflineDownload(items, 'video', 80, { stepDelayMs: 0 })
    expect(startSpy).toHaveBeenCalledTimes(MAX_BATCH_DOWNLOAD)
    expect(summary?.requested).toBe(MAX_BATCH_DOWNLOAD)
    expect(summary?.succeeded).toBe(MAX_BATCH_DOWNLOAD)
    host.unmount()
  })

  it('continues remaining batch items when a single episode fails (VIP/region), and stops early on quota exceeded', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const downloadsStore = useDownloadsStore(pinia)
    const playerStore = usePlayerStore(pinia)
    playerStore.replace({
      sessionId: 'batch-partial',
      videoId: 'ep199612',
      partId: 'p-1',
      title: '测试番剧',
      authorName: '番剧官方',
      durationMs: 1_440_000,
      positionMs: 0,
      playing: false,
      quality: 80,
    })

    let wp!: ReturnType<typeof useWebPlayerPage>
    const host = mount(
      defineComponent({
        setup() {
          wp = useWebPlayerPage(services)
          return () => h('div')
        },
      }),
      { global: { plugins: [pinia] } },
    )
    await flushPromises()

    // Case 1: ep #2 fails with VIP error -> ep #1, #3, #4 still succeed!
    const origStart = services.downloads.start.bind(services.downloads)
    const startSpy = vi.spyOn(services.downloads, 'start').mockImplementation(async (input) => {
      if (input.videoId === 'ep199613') {
        throw new AppError('PLAYBACK_VIP_OR_CHARGING_REQUIRED', false, 'VIP required')
      }
      return origStart(input)
    })

    const pgcBatch: BatchDownloadSelectionItem[] = [
      { videoId: 'ep199612', partId: 'p-1', title: '第1话', durationMs: 1_440_000 },
      { videoId: 'ep199613', partId: 'p-2', title: '第2话(VIP)', durationMs: 1_440_000 },
      { videoId: 'ep199614', partId: 'p-3', title: '第3话', durationMs: 1_440_000 },
      { videoId: 'ep199615', partId: 'p-4', title: '第4话', durationMs: 1_440_000 },
    ]
    const partialSummary = await wp.actions.startBatchOfflineDownload(pgcBatch, 'video', 80, { stepDelayMs: 0 })

    expect(startSpy).toHaveBeenCalledTimes(4)
    expect(partialSummary).toEqual(expect.objectContaining({
      requested: 4,
      succeeded: 3,
      failed: 1,
      quotaExceeded: 0,
    }))
    expect(partialSummary!.message).toBe('已入队 3 集，1 集无法缓存')
    expect(partialSummary!.message).not.toMatch(/PLAYBACK_|VIP_OR_CHARGING/i)
    expect(downloadsStore.findByVideoPart('ep199612', 'p-1')).not.toBeNull()
    expect(downloadsStore.findByVideoPart('ep199614', 'p-3')).not.toBeNull()
    expect(downloadsStore.findByVideoPart('ep199615', 'p-4')).not.toBeNull()

    // Case 2: quota exceeded on item #2 -> immediately stops remaining items!
    startSpy.mockReset()
    startSpy.mockImplementation(async (input) => {
      if (input.videoId === 'BV1Q002') {
        throw new AppError('OFFLINE_QUOTA_EXCEEDED', false, '存储空间不足')
      }
      return origStart(input)
    })

    const quotaBatch: BatchDownloadSelectionItem[] = [
      { videoId: 'BV1Q001', partId: 'q-1', title: '合集1', durationMs: 120_000 },
      { videoId: 'BV1Q002', partId: 'q-2', title: '合集2', durationMs: 120_000 },
      { videoId: 'BV1Q003', partId: 'q-3', title: '合集3', durationMs: 120_000 },
    ]
    const quotaSummary = await wp.actions.startBatchOfflineDownload(quotaBatch, 'video', 80, { stepDelayMs: 0 })

    expect(startSpy).toHaveBeenCalledTimes(2)
    expect(quotaSummary).toEqual(expect.objectContaining({
      requested: 3,
      succeeded: 1,
      failed: 0,
      quotaExceeded: 2,
    }))
    expect(quotaSummary!.message).toBe('已加入 1 集，剩余 2 集因存储空间不足未添加')

    host.unmount()
  })
})
