import { mount } from '@vue/test-utils'
import { defineComponent, onMounted, onUnmounted } from 'vue'
import { afterEach, expect, it, vi } from 'vitest'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import type { PlayerSessionView } from '@/pages/player/types'

const session: PlayerSessionView = { sessionId: 'session', videoId: 'video', partId: 'part', title: 'Video', authorName: 'Author', durationMs: 60000, positionMs: 10000, playing: true, quality: 80, positionLabel: '0:10', durationLabel: '1:00', qualityLabel: '1080P', nextQuality: 64 }
const props = { session, epoch: 1, desiredPlaying: true, playbackBuffering: false, volume: 1, volumeLabel: '100%', playbackRateLabel: '1×' }
afterEach(() => vi.useRealTimers())

it('loads enhancement UI only while the sidebar is open and restores focus on Escape', async () => {
  const start = vi.fn(), stop = vi.fn()
  const Settings = defineComponent({ setup() { onMounted(start); onUnmounted(stop); return {} }, template: '<button>插件设置</button>' })
  const view = mount(PlayerView, { props, global: { stubs: { WebVideoSurface: true } }, slots: { plugins: Settings }, attachTo: document.body })
  expect(start).not.toHaveBeenCalled()
  expect(view.find('[role=dialog]').exists()).toBe(false)
  await view.get('[aria-label="插件列表"]').trigger('click')
  expect(start).toHaveBeenCalledOnce()
  expect(view.get('[role=dialog]').attributes('aria-label')).toBe('播放器插件')
  await view.trigger('keydown', { key: 'Escape' })
  expect(stop).toHaveBeenCalledOnce()
  expect(document.activeElement).toBe(view.get('[aria-label="插件列表"]').element)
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

it('offers actual resolution and audio options independently', async () => {
  const view = mount(PlayerView, { global: { stubs: { WebVideoSurface: true } }, props: { ...props, videoQualities: [{ value: 80, label: '1080P' }, { value: 32, label: '480P' }], audioQuality: 30280, audioQualities: [{ value: 30280, label: '高品质 · AAC' }, { value: 30216, label: '标准 · AAC' }] } })
  await view.get('[aria-label="分辨率"]').trigger('click')
  expect(view.findAll('[role="option"]').map(option => option.text())).toEqual(['1080P', '480P'])
  await view.findAll('[role="option"]')[1]!.trigger('click')
  expect(view.emitted('quality')).toEqual([[32]])
  expect(view.emitted('audioQuality')).toBeUndefined()
  await view.get('[aria-label="关闭插件"]').trigger('click')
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
  const preview = async () => { await slider.trigger('pointerdown'); (slider.element as HTMLInputElement).value = '40000'; await slider.trigger('input') }
  await preview(); await slider.trigger('pointercancel')
  expect((slider.element as HTMLInputElement).value).toBe('10000')
  expect(view.emitted('seek')).toBeUndefined()
  await preview(); await view.setProps({ session: { ...session, sessionId: 'next', positionMs: 2000 } })
  expect((slider.element as HTMLInputElement).value).toBe('2000')
  await preview(); await slider.trigger('change'); await view.setProps({ playbackError: 'Seek failed' })
  expect((slider.element as HTMLInputElement).value).toBe('2000')
  view.unmount()
})

it('commits native keyboard range input without requiring a pointer gesture', async () => {
  const view = mount(PlayerView, { props, global: { stubs: { WebVideoSurface: true } } })
  const slider = view.get('[aria-label="播放进度"]')
  ;(slider.element as HTMLInputElement).value = '11000'
  await slider.trigger('input'); await slider.trigger('change')
  expect(view.emitted('seek')).toEqual([[11000]])
  view.unmount()
})


it('closes the plugin list with Escape after a list reorder or child page removed focus',async()=>{const view=mount(PlayerView,{props,global:{stubs:{WebVideoSurface:true}},slots:{plugins:'<button>Effect</button>'},attachTo:document.body});await view.get('[aria-label="插件列表"]').trigger('click');(document.activeElement as HTMLElement|null)?.blur();document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await view.vm.$nextTick();expect(view.find('[role=dialog]').exists()).toBe(false);view.unmount()})

it('opens EQ, Danmaku, Loop, Queue, and full 6-speed panels and renders A-B markers and auto-next pill', async () => {
  const view = mount(PlayerView, {
    props: {
      ...props,
      rate: 1,
      danmakuSettings: { enabled: true, opacity: 0.85, area: 0.5, fontSize: 20, speed: 1, blockTop: false, blockBottom: false, blockScroll: false },
      danmakuItems: [
        { id: '1', timeMs: 1000, mode: 1, fontSize: 25, color: '#fff', text: 'A' },
        { id: '2', timeMs: 2000, mode: 1, fontSize: 25, color: '#fff', text: 'B' },
      ],
      loopA: 10000,
      loopB: 30000,
      loopCount: 2,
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

  // Timeline A-B loop highlight and pins
  expect(view.find('.timeline-loop-range').exists()).toBe(true)
  expect(view.findAll('.timeline-pin')).toHaveLength(2)

  // Auto-next pill actions
  expect(view.find('.auto-next-pill').text()).toContain('即将播放：下一首现场 (3s)')
  await view.find('.auto-next-pill .pill-btn.primary').trigger('click')
  expect(view.emitted('confirmAutoNext')).toHaveLength(1)
  await view.findAll('.auto-next-pill .pill-btn')[1]!.trigger('click')
  expect(view.emitted('cancelAutoNext')).toHaveLength(1)

  // Full 6 speeds
  await view.get('[aria-label="播放速度"]').trigger('click')
  expect(view.findAll('[role="option"]').map((o) => o.text())).toEqual(['0.5×', '0.75×', '1×', '1.25×', '1.5×', '2×'])
  await view.findAll('[role="option"]')[1]!.trigger('click')
  expect(view.emitted('rate')).toEqual([[0.75]])

  // EQ panel
  await view.get('[aria-label="关闭插件"]').trigger('click')
  await view.get('[aria-label="均衡器"]').trigger('click')
  expect(view.text()).toContain('音效增强')
  await view.findAll('.preset-chip').find((c) => c.text() === '人声')!.trigger('click')
  expect(view.emitted('updateAudioEffects')?.[0]?.[0]).toMatchObject({ preset: 'vocal' })

  // Danmaku quick toggle and panel
  await view.get('[aria-label="关闭插件"]').trigger('click')
  await view.get('[aria-label="开关弹幕"]').trigger('click')
  expect(view.emitted('toggleDanmaku')).toHaveLength(1)
  await view.get('[aria-label="弹幕设置"]').trigger('click')
  expect(view.text()).toContain('共 2 条弹幕')

  // Loop panel
  await view.get('[aria-label="关闭插件"]').trigger('click')
  await view.get('[aria-label="区间循环"]').trigger('click')
  expect(view.text()).toContain('已循环 2 次')

  // Queue panel
  await view.get('[aria-label="关闭插件"]').trigger('click')
  await view.get('[aria-label="播放队列"]').trigger('click')
  expect(view.text()).toContain('分 P (2)')
  await view.get('[aria-label="切换播放模式"]').trigger('click')
  expect(view.emitted('cyclePlayMode')).toHaveLength(1)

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

  // Hide controls first
  await vi.advanceTimersByTimeAsync(2500)
  expect(view.classes()).toContain('controls-hidden')

  // Touch tap when hidden reveals controls WITHOUT emitting toggle
  await touchTap(450)
  await stage.trigger('click')
  expect(view.classes()).not.toContain('controls-hidden')
  expect(view.emitted('toggle')).toBeUndefined()

  // Single touch tap when controls are visible hides controls after 240ms without pausing
  await vi.advanceTimersByTimeAsync(350)
  await touchTap(450)
  await vi.advanceTimersByTimeAsync(250)
  expect(view.classes()).toContain('controls-hidden')
  expect(view.emitted('toggle')).toBeUndefined()

  // Reveal again, then double-tap right third seeks +10s with HUD toast
  await vi.advanceTimersByTimeAsync(350)
  await touchTap(450)
  await vi.advanceTimersByTimeAsync(350)
  await touchTap(800)
  await vi.advanceTimersByTimeAsync(120)
  await touchTap(800)
  expect(view.emitted('seek')).toEqual([[20000]])
  expect(view.find('.hud-toast').text()).toBe('快进 10s')

  // Double-tap left third seeks -10s with HUD toast
  await vi.advanceTimersByTimeAsync(350)
  await touchTap(100)
  await vi.advanceTimersByTimeAsync(120)
  await touchTap(100)
  expect(view.emitted('seek')).toEqual([[20000], [0]])
  expect(view.find('.hud-toast').text()).toBe('快退 10s')

  // Desktop mouse click after touch cooldown toggles playback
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

  // 1. Pending seek followed by external epoch jump to distant timestamp (e.g. comment timestamp 0:05)
  await slider.trigger('pointerdown')
  ;(slider.element as HTMLInputElement).value = '40000'
  await slider.trigger('input')
  await slider.trigger('change')
  expect((slider.element as HTMLInputElement).value).toBe('40000')
  await view.setProps({ epoch: 2, session: { ...session, positionMs: 5000, positionLabel: '0:05' } })
  expect((slider.element as HTMLInputElement).value).toBe('5000')

  // 2. Pending seek whose target never arrives clears after 1200ms safety fallback
  await slider.trigger('pointerdown')
  ;(slider.element as HTMLInputElement).value = '48000'
  await slider.trigger('input')
  await slider.trigger('change')
  expect((slider.element as HTMLInputElement).value).toBe('48000')
  await vi.advanceTimersByTimeAsync(1250)
  expect((slider.element as HTMLInputElement).value).toBe('5000')

  // 3. Orphaned drag (pointerdown on slider, pointerup outside window without change) resets cleanly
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

it('provides unified settings hub with drill-down and non-blocking LoopPanel shortcuts (UXO P0-1/P1-1/P1-2)', async () => {
  const view = mount(PlayerView, {
    props: {
      ...props,
      danmakuCount: 5,
      authenticated: true,
    },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })

  // Open unified settings hub
  await view.get('[aria-label="播放器设置"]').trigger('click')
  expect(view.get('[role="dialog"]').attributes('aria-label')).toBe('播放器设置')
  expect(view.find('.hub-volume').exists()).toBe(true)
  expect(view.text()).toContain('弹幕设置与发送')
  expect(view.text()).toContain('均衡器与音效')
  expect(view.text()).toContain('A-B 区间循环')

  // Drill down into Danmaku panel (narrow player shows composer inside panel) and return via back button
  await view.findAll('.hub-row').find((item) => item.text().includes('弹幕设置与发送'))!.trigger('click')
  expect(view.text()).toContain('共 5 条弹幕')
  expect(view.find('.danmaku-composer').exists()).toBe(true)
  await view.get('[aria-label="返回设置列表"]').trigger('click')
  expect(view.get('[role="dialog"]').attributes('aria-label')).toBe('播放器设置')

  // Drill down into LoopPanel and verify A/B/X/Space shortcuts remain live (non-blocking sidebar!)
  await view.findAll('.hub-row').find((item) => item.text().includes('A-B 区间循环'))!.trigger('click')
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

it('supports inline DanmakuComposer in fullscreen with shortcut isolation, auto-hide lock, and error draft restore', async () => {
  vi.useFakeTimers()
  const view = mount(PlayerView, {
    props: {
      ...props,
      fullscreen: true,
      authenticated: true,
      danmakuRestoreDraft: null,
    },
    global: { stubs: { WebVideoSurface: true } },
    attachTo: document.body,
  })

  const input = view.get('.danmaku-composer .composer-input')
  await input.trigger('focusin')
  // Auto-hide timer must NOT hide controls while typing danmaku
  await vi.advanceTimersByTimeAsync(4000)
  expect(view.classes()).not.toContain('controls-hidden')

  // Typing Space inside input must NOT toggle video playback
  await input.trigger('keydown', { key: ' ' })
  expect(view.emitted('toggle')).toBeUndefined()

  // Submit danmaku payload
  await input.setValue('神仙翻唱！')
  await view.get('.danmaku-composer [aria-label="发送弹幕"]').trigger('click')
  expect(view.emitted('sendDanmaku')).toEqual([[{ text: '神仙翻唱！', color: '#FFFFFF', mode: 1 }]])
  expect((input.element as HTMLInputElement).value).toBe('')

  // Failed send restores draft text via danmakuRestoreDraft prop
  await view.setProps({ danmakuRestoreDraft: { token: 1, text: '神仙翻唱！' } })
  expect((input.element as HTMLInputElement).value).toBe('神仙翻唱！')

  view.unmount()
  expect(vi.getTimerCount()).toBe(0)
})
