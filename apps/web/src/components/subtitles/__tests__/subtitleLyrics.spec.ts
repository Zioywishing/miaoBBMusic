import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { nextTick } from 'vue'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import SubtitleLyricsPanel from '@/components/subtitles/SubtitleLyricsPanel.vue'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { useSubtitlesStore } from '@/stores/subtitles'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'

function createTestRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/login', component: { template: '<div />' } },
      { path: '/video/:videoId', component: { template: '<div />' } },
    ],
  })
}

async function createContext(enableSubtitles = true) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  if (enableSubtitles) {
    useSubtitlesStore().setPreference(true, 'zh-CN')
  }
  const router = createTestRouter()
  await router.push('/video/video-1')
  await router.isReady()
  return { pinia, services, router }
}

describe('SubtitleLyricsPanel', () => {
  beforeEach(() => {
    vi.restoreAllMocks()
    vi.useRealTimers()
  })

  afterEach(() => {
    document.body.innerHTML = ''
    vi.useRealTimers()
  })

  it('loads tracks and cues, highlights active cue, emits seek on click, and switches tracks cleanly', async () => {
    const { pinia, services, router } = await createContext()
    const listSpy = vi.spyOn(services.subtitles, 'list')
    const loadSpy = vi.spyOn(services.subtitles, 'load')
    const settingsSpy = vi.spyOn(services.settings, 'update')

    const wrapper = mount(SubtitleLyricsPanel, {
      props: {
        videoId: 'video-1',
        bvid: 'BV1MOCK001',
        partId: 'video-1-part-1',
        positionMs: 7_000,
        durationMs: 240_000,
      },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    await flushPromises()

    expect(listSpy).toHaveBeenCalledTimes(1)
    expect(loadSpy).toHaveBeenCalledTimes(1)

    const trackTabs = wrapper.findAll('.track-tab')
    expect(trackTabs.map((tab) => tab.text())).toEqual(['关闭', '中文（简体）', '中文（自动生成）'])

    // Position 7_000ms falls inside cue index 1 (6_500 .. 11_300ms)
    const rows = wrapper.findAll('.lyric-row')
    expect(rows.length).toBeGreaterThan(2)
    expect(rows[1]!.classes()).toContain('is-active')

    // Click line 2 -> emits seek(fromMs)
    await rows[2]!.get('.lyric-line-btn').trigger('click')
    expect(wrapper.emitted('seek')).toEqual([[12_000]])

    // Switch to AI track -> loads AI cues & persists preference
    await trackTabs[2]!.trigger('click')
    await flushPromises()
    expect(loadSpy).toHaveBeenCalledTimes(2)
    expect(settingsSpy).toHaveBeenCalledWith({
      subtitleEnabled: true,
      subtitlePreferredLan: 'ai-zh',
    })
    expect(wrapper.text()).toContain('前奏木吉他进入')

    // Turn subtitles off
    await trackTabs[0]!.trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="subtitles-off"]').exists()).toBe(true)
    expect(settingsSpy).toHaveBeenLastCalledWith({ subtitleEnabled: false })

    wrapper.unmount()
  })

  it('toggles one-tap loopLine with +/-200ms padding and clears when clicked again', async () => {
    const { pinia, services, router } = await createContext()

    const wrapper = mount(SubtitleLyricsPanel, {
      props: {
        videoId: 'video-1',
        partId: 'video-1-part-1',
        positionMs: 2_000,
        durationMs: 240_000,
      },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    await flushPromises()
    const store = useSubtitlesStore(pinia)
    const firstLoopBtn = wrapper.findAll('button.loop-line-btn')[0]!

    // Cue 0 in MockNativeTransport: fromMs = 1_000, toMs = 5_800 -> padded [800, 6_000]
    await firstLoopBtn.trigger('click')
    expect(wrapper.emitted('loopLine')?.[0]).toEqual([{ startMs: 800, endMs: 6_000 }])
    expect(store.pendingLoopRequest).toMatchObject({ startMs: 800, endMs: 6_000, clear: false })
    expect(firstLoopBtn.attributes('aria-pressed')).toBe('true')
    expect(wrapper.text()).toContain('循环中')

    // Second click on same cue clears loop
    await firstLoopBtn.trigger('click')
    expect(wrapper.emitted('loopLine')?.[1]).toEqual([null])
    expect(store.pendingLoopRequest).toMatchObject({ clear: true })
    expect(store.activeLoopRange).toBeNull()
    expect(firstLoopBtn.attributes('aria-pressed')).toBe('false')

    wrapper.unmount()
  })

  it('pauses auto-scroll for 4s on manual scroll and reveals 回到当前句 button', async () => {
    vi.useFakeTimers()
    const { pinia, services, router } = await createContext()

    const wrapper = mount(SubtitleLyricsPanel, {
      props: {
        videoId: 'video-1',
        partId: 'video-1-part-1',
        positionMs: 7_000,
        durationMs: 240_000,
      },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    await flushPromises()
    expect(wrapper.find('[data-testid="return-current-cue"]').exists()).toBe(false)

    // User scrolls manually
    await wrapper.get('.lyrics-list').trigger('wheel')
    expect(wrapper.find('[data-testid="return-current-cue"]').exists()).toBe(true)

    // Clicking 回到当前句 resumes immediately
    await wrapper.get('[data-testid="return-current-cue"]').trigger('click')
    expect(wrapper.find('[data-testid="return-current-cue"]').exists()).toBe(false)

    // Manual scroll also auto-clears after 4000ms
    await wrapper.get('.lyrics-list').trigger('touchstart')
    expect(wrapper.find('[data-testid="return-current-cue"]').exists()).toBe(true)
    await vi.advanceTimersByTimeAsync(4_000)
    expect(wrapper.find('[data-testid="return-current-cue"]').exists()).toBe(false)

    wrapper.unmount()
  })

  it('renders guest needLogin CTA and genuine empty state accurately', async () => {
    const { pinia, services, router } = await createContext()
    vi.spyOn(services.subtitles, 'list').mockResolvedValueOnce({
      cid: 100_001,
      needLogin: true,
      tracks: [],
    })

    const guestView = mount(SubtitleLyricsPanel, {
      props: { videoId: 'video-1', partId: 'p-guest' },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    await flushPromises()
    expect(guestView.find('[data-testid="subtitles-login-cta"]').exists()).toBe(true)
    expect(guestView.text()).toContain('登录后加载官方 / AI 字幕')
    await guestView.get('[data-testid="subtitles-login-cta"] button').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.path).toBe('/login')
    guestView.unmount()

    // Genuine empty state (needLogin === false, tracks === [])
    vi.spyOn(services.subtitles, 'list').mockResolvedValueOnce({
      cid: 100_002,
      needLogin: false,
      tracks: [],
    })
    const emptyView = mount(SubtitleLyricsPanel, {
      props: { videoId: 'video-2', partId: 'p-empty' },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })

    await flushPromises()
    expect(emptyView.find('[data-testid="subtitles-empty"]').exists()).toBe(true)
    expect(emptyView.text()).toContain('当前视频暂无字幕')
    emptyView.unmount()
  })

  it('UXA-08: flows .lyrics-list inline inside parent scroll surface without nested y scroll trap and auto-follows active cue on parent surface', async () => {
    const panelSource = readFileSync(
      resolve(process.cwd(), 'src/components/subtitles/SubtitleLyricsPanel.vue'),
      'utf8',
    )
    expect(panelSource).toMatch(/\.lyrics-list\s*\{[\s\S]*?max-height:\s*none;[\s\S]*?overflow-y:\s*visible;[\s\S]*?overscroll-behavior:\s*auto;/)
    expect(panelSource).not.toMatch(/data-scroll-surface="y"/)

    const { pinia, services, router } = await createContext()
    const parentSurface = document.createElement('div')
    parentSurface.setAttribute('data-scroll-surface', 'y')
    parentSurface.style.overflowY = 'auto'
    parentSurface.style.overflowX = 'clip'
    Object.defineProperty(parentSurface, 'clientHeight', { configurable: true, value: 300 })
    Object.defineProperty(parentSurface, 'scrollHeight', { configurable: true, value: 1200 })
    parentSurface.scrollTop = 0
    parentSurface.scrollTo = vi.fn((opts?: ScrollToOptions | number, y?: number) => {
      if (typeof opts === 'object' && opts && typeof opts.top === 'number') {
        parentSurface.scrollTop = opts.top
      } else if (typeof y === 'number') {
        parentSurface.scrollTop = y
      }
    }) as unknown as typeof parentSurface.scrollTo
    document.body.appendChild(parentSurface)

    const origRect = HTMLElement.prototype.getBoundingClientRect
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      if (this === parentSurface) {
        return { top: 0, bottom: 300, left: 0, right: 360, width: 360, height: 300, x: 0, y: 0, toJSON: () => ({}) } as DOMRect
      }
      if (this.getAttribute('data-cue-index') === '1') {
        return { top: 680, bottom: 720, left: 0, right: 340, width: 340, height: 40, x: 0, y: 680, toJSON: () => ({}) } as DOMRect
      }
      return origRect.call(this)
    })

    const wrapper = mount(SubtitleLyricsPanel, {
      props: {
        videoId: 'video-1',
        bvid: 'BV1MOCK001',
        partId: 'video-1-part-1',
        positionMs: 1_000,
        durationMs: 240_000,
      },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: parentSurface,
    })
    await flushPromises()

    expect(wrapper.get('.lyrics-list').attributes('data-scroll-surface')).toBeUndefined()
    expect(wrapper.get('.track-tabs').attributes('data-scroll-surface')).toBe('x')

    // Advance playback to cue index 1 -> parent scroll surface scrolls to active cue
    await wrapper.setProps({ positionMs: 7_000 })
    await nextTick()
    await flushPromises()
    expect(parentSurface.scrollTop).toBeGreaterThan(0)

    wrapper.unmount()
  })
})
