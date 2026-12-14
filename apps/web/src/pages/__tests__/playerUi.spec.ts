import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, h, nextTick, onMounted, onUnmounted } from 'vue'
import { afterEach, expect, it, vi } from 'vitest'
import MiniPlayerBar from '@/components/media/MiniPlayerBar.vue'
import LoopPanel from '@/components/player/LoopPanel.vue'
import PlayerQueuePanel from '@/components/player/PlayerQueuePanel.vue'
import WatchQueuePanel from '@/components/video/WatchQueuePanel.vue'
import playerViewSource from '@/pages/player/components/PlayerView.vue?raw'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import { useWebPlayerPage } from '@/pages/player/hooks/useWebPlayerPage'
import type { PlayerSessionView } from '@/pages/player/types'
import type { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useSubtitlesStore } from '@/stores/subtitles'

const session: PlayerSessionView = {
  sessionId: 'session',
  videoId: 'video',
  partId: 'part',
  title: 'Video',
  authorName: 'Author',
  durationMs: 60000,
  positionMs: 10000,
  playing: true,
  quality: 80,
  positionLabel: '0:10',
  durationLabel: '1:00',
  qualityLabel: '1080P',
  nextQuality: 64,
}
const props = {
  session,
  epoch: 1,
  desiredPlaying: true,
  playbackBuffering: false,
  volume: 1,
  volumeLabel: '100%',
  playbackRateLabel: '1×',
}

afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
  document.body.replaceChildren()
})

it('loads enhancement UI only while the plugins sidebar is open via ··· hub and restores focus on Escape', async () => {
  const start = vi.fn()
  const stop = vi.fn()
  const Settings = defineComponent({
    setup() {
      onMounted(start)
      onUnmounted(stop)
      return {}
    },
    template: '<button>插件设置</button>',
  })
  const view = mount(PlayerView, {
    props: { ...props, activePluginCount: 1 },
    global: { stubs: { WebVideoSurface: true } },
    slots: { plugins: Settings },
    attachTo: document.body,
  })

  // Serene Frame-05 bottom bar: zero hardcoded EQ button, active white indicator dot on ···
  expect(view.find('[aria-label="均衡器"]').exists()).toBe(false)
  expect(view.get('[aria-label="播放器设置"]').classes()).toContain('is-active')
  expect(start).not.toHaveBeenCalled()
  expect(view.find('[role=dialog]').exists()).toBe(false)

  // Open ··· hub -> drill into plugins -> plugin UI mounts lazily
  await view.get('[aria-label="播放器设置"]').trigger('click')
  expect(start).not.toHaveBeenCalled()
  await view.get('[aria-label="插件列表"]').trigger('click')
  expect(start).toHaveBeenCalledOnce()
  expect(view.get('[role=dialog]').attributes('aria-label')).toBe('音效与插件')

  // Escape closes sidebar, unmounts plugin UI, and restores focus to ··· trigger
  await view.trigger('keydown', { key: 'Escape' })
  expect(stop).toHaveBeenCalledOnce()
  expect(document.activeElement).toBe(view.get('[aria-label="播放器设置"]').element)
  view.unmount()
})

it('hides overlay controls during playback and leaves range keyboard interaction intact', async () => {
  vi.useFakeTimers()
  const view = mount(PlayerView, { props, global: { stubs: { WebVideoSurface: true } }, attachTo: document.body })
  await vi.advanceTimersByTimeAsync(2500)
  expect(view.classes()).toContain('controls-hidden')
  await view.trigger('pointermove')
  expect(view.classes()).not.toContain('controls-hidden')
  await view.trigger('keydown', { key: ' ' })
  expect(view.emitted('toggle')).toHaveLength(1)
  await view.get('[aria-label="播放进度"]').trigger('keydown', { key: 'ArrowRight' })
  expect(view.emitted('seek')).toBeUndefined()
  view.unmount()
  expect(vi.getTimerCount()).toBe(0)
})

it('offers actual resolution and audio options independently via ··· hub', async () => {
  const view = mount(PlayerView, {
    global: { stubs: { WebVideoSurface: true } },
    props: {
      ...props,
      videoQualities: [{ value: 80, label: '1080P' }, { value: 32, label: '480P' }],
      audioQuality: 30280,
      audioQualities: [{ value: 30280, label: '高品质 · AAC' }, { value: 30216, label: '标准 · AAC' }],
    },
  })
  await view.get('[aria-label="播放器设置"]').trigger('click')
  await view.get('[aria-label="分辨率"]').trigger('click')
  expect(view.findAll('[role="option"]').map((option) => option.text())).toEqual(['1080P', '480P'])
  await view.findAll('[role="option"]')[1]!.trigger('click')
  expect(view.emitted('quality')).toEqual([[32]])
  expect(view.emitted('audioQuality')).toBeUndefined()
  await view.get('[aria-label="返回设置列表"]').trigger('click')
  await view.get('[aria-label="音轨质量"]').trigger('click')
  await view.findAll('[role="option"]')[1]!.trigger('click')
  expect(view.emitted('audioQuality')).toEqual([[30216]])
  view.unmount()
})

it('keeps a seek draft through playback polling and commits it once on release', async () => {
  const view = mount(PlayerView, { props, global: { stubs: { WebVideoSurface: true } } })
  const slider = view.get('[aria-label="播放进度"]')
  await slider.trigger('pointerdown')
  ;(slider.element as HTMLInputElement).value = '40000'
  await slider.trigger('input')
  await view.setProps({ session: { ...session, positionMs: 11000, positionLabel: '0:11' } })
  expect((slider.element as HTMLInputElement).value).toBe('40000')
  expect(slider.attributes('aria-valuetext')).toBe('0:40 / 1:00')
  expect(view.emitted('seek')).toBeUndefined()
  await slider.trigger('change')
  expect(view.emitted('seek')).toEqual([[40000]])
  await view.setProps({ session: { ...session, positionMs: 12000, positionLabel: '0:12' } })
  expect((slider.element as HTMLInputElement).value).toBe('40000')
  await view.setProps({ epoch: 2, session: { ...session, positionMs: 40000, positionLabel: '0:40' } })
  await view.setProps({ session: { ...session, positionMs: 41000, positionLabel: '0:41' } })
  expect((slider.element as HTMLInputElement).value).toBe('41000')
  view.unmount()
})

it('cancels a seek draft on pointer cancellation, source replacement, or failure', async () => {
  const view = mount(PlayerView, { props, global: { stubs: { WebVideoSurface: true } } })
  const slider = view.get('[aria-label="播放进度"]')
  const preview = async () => {
    await slider.trigger('pointerdown')
    ;(slider.element as HTMLInputElement).value = '40000'
    await slider.trigger('input')
  }
  await preview()
  await slider.trigger('pointercancel')
  expect((slider.element as HTMLInputElement).value).toBe('10000')
  expect(view.emitted('seek')).toBeUndefined()
  await preview()
  await view.setProps({ session: { ...session, sessionId: 'next', positionMs: 2000 } })
  expect((slider.element as HTMLInputElement).value).toBe('2000')
  await preview()
  await slider.trigger('change')
  await view.setProps({ playbackError: 'Seek failed' })
  expect((slider.element as HTMLInputElement).value).toBe('2000')
  view.unmount()
})

it('commits native keyboard range input without requiring a pointer gesture', async () => {
  const view = mount(PlayerView, { props, global: { stubs: { WebVideoSurface: true } } })
  const slider = view.get('[aria-label="播放进度"]')
  ;(slider.element as HTMLInputElement).value = '11000'
  await slider.trigger('input')
  await slider.trigger('change')
  expect(view.emitted('seek')).toEqual([[11000]])
  view.unmount()
})

it('closes the plugin list with Escape after a list reorder or child page removed focus', async () => {
  const view = mount(PlayerView, {
    props,
    global: { stubs: { WebVideoSurface: true } },
    slots: { plugins: '<button>Effect</button>' },
    attachTo: document.body,
  })
  await view.get('[aria-label="播放器设置"]').trigger('click')
  await view.get('[aria-label="插件列表"]').trigger('click')
  ;(document.activeElement as HTMLElement | null)?.blur()
  document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
  await view.vm.$nextTick()
  expect(view.find('[role=dialog]').exists()).toBe(false)
  view.unmount()
})

it('drills into Danmaku, Loop+Bookmarks, SleepTimer, Subtitles, Queue, and 6-speed panels via 3-group Hub', async () => {
  const view = mount(PlayerView, {
    props: {
      ...props,
      rate: 1,
      showDanmaku: true,
      showSubtitles: true,
      danmakuSettings: {
        enabled: true,
        opacity: 0.85,
        area: 0.5,
        fontSize: 20,
        speed: 1,
        blockTop: false,
        blockBottom: false,
        blockScroll: false,
      },
      danmakuItems: [
        { id: '1', timeMs: 1000, mode: 1, fontSize: 25, color: '#fff', text: 'A' },
        { id: '2', timeMs: 2000, mode: 1, fontSize: 25, color: '#fff', text: 'B' },
      ],
      loopA: 10000,
      loopB: 30000,
      loopCount: 2,
      bookmarks: [
        { id: 'bm-1', videoId: 'video', partId: 'part', label: '副歌', startMs: 10000, endMs: 30000, createdAt: 100 },
      ],
      sleepMode: 'countdown',
      sleepPreset: 15,
      sleepFormattedRemaining: '14:52',
      subtitleTracks: [
        { id: 'tr-1', lan: 'zh-CN', lanDoc: '中文', isAi: false, subtitleUrl: 'https://aisubtitle.hdslb.com/1.json' },
      ],
      subtitleCues: [
        { index: 0, fromMs: 8000, toMs: 13000, text: '风吹过操场' },
      ],
      subtitleActiveTrackId: 'tr-1',
      subtitleStatus: 'ready',
      subtitleCuesStatus: 'ready',
      subtitleEnabled: true,
      activeCueIndex: 0,
      activeSubtitleText: '风吹过操场',
      parts: [
        { partId: 'part', label: 'P1 现场', durationMs: 60000 },
        { partId: 'part-2', label: 'P2 返场', durationMs: 65000 },
      ],
      queueItems: [{ videoId: 'video', partId: 'part', title: 'Video', authorName: 'Author', durationMs: 60000 }],
      currentQueueIndex: 0,
      autoNextTarget: { videoId: 'next-video', title: '下一首现场', authorName: 'Band' },
      autoNextSeconds: 3,
    },
    global: { stubs: { WebVideoSurface: true, DanmakuOverlay: true } },
    attachTo: document.body,
  })

  // Timeline A-B loop highlight and A/B markers + top pills
  expect(view.find('.timeline-loop-range').exists()).toBe(true)
  expect(view.findAll('.timeline-marker')).toHaveLength(2)
  expect(view.find('[aria-label="管理区间循环"]').text()).toContain('A-B')
  expect(view.find('[aria-label="管理定时关闭"]').text()).toContain('14:52')

  // SubtitleOverlay visible while audioFocusMode is false
  expect(view.find('.subtitle-overlay').text()).toBe('风吹过操场')

  // Auto-next pill actions
  expect(view.find('.auto-next-pill').text()).toContain('即将播放：下一首现场 (3s)')
  await view.find('.auto-next-pill .pill-btn.primary').trigger('click')
  expect(view.emitted('confirmAutoNext')).toHaveLength(1)
  await view.findAll('.auto-next-pill .pill-btn')[1]!.trigger('click')
  expect(view.emitted('cancelAutoNext')).toHaveLength(1)

  // Open 3-group Hub and check all groups
  await view.get('[aria-label="播放器设置"]').trigger('click')
  expect(view.text()).toContain('音效与插件')
  expect(view.text()).toContain('扩展与工具')
  expect(view.text()).toContain('播放与弹幕')

  // Full 6 speeds
  await view.get('[aria-label="播放速度"]').trigger('click')
  expect(view.findAll('[role="option"]').map((o) => o.text())).toEqual(['0.5×', '0.75×', '1×', '1.25×', '1.5×', '2×'])
  await view.findAll('[role="option"]')[1]!.trigger('click')
  expect(view.emitted('rate')).toEqual([[0.75]])

  // Danmaku quick toggle and panel
  await view.get('[aria-label="开关弹幕"]').trigger('click')
  expect(view.emitted('toggleDanmaku')).toHaveLength(1)
  await view.get('[aria-label="返回设置列表"]').trigger('click')
  await view.get('[aria-label="弹幕设置"]').trigger('click')
  expect(view.text()).toContain('共 2 条弹幕')

  // Loop + Bookmarks panel
  await view.get('[aria-label="返回设置列表"]').trigger('click')
  await view.get('[aria-label="区间循环"]').trigger('click')
  expect(view.text()).toContain('已循环 2 次')
  expect(view.text()).toContain('副歌')
  await view.get('.bookmark-input').setValue('桥段')
  await view.get('.bookmark-form').trigger('submit')
  expect(view.emitted('saveBookmark')).toEqual([['桥段']])
  await view.get('.bookmark-apply').trigger('click')
  expect(view.emitted('applyBookmark')?.[0]?.[0]).toMatchObject({ id: 'bm-1' })
  await view.get('[aria-label="删除书签 副歌"]').trigger('click')
  expect(view.emitted('removeBookmark')).toEqual([['bm-1']])

  // Sleep Timer panel
  await view.get('[aria-label="返回设置列表"]').trigger('click')
  await view.get('[aria-label="定时关闭"]').trigger('click')
  expect(view.text()).toContain('将在 14:52 后渐弱暂停')
  await view.findAll('.sleep-option').find((o) => o.text().includes('30 分钟'))!.trigger('click')
  expect(view.emitted('selectSleepPreset')).toEqual([[30]])

  // Subtitles & Lyrics panel
  await view.get('[aria-label="返回设置列表"]').trigger('click')
  await view.get('[aria-label="字幕"]').trigger('click')
  await view.get('.cue-seek-btn').trigger('click')
  expect(view.emitted('seek')).toEqual([[8000]])
  await view.get('.cue-loop-btn').trigger('click')
  expect(view.emitted('toggleCueLoop')?.[0]?.[0]).toMatchObject({ text: '风吹过操场' })

  // Queue panel
  await view.get('[aria-label="返回设置列表"]').trigger('click')
  await view.get('[aria-label="播放队列"]').trigger('click')
  expect(view.text()).toContain('分 P (2)')
  await view.get('[aria-label="切换播放模式"]').trigger('click')
  expect(view.emitted('cyclePlayMode')).toHaveLength(1)

  view.unmount()
})

it('switches cleanly between SubtitleOverlay and AudioFocusStage with clickable 返回视频 exit (UXO #1)', async () => {
  const view = mount(PlayerView, {
    props: {
      ...props,
      showSubtitles: true,
      audioFocusMode: false,
      activeSubtitleText: '副歌高潮部分',
      posterUrl: 'mock-cover-1',
    },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })
  expect(view.find('.subtitle-overlay').text()).toBe('副歌高潮部分')
  expect(view.find('.audio-focus-stage').exists()).toBe(false)
  // No floating 纯听 button on video canvas
  expect(view.find('[aria-label="纯听模式"]').exists()).toBe(false)

  // Enable via 1-tap switch inside ··· Hub
  await view.get('[aria-label="播放器设置"]').trigger('click')
  await view.get('[aria-label="纯听省电模式"]').trigger('click')
  await view.setProps({ audioFocusMode: true })
  expect(view.find('.subtitle-overlay').exists()).toBe(false)
  expect(view.find('.audio-focus-stage').exists()).toBe(true)
  expect(view.find('.audio-focus-stage .focus-lyric').text()).toBe('副歌高潮部分')

  // Clicking 返回视频 inside AudioFocusStage emits setAudioFocus(false) without toggling playback
  const exitBtn = view.get('.audio-focus-stage [aria-label="返回视频"]')
  await exitBtn.trigger('click')
  expect(view.emitted('setAudioFocus')?.at(-1)).toEqual([false])
  expect(view.emitted('toggle')).toBeUndefined()
  view.unmount()
})

it('teleports sidebar as a fixed bottom sheet on short inline phone stages (< 300px tall, UXO #1)', async () => {
  const rectSpy = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
    x: 0,
    y: 0,
    left: 0,
    top: 0,
    right: 390,
    bottom: 219,
    width: 390,
    height: 219,
    toJSON: () => ({}),
  })
  const view = mount(PlayerView, {
    props: { ...props, embedded: true, fullscreen: false },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })
  await view.vm.$nextTick()

  await view.get('[aria-label="播放器设置"]').trigger('click')
  const sheet = document.body.querySelector('aside.plugin-panel.is-sheet')
  expect(sheet).not.toBeNull()
  expect(view.element.contains(sheet!)).toBe(false)
  expect(document.body.querySelector('.sidebar-dismiss.is-sheet-backdrop')).not.toBeNull()

  document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
  await view.vm.$nextTick()
  expect(document.body.querySelector('aside.plugin-panel.is-sheet')).toBeNull()

  rectSpy.mockRestore()
  view.unmount()
})

it('uses touch-friendly tap to reveal/hide controls without pausing and double-tap thirds to seek ±10s', async () => {
  vi.useFakeTimers()
  const view = mount(PlayerView, { props, global: { stubs: { WebVideoSurface: true } }, attachTo: document.body })
  const stage = view.get('.stage-surface')
  vi.spyOn(stage.element, 'getBoundingClientRect').mockReturnValue({
    x: 0, y: 0, left: 0, top: 0, right: 900, bottom: 500, width: 900, height: 500, toJSON: () => ({}),
  })
  const touchTap = async (clientX: number, clientY = 250) => {
    for (const type of ['pointerdown', 'pointerup'] as const) {
      const ev = new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY })
      Object.defineProperty(ev, 'pointerType', { value: 'touch' })
      stage.element.dispatchEvent(ev)
    }
    await view.vm.$nextTick()
  }

  await vi.advanceTimersByTimeAsync(2500)
  expect(view.classes()).toContain('controls-hidden')

  await touchTap(450)
  await stage.trigger('click')
  expect(view.classes()).not.toContain('controls-hidden')
  expect(view.emitted('toggle')).toBeUndefined()

  await vi.advanceTimersByTimeAsync(350)
  await touchTap(450)
  await vi.advanceTimersByTimeAsync(250)
  expect(view.classes()).toContain('controls-hidden')
  expect(view.emitted('toggle')).toBeUndefined()

  await vi.advanceTimersByTimeAsync(350)
  await touchTap(450)
  await vi.advanceTimersByTimeAsync(350)
  await touchTap(800)
  await vi.advanceTimersByTimeAsync(120)
  await touchTap(800)
  expect(view.emitted('seek')).toEqual([[20000]])
  expect(view.find('.hud-toast').text()).toBe('快进 10s')

  await vi.advanceTimersByTimeAsync(350)
  await touchTap(100)
  await vi.advanceTimersByTimeAsync(120)
  await touchTap(100)
  expect(view.emitted('seek')).toEqual([[20000], [0]])
  expect(view.find('.hud-toast').text()).toBe('快退 10s')

  await vi.advanceTimersByTimeAsync(500)
  await stage.trigger('click')
  expect(view.emitted('toggle')).toHaveLength(1)

  view.unmount()
  expect(vi.getTimerCount()).toBe(0)
})

it('never freezes seekPhase on external epoch jump, pending timeout, or orphaned pointerup (UXO P0-4)', async () => {
  vi.useFakeTimers()
  const view = mount(PlayerView, { props, global: { stubs: { WebVideoSurface: true } }, attachTo: document.body })
  const slider = view.get('[aria-label="播放进度"]')

  await slider.trigger('pointerdown')
  ;(slider.element as HTMLInputElement).value = '40000'
  await slider.trigger('input')
  await slider.trigger('change')
  expect((slider.element as HTMLInputElement).value).toBe('40000')
  await view.setProps({ epoch: 2, session: { ...session, positionMs: 5000, positionLabel: '0:05' } })
  expect((slider.element as HTMLInputElement).value).toBe('5000')

  await slider.trigger('pointerdown')
  ;(slider.element as HTMLInputElement).value = '48000'
  await slider.trigger('input')
  await slider.trigger('change')
  expect((slider.element as HTMLInputElement).value).toBe('48000')
  await vi.advanceTimersByTimeAsync(1250)
  expect((slider.element as HTMLInputElement).value).toBe('5000')

  await slider.trigger('pointerdown')
  ;(slider.element as HTMLInputElement).value = '30000'
  await slider.trigger('input')
  expect((slider.element as HTMLInputElement).value).toBe('30000')
  window.dispatchEvent(new Event('pointerup'))
  await vi.advanceTimersByTimeAsync(100)
  expect((slider.element as HTMLInputElement).value).toBe('5000')

  view.unmount()
  expect(vi.getTimerCount()).toBe(0)
})

it('keeps A/B/X/Space shortcuts working inside LoopPanel without blocking playback controls (UXO P1-2)', async () => {
  const view = mount(PlayerView, {
    props: { ...props, danmakuCount: 5, authenticated: true },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })
  await view.get('[aria-label="播放器设置"]').trigger('click')
  await view.get('[aria-label="区间循环"]').trigger('click')
  await view.trigger('keydown', { key: 'a' })
  await view.trigger('keydown', { key: 'b' })
  await view.trigger('keydown', { key: 'x' })
  await view.trigger('keydown', { key: ' ' })
  expect(view.emitted('setLoopA')).toHaveLength(1)
  expect(view.emitted('setLoopB')).toHaveLength(1)
  expect(view.emitted('clearLoop')).toHaveLength(1)
  expect(view.emitted('toggle')).toHaveLength(1)
  view.unmount()
})

it('hides duplicate back button and title when embedded inline, showing them in fullscreen (UXO P1-3)', async () => {
  const view = mount(PlayerView, {
    props: { ...props, embedded: true, fullscreen: false },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })
  expect(view.find('.overlay-top [aria-label="返回"]').exists()).toBe(false)
  expect(view.find('.overlay-top .top-title').exists()).toBe(false)

  await view.setProps({ fullscreen: true })
  expect(view.find('.overlay-top [aria-label="返回"]').exists()).toBe(true)
  expect(view.find('.overlay-top .top-title').text()).toContain('Video')
  view.unmount()
})

it('hosts DanmakuComposer inside DanmakuPanel (never floating over video) with shortcut isolation and draft restore', async () => {
  vi.useFakeTimers()
  const view = mount(PlayerView, {
    props: {
      ...props,
      fullscreen: true,
      showDanmaku: true,
      authenticated: true,
      danmakuRestoreDraft: null,
    },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })

  // Zero floating composer over video canvas
  expect(view.find('.overlay-controls .danmaku-composer').exists()).toBe(false)

  // Open Danmaku panel via ··· Hub
  await view.get('[aria-label="播放器设置"]').trigger('click')
  await view.get('[aria-label="弹幕设置"]').trigger('click')

  const input = view.get('.danmaku-composer .composer-input')
  await input.trigger('focusin')
  await vi.advanceTimersByTimeAsync(4000)
  expect(view.classes()).not.toContain('controls-hidden')

  await input.trigger('keydown', { key: ' ' })
  expect(view.emitted('toggle')).toBeUndefined()

  await input.setValue('神仙翻唱！')
  await view.get('.danmaku-composer [aria-label="发送弹幕"]').trigger('click')
  expect(view.emitted('sendDanmaku')).toEqual([[{ text: '神仙翻唱！', color: '#FFFFFF', mode: 1 }]])
  expect((input.element as HTMLInputElement).value).toBe('')

  await view.setProps({ danmakuRestoreDraft: { token: 1, text: '神仙翻唱！' } })
  expect((input.element as HTMLInputElement).value).toBe('神仙翻唱！')

  view.unmount()
  expect(vi.getTimerCount()).toBe(0)
})

it('renders pure Frame-05 minimalism by default: zero floating ?/纯听, zero danmaku/CC buttons, gated D/C/? shortcuts', async () => {
  const view = mount(PlayerView, {
    props: { ...props, embedded: true, fullscreen: false },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })

  // 0 floating top icons on default embedded canvas
  expect(view.find('.overlay-top').exists()).toBe(false)
  expect(view.find('[aria-label="快捷键"]').exists()).toBe(false)
  expect(view.find('[aria-label="纯听模式"]').exists()).toBe(false)
  expect(view.find('.danmaku-composer').exists()).toBe(false)

  // 0 danmaku/CC buttons by default -> only 5 serene Frame-05 controls
  expect(view.find('[aria-label="开关弹幕"]').exists()).toBe(false)
  expect(view.find('[aria-label="开关字幕"]').exists()).toBe(false)
  expect(view.find('[aria-label="暂停"]').exists()).toBe(true)
  expect(view.find('[aria-label="静音"]').exists()).toBe(true)
  expect(view.find('[aria-label="播放器设置"]').exists()).toBe(true)
  expect(view.find('[aria-label="全屏"]').exists()).toBe(true)

  // D, C, ? safely no-op when disabled / removed
  await view.trigger('keydown', { key: 'd' })
  await view.trigger('keydown', { key: 'c' })
  await view.trigger('keydown', { key: '?', shiftKey: true })
  expect(view.emitted('toggleDanmaku')).toBeUndefined()
  expect(view.emitted('toggleSubtitles')).toBeUndefined()

  // Hub hides danmaku & subtitle rows by default while keeping 纯听省电模式 1-tap accessible
  await view.get('[aria-label="播放器设置"]').trigger('click')
  expect(view.find('[aria-label="弹幕设置"]').exists()).toBe(false)
  expect(view.find('[aria-label="字幕"]').exists()).toBe(false)
  expect(view.find('[aria-label="纯听省电模式"]').exists()).toBe(true)

  // Toggling showDanmaku & showSubtitles ON dynamically restores controls and Hub rows
  await view.setProps({ showDanmaku: true, showSubtitles: true })
  expect(view.find('[aria-label="开关弹幕"]').exists()).toBe(true)
  expect(view.find('[aria-label="开关字幕"]').exists()).toBe(true)
  expect(view.find('[aria-label="弹幕设置"]').exists()).toBe(true)
  expect(view.find('[aria-label="字幕"]').exists()).toBe(true)

  view.unmount()
})

it('closes open sidebar and never teleports bottom sheet when covered inside 1x1 background dock (Blocker #3)', async () => {
  let height = 219
  const rectSpy = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(() => ({
    x: 0,
    y: 0,
    left: 0,
    top: 0,
    right: 390,
    bottom: height,
    width: 390,
    height,
    toJSON: () => ({}),
  }))

  const view = mount(PlayerView, {
    props: { ...props, embedded: true, fullscreen: false, covered: false },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })
  await view.vm.$nextTick()

  // Open bottom sheet while active on short phone stage
  await view.get('[aria-label="播放器设置"]').trigger('click')
  expect(document.body.querySelector('aside.plugin-panel.is-sheet')).not.toBeNull()
  expect(document.body.querySelector('.sidebar-dismiss.is-sheet-backdrop')).not.toBeNull()

  // Leaving watch page parks player into 1x1 background dock (covered=true, containerHeight=1)
  height = 1
  await view.setProps({ covered: true })
  await view.vm.$nextTick()
  expect(document.body.querySelector('aside.plugin-panel.is-sheet')).toBeNull()
  expect(document.body.querySelector('.sidebar-dismiss.is-sheet-backdrop')).toBeNull()
  expect(view.find('[role=dialog]').exists()).toBe(false)

  rectSpy.mockRestore()
  view.unmount()
})

it('restores exact savedVolume when selectSleepPreset(0) aborts a mid-fade sleep timer (Blocker #1 & #2)', async () => {
  vi.useFakeTimers()
  vi.setSystemTime(new Date('2026-12-12T23:00:00Z'))
  const { createPinia, setActivePinia } = await import('pinia')
  const { useSleepTimerController } = await import('@/pages/player/hooks/useSleepTimerController')
  const { useSleepTimerStore } = await import('@/stores/sleepTimer')
  setActivePinia(createPinia())

  let currentVolume = 0.85
  const restored: number[] = []
  let controller!: ReturnType<typeof useSleepTimerController>
  const Host = defineComponent({
    setup() {
      controller = useSleepTimerController({
        isPlaying: () => true,
        getVolume: () => currentVolume,
        async applyFadeVolume(v) {
          currentVolume = v
        },
        async restoreVolume(v) {
          currentVolume = v
          restored.push(v)
        },
        async pausePlayback() {},
        notify() {},
      })
      return () => null
    },
  })
  const host = mount(Host)
  const sleepStore = useSleepTimerStore()
  try {
    controller.selectPreset(15)
    // Advance into the final 5-second fade window
    await vi.advanceTimersByTimeAsync(15 * 60_000 - 2_000)
    expect(sleepStore.fading).toBe(true)
    expect(currentVolume).toBeLessThan(0.85)

    // Dismissing MiniPlayer calls selectSleepPreset(0) before player.replace(null)
    controller.selectPreset(0)
    expect(sleepStore.mode).toBe('off')
    expect(sleepStore.fading).toBe(false)
    expect(currentVolume).toBe(0.85)
    expect(restored).toEqual([0.85])
  } finally {
    host.unmount()
    expect(vi.getTimerCount()).toBe(0)
    vi.useRealTimers()
  }
})

it('renders ugc_season section switcher and episodes inside PlayerQueuePanel while preserving Sprint 3.5 minimalist stage (Sprint 4)', async () => {
  const season = {
    seasonId: 9765160,
    title: '深夜不插电合集',
    coverId: 'cover-season',
    epCount: 3,
    sections: [
      {
        sectionId: 501,
        title: '第一辑：木吉他篇',
        episodes: [
          { epId: 1, aid: 101, videoId: 'video', partId: 'part', title: '晴天 · 不插电', durationMs: 268_000, coverId: 'c1' },
          { epId: 2, aid: 102, videoId: 'video-2', partId: 'part-2', title: '夜曲 · 室内乐', durationMs: 219_000, coverId: 'c2' },
        ],
      },
      {
        sectionId: 502,
        title: '第二辑：钢琴篇',
        episodes: [
          { epId: 3, aid: 103, videoId: 'video-3', partId: 'part-3', title: '搁浅 · 钢琴独奏', durationMs: 243_000, coverId: 'c3' },
        ],
      },
    ],
  }

  const view = mount(PlayerView, {
    props: {
      ...props,
      embedded: true,
      season,
      parts: [{ partId: 'part-1', label: 'P1', durationMs: 268_000 }],
      queueItems: [],
    },
    global: { stubs: { WebVideoSurface: true } },
  })

  // Sprint 3.5 minimalist invariants remain 100% intact
  expect(view.find('.shortcut-help-btn').exists()).toBe(false)
  expect(view.find('.audio-focus-btn').exists()).toBe(false)
  expect(view.find('[aria-label="开关弹幕"]').exists()).toBe(false)
  expect(view.find('[aria-label="开关字幕"]').exists()).toBe(false)

  // Open Hub -> 合集与队列
  await view.get('[aria-label="播放器设置"]').trigger('click')
  expect(view.get('[aria-label="播放队列"]').text()).toContain('合集 · 3 集')
  await view.get('[aria-label="播放队列"]').trigger('click')

  // Single-part + empty queue omits sub-tab bar and shows Season directly
  expect(view.find('[role="tablist"]').exists()).toBe(false)
  expect(view.text()).toContain('深夜不插电合集')
  expect(view.text()).toContain('1 / 3')
  const epRows = view.findAll('[aria-label="合集剧集"] [role="option"]')
  expect(epRows).toHaveLength(2)
  expect(epRows[0]!.attributes('aria-selected')).toBe('true')

  // Clicking episode emits selectSeasonEpisode; clicking 加入队列 emits enqueueSeason
  await epRows[1]!.trigger('click')
  expect(view.emitted('selectSeasonEpisode')?.[0]?.[0]).toMatchObject({ videoId: 'video-2', partId: 'part-2' })

  await view.get('[aria-label="合集加入队列"]').trigger('click')
  expect(view.emitted('enqueueSeason')?.[0]?.[0]).toMatchObject({ seasonId: 9765160 })

  // Switching section via <UiSelect> updates visible episodes to Section 2
  const sectionSelect = view.get('[aria-label="合集分节"]')
  ;(sectionSelect.element as HTMLElement & { value: string }).value = '502'
  await sectionSelect.trigger('change')
  const sec2Rows = view.findAll('[aria-label="合集剧集"] [role="option"]')
  expect(sec2Rows).toHaveLength(1)
  expect(sec2Rows[0]!.text()).toContain('搁浅 · 钢琴独奏')

  // Switching to multi-part shows compact borderless sub-tabs (合集 / 分 P / 播放队列)
  await view.setProps({
    parts: [
      { partId: 'part-1', label: '上', durationMs: 120_000 },
      { partId: 'part-2', label: '下', durationMs: 120_000 },
    ],
  })
  expect(view.findAll('[role="tablist"] [role="tab"]').map((t) => t.text())).toEqual(['合集(3)', '分 P(2)', '播放队列(0)'])

  view.unmount()
})

it('omits Similar Radio controls in PlayerQueuePanel and · 电台 badge in MiniPlayerBar while keeping neutral copy (CUT-12 & REF-04)', async () => {
  const view = mount(PlayerView, {
    props: {
      ...props,
      embedded: true,
      queueItems: [
        { videoId: 'video-1', partId: 'part-1', title: '晴天 Live', authorName: '深夜现场', durationMs: 180_000 },
      ],
      currentQueueIndex: 0,
    },
    global: { stubs: { WebVideoSurface: true } },
  })

  await view.get('[aria-label="播放器设置"]').trigger('click')
  // CUT-04: no redundant 扩展与工具 wrapper row
  expect(view.find('button[aria-label="扩展与工具"]').exists()).toBe(false)
  await view.get('[aria-label="播放队列"]').trigger('click')
  expect(view.find('[aria-label="开启相似电台"]').exists()).toBe(false)
  expect(view.find('[data-testid="player-radio-banner"]').exists()).toBe(false)
  view.unmount()

  const mini = mount(MiniPlayerBar, {
    props: {
      session: {
        sessionId: 's-mini',
        videoId: 'video-1',
        partId: 'part-1',
        title: '深夜木吉他独奏',
        authorName: '创作者测试',
        durationMs: 180_000,
        positionMs: 42_000,
        playing: true,
        quality: 80,
      },
      canNext: true,
      sleepTimerMode: 'countdown',
      sleepTimerFormatted: '14:52',
    },
  })
  expect(mini.find('.mini-radio-meta').exists()).toBe(false)
  expect(mini.find('[aria-label="下一个"]').exists()).toBe(true)
  expect(mini.find('.mini-sleep-meta').text()).toContain('14:52')
  mini.unmount()
})

it('supports ±0.05× micro-speed stepper, 1.00× reset readout, and 2×4 speed grid in LoopPanel (Sprint 7 UXO #3)', async () => {
  const panel = mount(LoopPanel, {
    props: {
      loopA: null,
      loopB: null,
      loopCount: 0,
      positionMs: 12_000,
      durationMs: 180_000,
      rate: 0.85,
    },
  })

  expect(panel.findAll('.speed-tab').map((b) => b.text())).toEqual([
    '0.5×',
    '0.6×',
    '0.75×',
    '0.8×',
    '0.9×',
    '1.0×',
    '1.25×',
    '1.5×',
  ])
  expect(panel.get('[data-testid="speed-readout-reset"]').text()).toBe('0.85×')

  await panel.get('[data-testid="speed-step-down"]').trigger('click')
  await panel.get('[data-testid="speed-step-up"]').trigger('click')
  await panel.get('[data-testid="speed-readout-reset"]').trigger('click')
  await panel.findAll('.speed-tab')[1]!.trigger('click')

  expect(panel.emitted('rate')).toEqual([[0.8], [0.9], [1], [0.6]])

  await panel.setProps({ rate: 0.25 })
  expect((panel.get('[data-testid="speed-step-down"]').element as HTMLButtonElement).disabled).toBe(true)

  await panel.setProps({ rate: 2 })
  expect((panel.get('[data-testid="speed-step-up"]').element as HTMLButtonElement).disabled).toBe(true)

  panel.unmount()
})

it('gates HTML5 drag behind fine-pointer matchMedia, toggles 排序/完成 reorder controls, and supports Alt+Arrow moves (Sprint 7 UXO #5)', async () => {
  const originalMatchMedia = window.matchMedia
  const mockMatchMedia = (finePointer: boolean) =>
    vi.fn().mockImplementation((query: string) => ({
      matches: query.includes('pointer: fine') ? finePointer : false,
      media: query,
      onchange: null,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      addListener: vi.fn(),
      removeListener: vi.fn(),
      dispatchEvent: vi.fn(),
    }))

  const queueItems = [
    { videoId: 'BV1a', partId: 'p1', title: '曲目一', authorName: 'UP 1', durationMs: 120_000 },
    { videoId: 'BV1b', partId: 'p2', title: '曲目二', authorName: 'UP 2', durationMs: 150_000 },
    { videoId: 'BV1c', partId: 'p3', title: '曲目三', authorName: 'UP 3', durationMs: 180_000 },
  ]

  try {
    // 1. Touch / coarse pointer: draggable MUST be false so scroll/swipe never collide
    window.matchMedia = mockMatchMedia(false)
    const touchPanel = mount(PlayerQueuePanel, {
      props: {
        queueItems,
        currentQueueIndex: 0,
        playMode: 'order',
        autoNext: true,
      },
    })

    expect(touchPanel.findAll('.queue-row')[0]!.attributes('draggable')).toBe('false')
    expect(touchPanel.find('.clear-link').exists()).toBe(true)
    expect(touchPanel.find('[aria-label="进入队列排序模式"]').text()).toBe('排序')

    // Enter 排序 mode -> hides 清空 & 移出队列, reveals ↑ / ↓ buttons
    await touchPanel.get('[aria-label="进入队列排序模式"]').trigger('click')
    expect(touchPanel.get('[aria-label="完成队列排序"]').text()).toBe('完成')
    expect(touchPanel.find('.clear-link').exists()).toBe(false)
    expect(touchPanel.find('[aria-label="移出队列"]').exists()).toBe(false)
    expect((touchPanel.get('[aria-label="上移 曲目一"]').element as HTMLButtonElement).disabled).toBe(true)
    expect((touchPanel.get('[aria-label="下移 曲目三"]').element as HTMLButtonElement).disabled).toBe(true)

    await touchPanel.get('[aria-label="下移 曲目一"]').trigger('click')
    await nextTick()
    expect(touchPanel.emitted('moveQueueItem')).toEqual([[0, 1]])
    expect(touchPanel.get('[aria-live="polite"]').text()).toBe('已移至第 2 位')
    touchPanel.unmount()

    // 2. Desktop fine pointer: draggable is true at rest and Alt+ArrowDown moves focused row
    window.matchMedia = mockMatchMedia(true)
    const desktopPanel = mount(PlayerQueuePanel, {
      props: {
        queueItems,
        currentQueueIndex: 0,
        playMode: 'order',
        autoNext: true,
      },
    })

    expect(desktopPanel.findAll('.queue-row')[0]!.attributes('draggable')).toBe('true')
    await desktopPanel.findAll('.queue-select')[0]!.trigger('keydown', { key: 'ArrowDown', altKey: true })
    expect(desktopPanel.emitted('moveQueueItem')).toEqual([[0, 1]])
    desktopPanel.unmount()
  } finally {
    window.matchMedia = originalMatchMedia
  }
})

it('renders dormant restored MiniPlayerBar without sleep button and forwards @move-queue-item from drawer (Sprint 7 UXO #5)', async () => {
  const proto = HTMLDialogElement.prototype as HTMLDialogElement & {
    showModal?: () => void
    close?: () => void
  }
  const origShowModal = proto.showModal
  const origClose = proto.close
  proto.showModal = function () {
    this.setAttribute('open', '')
  }
  proto.close = function () {
    this.removeAttribute('open')
  }

  const mini = mount(MiniPlayerBar, {
    props: {
      dormant: true,
      posterUrl: 'http://127.0.0.1:4100/cover/restored-1',
      session: {
        sessionId: 'dormant-queue',
        videoId: 'BV1a',
        partId: 'p1',
        title: '上次曲目一',
        authorName: '木吉他现场',
        durationMs: 180_000,
        positionMs: 0,
        playing: false,
        quality: 80,
      },
      queueItems: [
        { videoId: 'BV1a', partId: 'p1', title: '上次曲目一', authorName: '木吉他现场', durationMs: 180_000 },
        { videoId: 'BV1b', partId: 'p2', title: '上次曲目二', authorName: '钢琴现场', durationMs: 210_000 },
      ],
      currentQueueIndex: 0,
      playMode: 'order',
      autoNext: true,
      canNext: true,
    },
  })

  expect(mini.find('[data-dormant="true"]').exists()).toBe(true)
  const coverImg = mini.find('.mini-cover img')
  expect(coverImg.exists()).toBe(true)
  expect(coverImg.attributes('src')).toBe('http://127.0.0.1:4100/cover/restored-1')
  expect(coverImg.attributes('loading')).toBe('lazy')
  expect(mini.find('.mini-dormant-meta').text()).toBe('· 上次队列')
  expect(mini.find('[aria-label="播放"]').exists()).toBe(true)
  expect(mini.find('.mini-sleep-btn').exists()).toBe(false)

  // Open restored queue drawer directly and reorder item 0 -> 1
  await mini.get('[aria-label="播放队列"]').trigger('click')
  await mini.get('[aria-label="进入队列排序模式"]').trigger('click')
  await mini.get('[aria-label="下移 上次曲目一"]').trigger('click')
  expect(mini.emitted('moveQueueItem')).toEqual([[0, 1]])

  await mini.get('[aria-label="关闭迷你播放器"]').trigger('click')
  expect(mini.emitted('close')).toHaveLength(1)
  mini.unmount()
  proto.showModal = origShowModal
  proto.close = origClose
})

it('renders SubtitleLyricsPanel quick-search inside PlayerView subtitles drawer with 2-stage Escape (Sprint 7 S7-UXO-1 & Blocker #1)', async () => {
  const cues20 = Array.from({ length: 20 }, (_, i) => ({
    index: i,
    fromMs: (i + 1) * 3_000,
    toMs: (i + 1) * 3_000 + 2_500,
    text: i % 5 === 0 ? `星光照亮第 ${i + 1} 句` : `普通字幕行 ${i + 1}`,
  }))
  const tracks = [
    { id: 'tr-zh', lan: 'zh-CN', lanDoc: '中文', isAi: false, subtitleUrl: 'https://mock/zh.json' },
  ]

  // 2. PlayerView sidebar === subtitles: 1st Escape clears query without closing drawer; 2nd Escape closes drawer
  const view = mount(PlayerView, {
    props: {
      ...props,
      embedded: true,
      showSubtitles: true,
      subtitleTracks: tracks,
      subtitleCues: cues20,
      subtitleActiveTrackId: 'tr-zh',
      subtitleStatus: 'ready',
      subtitleCuesStatus: 'ready',
      subtitleEnabled: true,
      activeCueIndex: 0,
    },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })

  await view.get('[aria-label="播放器设置"]').trigger('click')
  await view.get('[aria-label="字幕"]').trigger('click')
  expect(view.find('aside.plugin-panel').exists()).toBe(true)
  expect(view.find('[data-testid="lyrics-search-row"]').exists()).toBe(true)

  const searchInput = view.get('[data-testid="lyrics-search-input"]')
  await searchInput.setValue('星光')
  expect(view.get('[data-testid="lyrics-match-count"]').text()).toBe('4/20')

  // 1st Escape: clears searchQuery and keeps aside.plugin-panel OPEN
  await searchInput.trigger('keydown', { key: 'Escape' })
  expect((searchInput.element as HTMLInputElement).value).toBe('')
  expect(view.find('aside.plugin-panel').exists()).toBe(true)

  // 2nd Escape (with empty query): bubbles cleanly to onPanelKeydown and closes drawer
  await searchInput.trigger('keydown', { key: 'Escape' })
  expect(view.find('aside.plugin-panel').exists()).toBe(false)

  view.unmount()
})

it('gates >=15 parts & season filters with canonical ID dispatch, Escape-bubble guard, and WatchQueue dedupe (Sprint 8 UXO #5)', async () => {
  const makeParts = (count: number) =>
    Array.from({ length: count }, (_, i) => ({
      partId: `part-${i + 1}`,
      label: i === 14 ? '安可压轴演出' : `章节 ${i + 1}`,
      durationMs: 120_000 + i * 1_000,
    }))
  const makeSeason = (count: number) => ({
    seasonId: 8801,
    title: '超长现场合集',
    coverId: '',
    epCount: count,
    sections: [
      {
        sectionId: 1,
        title: '主辑',
        episodes: Array.from({ length: count }, (_, i) => ({
          epId: i + 1,
          aid: 9000 + i,
          videoId: `BV1ep${String(i + 1).padStart(2, '0')}`,
          partId: `sp-${i + 1}`,
          title: i === 14 ? '终章合唱 Live' : `合集曲目 ${i + 1}`,
          durationMs: 180_000,
          coverId: '',
        })),
      },
    ],
  })

  // 1. PlayerQueuePanel: 0 DOM for 14 parts/episodes; filter renders at 15 and dispatches canonical partId / episode
  const pqp14 = mount(PlayerQueuePanel, {
    props: {
      season: makeSeason(14),
      parts: makeParts(14),
      activeVideoId: 'BV1ep01',
      activePartId: 'part-1',
      queueItems: [],
      currentQueueIndex: -1,
      playMode: 'order',
      autoNext: true,
    },
  })
  expect(pqp14.find('[data-testid="season-filter-row"]').exists()).toBe(false)
  expect(pqp14.find('[data-testid="parts-filter-row"]').exists()).toBe(false)
  pqp14.unmount()

  const pqp15 = mount(PlayerQueuePanel, {
    props: {
      season: makeSeason(15),
      parts: makeParts(15),
      activeVideoId: 'BV1ep01',
      activePartId: 'part-1',
      queueItems: [],
      currentQueueIndex: -1,
      playMode: 'order',
      autoNext: true,
    },
  })
  expect(pqp15.find('[data-testid="season-filter-row"]').exists()).toBe(true)
  await pqp15.get('[data-testid="season-filter-input"]').setValue('终章')
  const seasonRows = pqp15.findAll('.season-row')
  expect(seasonRows).toHaveLength(1)
  expect(seasonRows[0]!.text()).toContain('15')
  await seasonRows[0]!.trigger('click')
  expect(pqp15.emitted('selectSeasonEpisode')?.[0]?.[0]).toMatchObject({ videoId: 'BV1ep15' })

  // Switch to Parts sub-tab and filter by "p15"
  await pqp15.findAll('[role="tab"]')[1]!.trigger('click')
  expect(pqp15.find('[data-testid="parts-filter-row"]').exists()).toBe(true)
  await pqp15.get('[data-testid="parts-filter-input"]').setValue('p15')
  const partRows = pqp15.findAll('.list-row')
  expect(partRows).toHaveLength(1)
  expect(partRows[0]!.text()).toContain('P15')
  await partRows[0]!.trigger('click')
  expect(pqp15.emitted('selectPart')?.[0]).toEqual(['part-15'])
  pqp15.unmount()

  // 2. PlayerView Escape-bubble guard inside parts filter (1st Escape clears filter, 2nd closes drawer)
  const pv = mount(PlayerView, {
    props: {
      ...props,
      embedded: true,
      parts: makeParts(15),
      queueItems: [],
      currentQueueIndex: -1,
    },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })
  await pv.get('[aria-label="播放器设置"]').trigger('click')
  await pv.get('[aria-label="播放队列"]').trigger('click')
  const pvFilter = pv.get('[data-testid="parts-filter-input"]')
  await pvFilter.setValue('压轴')
  await pvFilter.trigger('keydown', { key: 'Escape' })
  expect((pvFilter.element as HTMLInputElement).value).toBe('')
  expect(pv.find('aside.plugin-panel').exists()).toBe(true)
  await pvFilter.trigger('keydown', { key: 'Escape' })
  expect(pv.find('aside.plugin-panel').exists()).toBe(false)
  pv.unmount()

  // 3. WatchQueuePanel: 0 DOM < 15, filters at 15, dispatches canonical partId, and removes duplicate .queue-progress
  const pinia = createPinia()
  setActivePinia(pinia)
  const queueStore = useQueueStore(pinia)
  queueStore.setQueue(
    [
      { videoId: 'BV1q1', partId: 'p1', title: '曲目 1', authorName: 'UP', durationMs: 120_000 },
      { videoId: 'BV1q2', partId: 'p2', title: '曲目 2', authorName: 'UP', durationMs: 120_000 },
    ],
    0,
  )
  const wqp = mount(WatchQueuePanel, {
    props: {
      videoId: 'BV1q1',
      parts: makeParts(15).map((pt) => ({ partId: pt.partId, label: pt.label, durationLabel: '2:00' })),
      activePartId: 'part-1',
    },
    global: {
      plugins: [pinia],
      provide: { [SERVICES_KEY as symbol]: { settings: { update: vi.fn() }, catalog: { related: vi.fn() } } },
    },
  })
  expect(wqp.find('[data-testid="parts-filter-row"]').exists()).toBe(true)
  await wqp.get('[data-testid="parts-filter-input"]').setValue('安可')
  await wqp.findAll('.part-row')[0]!.trigger('click')
  expect(wqp.emitted('playPart')?.[0]).toEqual(['part-15'])

  // Tabbed mode shows .queue-progress (1/2) in toolbar; queue-only mode omits it so header 1/2 is never duplicated
  await wqp.findAll('[role="tab"]')[1]!.trigger('click')
  expect(wqp.get('.queue-progress').text()).toBe('1/2')
  await wqp.setProps({ parts: [{ partId: 'part-1', label: 'P1', durationLabel: '2:00' }] })
  expect(wqp.get('.panel-count').text()).toBe('1/2')
  expect(wqp.find('.queue-progress').exists()).toBe(false)
  wqp.unmount()
})

it('gates SleepTimerPanel end-of-queue by queueLength in PlayerView and deterministically finishes queue in useWebPlayerPage (Sprint 8 UXO #3)', async () => {
  // 1. PlayerView forwards queueLength to SleepTimerPanel (hidden for 1 item, shown for >= 2 items)
  const view = mount(PlayerView, {
    props: {
      ...props,
      embedded: true,
      queueItems: [
        { videoId: 'BV1a', partId: 'p1', title: 'A', authorName: 'UP', durationMs: 60_000 },
      ],
      currentQueueIndex: 0,
    },
    global: { stubs: { WebVideoSurface: true } },
  })
  await view.get('[aria-label="播放器设置"]').trigger('click')
  await view.get('[aria-label="定时关闭"]').trigger('click')
  expect(view.text()).not.toContain('播完当前队列停止')

  await view.setProps({
    queueItems: [
      { videoId: 'BV1a', partId: 'p1', title: 'A', authorName: 'UP', durationMs: 60_000 },
      { videoId: 'BV1b', partId: 'p2', title: 'B', authorName: 'UP', durationMs: 60_000 },
    ],
  })
  expect(view.text()).toContain('播完当前队列停止')
  view.unmount()

  // 2. useWebPlayerPage deterministic end-of-queue: suppresses radio refill, advances track 0 -> track 1 even when autoNext=false & playMode=loop, then stops at track 1!
  vi.useFakeTimers()
  const pinia = createPinia()
  setActivePinia(pinia)
  const playerStore = usePlayerStore(pinia)
  const queueStore = useQueueStore(pinia)
  const settingsStore = useSettingsStore(pinia)
  const subtitlesStore = useSubtitlesStore(pinia)

  playerStore.replace({
    sessionId: 's-eoq',
    videoId: 'BV1t1',
    partId: 'p1',
    title: 'Track 1',
    authorName: 'UP',
    durationMs: 60_000,
    positionMs: 59_000,
    playing: true,
    quality: 80,
  })
  queueStore.setQueue(
    [
      { videoId: 'BV1t1', partId: 'p1', title: 'Track 1', authorName: 'UP', durationMs: 60_000 },
      { videoId: 'BV1t2', partId: 'p2', title: 'Track 2', authorName: 'UP', durationMs: 60_000 },
    ],
    0,
  )
  queueStore.setPlayMode('loop')
  queueStore.setAutoNext(false)

  let snap: Record<string, unknown> = {
    state: 'playing',
    desired: 'playing',
    epoch: 1,
    graphRevision: 0,
    positionMs: 59_000,
    durationMs: 60_000,
    volume: 1,
    rate: 1,
    nodes: [],
    edges: null,
    error: null,
  }
  const relatedSpy = vi.fn().mockResolvedValue([])
  const playSpy = vi.fn(async () => snap)
  const seekSpy = vi.fn(async (ms: number) => ({ ...snap, positionMs: ms }))
  const player = {
    fullscreen: vi.fn(async (fullscreen: boolean) => ({ fullscreen })),
    graph: async () => ({ nodes: [], edges: null }),
    attachVideo: async () => {},
    detachVideo: async () => {},
    pause: async () => ({ ...snap, state: 'paused', desired: 'paused' }),
    open: async () => ({ ...snap, state: 'paused', desired: 'paused' }),
    play: playSpy,
    seek: seekSpy,
    snapshot: vi.fn(async () => snap),
    stop: async () => ({ ...snap, state: 'idle', desired: 'paused' }),
    setVolume: async (v: number) => ({ ...snap, volume: v }),
  }
  const onNavigateVideo = vi.fn()
  let page!: ReturnType<typeof useWebPlayerPage>

  const host = mount(
    defineComponent({
      setup() {
        page = useWebPlayerPage(
          { player, catalog: { related: relatedSpy } } as unknown as NativeServices,
          { onNavigateVideo },
        )
        return () => h('div')
      },
    }),
    { global: { plugins: [pinia] } },
  )

  try {
    await vi.advanceTimersByTimeAsync(1)
    relatedSpy.mockClear()

    // Activate end-of-queue -> suppresses radio refill
    page.actions.selectSleepPreset('end-of-queue')
    expect(page.vm.value.sleepMode).toBe('end-of-queue')
    await vi.advanceTimersByTimeAsync(100)
    expect(relatedSpy).not.toHaveBeenCalled()

    // Track 0 ends -> advances deterministically to Track 1 even though autoNext=false & playMode=loop
    snap = { ...snap, state: 'ended', epoch: 2, positionMs: 60_000 }
    await vi.advanceTimersByTimeAsync(100)
    expect(queueStore.currentIndex).toBe(1)
    expect(onNavigateVideo).toHaveBeenCalledWith('BV1t2', expect.objectContaining({ partId: 'p2' }))
    expect(page.vm.value.sleepMode).toBe('end-of-queue')
    expect(relatedSpy).not.toHaveBeenCalled()

    // Track 1 (last track) ends -> intercepts BEFORE loop replay, pauses cleanly, resets sleepMode to off
    playSpy.mockClear()
    onNavigateVideo.mockClear()
    snap = { ...snap, state: 'ended', epoch: 3, positionMs: 60_000 }
    await vi.advanceTimersByTimeAsync(100)
    expect(page.vm.value.sleepMode).toBe('off')
    expect(page.vm.value.desiredPlaying).toBe(false)
    expect(playSpy).not.toHaveBeenCalled()
    expect(onNavigateVideo).not.toHaveBeenCalled()

    // Bonus check: toggleCueLoop honors subtitlesStore.offsetMs (+500ms shifts [4000,7000] -> [4300,7700])
    settingsStore.setSwitch('showSubtitles', true)
    subtitlesStore.setOffsetMs(500)
    page.actions.toggleCueLoop({ index: 0, fromMs: 4_000, toMs: 7_000, text: '副歌' })
    expect(page.vm.value.loopA).toBe(4_300)
    expect(page.vm.value.loopB).toBe(7_700)
  } finally {
    host.unmount()
    vi.useRealTimers()
  }
})

it('does not hijack Space on focused Hub/control buttons, shifts HUD toast with has-sidebar, and wires ? shortcut (UX1-06, UX1-08, UX1-09)', async () => {
  const openShortcutsSpy = vi.fn()
  window.addEventListener('miaomusic:open-shortcuts', openShortcutsSpy)
  const view = mount(PlayerView, {
    props: { ...props, embedded: true, fullscreen: false },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })
  try {
    // Space on a focused player control button must NOT hijack VOD toggle
    await view.get('[aria-label="静音"]').trigger('keydown', { key: ' ' })
    expect(view.emitted('toggle')).toBeUndefined()

    // Opening Hub adds has-sidebar (for HUD toast shift) and Space on a Hub row must NOT hijack VOD toggle
    await view.get('[aria-label="播放器设置"]').trigger('click')
    expect(view.classes()).toContain('has-sidebar')
    await view.get('[aria-label="分辨率"]').trigger('keydown', { key: ' ' })
    expect(view.emitted('toggle')).toBeUndefined()

    // Pressing ? dispatches miaomusic:open-shortcuts
    window.dispatchEvent(new KeyboardEvent('keydown', { key: '?', shiftKey: true, bubbles: true, cancelable: true }))
    expect(openShortcutsSpy).toHaveBeenCalledTimes(1)
  } finally {
    window.removeEventListener('miaomusic:open-shortcuts', openShortcutsSpy)
    view.unmount()
  }
})

it('UXA-06: uses bottom sheet on narrow portrait viewports even in fullscreen and never activates has-split-panel below 768px', async () => {
  let width = 390
  let height = 844
  const rectSpy = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(() => ({
    x: 0,
    y: 0,
    left: 0,
    top: 0,
    right: width,
    bottom: height,
    width,
    height,
    toJSON: () => ({}),
  }))

  // 1. Narrow portrait fullscreen (390x844): MUST use bottom sheet, NEVER split panel
  const portraitFs = mount(PlayerView, {
    props: { ...props, embedded: false, fullscreen: true },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })
  await portraitFs.vm.$nextTick()
  await portraitFs.get('[aria-label="播放器设置"]').trigger('click')
  expect(document.body.querySelector('aside.plugin-panel.is-sheet')).not.toBeNull()
  expect(portraitFs.classes()).not.toContain('has-split-panel')
  portraitFs.unmount()

  // 2. Medium width fullscreen (720x900): < 768px MUST NOT activate has-split-panel
  width = 720
  height = 900
  const mediumFs = mount(PlayerView, {
    props: { ...props, embedded: false, fullscreen: true },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })
  await mediumFs.vm.$nextTick()
  await mediumFs.get('[aria-label="播放器设置"]').trigger('click')
  expect(mediumFs.classes()).not.toContain('has-split-panel')
  mediumFs.unmount()

  // 3. Desktop fullscreen (1280x720): >= 768px activates has-split-panel cleanly
  width = 1280
  height = 720
  const desktopFs = mount(PlayerView, {
    props: { ...props, embedded: false, fullscreen: true },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })
  await desktopFs.vm.$nextTick()
  await desktopFs.get('[aria-label="播放器设置"]').trigger('click')
  expect(desktopFs.classes()).toContain('has-split-panel')
  desktopFs.unmount()

  rectSpy.mockRestore()
})

it('UXA-09 & UXA-12: hides embedded overlay-top and SubtitleOverlay while sidebar or buffering is active, caps embedded sheet, and keeps total-time visible >= 320px', async () => {
  const rectSpy = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
    x: 0,
    y: 0,
    left: 0,
    top: 0,
    right: 390,
    bottom: 219,
    width: 390,
    height: 219,
    toJSON: () => ({}),
  })
  const view = mount(PlayerView, {
    props: {
      ...props,
      embedded: true,
      fullscreen: false,
      desktopMiniSupported: true,
      showSubtitles: true,
      activeSubtitleText: '测试字幕文本',
      playbackBuffering: false,
    },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })
  try {
    await view.vm.$nextTick()
    // Before sidebar or buffering: overlay-top, SubtitleOverlay, and total-time are rendered
    expect(view.find('.overlay-top').exists()).toBe(true)
    expect(view.find('.subtitle-overlay').text()).toBe('测试字幕文本')
    expect(view.find('.total-time').text()).toContain('1:00')

    // UXA-12: While buffering spinner is active, SubtitleOverlay fades/hides
    await view.setProps({ playbackBuffering: true })
    expect(view.find('.subtitle-overlay').exists()).toBe(false)
    await view.setProps({ playbackBuffering: false })
    expect(view.find('.subtitle-overlay').exists()).toBe(true)

    // UXA-09: Opening sidebar in embedded player hides overlay-top and SubtitleOverlay and marks embedded sheet
    await view.get('[aria-label="播放器设置"]').trigger('click')
    expect(view.find('.overlay-top').exists()).toBe(false)
    expect(view.find('.subtitle-overlay').exists()).toBe(false)
    const sheet = document.body.querySelector('aside.plugin-panel.is-sheet.is-embedded-sheet')
    expect(sheet).not.toBeNull()
  } finally {
    rectSpy.mockRestore()
    view.unmount()
  }
})

it('R2-S1-03 & R2-S1-04: measures embedded stage bottom dynamically for 320x640 phone sheet clearance and fixes typeof window guard', async () => {
  expect(playerViewSource).not.toMatch(/typeof\s+window\s*!==\s*undefined\b/)
  expect(playerViewSource).toContain("typeof window !== 'undefined'")
  expect(playerViewSource).toContain(
    'max-height: min(62dvh, calc(100dvh - var(--embedded-stage-bottom, 18.5rem)));',
  )

  let stageBottom = 284.4
  const rectSpy = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(() => ({
    x: 0,
    y: stageBottom - 180,
    left: 0,
    top: stageBottom - 180,
    right: 320,
    bottom: stageBottom,
    width: 320,
    height: 180,
    toJSON: () => ({}),
  }))

  const view = mount(PlayerView, {
    props: {
      ...props,
      embedded: true,
      fullscreen: false,
    },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })
  try {
    await view.vm.$nextTick()
    await view.get('[aria-label="播放器设置"]').trigger('click')
    await view.vm.$nextTick()

    const sheet = document.body.querySelector<HTMLElement>('aside.plugin-panel.is-sheet.is-embedded-sheet')
    expect(sheet).not.toBeNull()
    expect(sheet!.style.getPropertyValue('--embedded-stage-bottom')).toBe('285px')

    // On viewport resize / topbar shift, --embedded-stage-bottom re-measures cleanly
    stageBottom = 296
    window.dispatchEvent(new Event('resize'))
    await view.vm.$nextTick()
    expect(sheet!.style.getPropertyValue('--embedded-stage-bottom')).toBe('296px')

    // Fullscreen sheet omits --embedded-stage-bottom inline variable
    await view.setProps({ fullscreen: true })
    await view.vm.$nextTick()
    const fsSheet = document.body.querySelector<HTMLElement>('aside.plugin-panel.is-sheet')
    expect(fsSheet).not.toBeNull()
    expect(fsSheet!.style.getPropertyValue('--embedded-stage-bottom')).toBe('')
  } finally {
    rectSpy.mockRestore()
    view.unmount()
  }
})
