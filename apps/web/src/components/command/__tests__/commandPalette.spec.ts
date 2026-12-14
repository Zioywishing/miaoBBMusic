import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import CommandPalette from '@/components/command/CommandPalette.vue'
import { buildCommandItems, filterCommands } from '@/components/command/commandRegistry'
import MiniPlayerBar from '@/components/media/MiniPlayerBar.vue'
import ShortcutHelpDialog from '@/components/player/ShortcutHelpDialog.vue'
import PlayerPluginList from '@/components/PlayerPluginList.vue'
import { EditorialTabs } from '@/components/ui'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAudioScenesStore } from '@/stores/audioScenes'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import { useSleepTimerStore } from '@/stores/sleepTimer'
import { useSubtitlesStore } from '@/stores/subtitles'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

async function createTestRouter() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/home', component: { template: '<div />' } },
      { path: '/search', component: { template: '<div />' } },
      { path: '/history', component: { template: '<div />' } },
      { path: '/favorites', component: { template: '<div />' } },
      { path: '/video/:videoId', component: { template: '<div />' } },
      { path: '/plugins', component: { template: '<div />' } },
      { path: '/player/plugins/:id', component: { template: '<div />' } },
      { path: '/settings', component: { template: '<div />' } },
    ],
  })
  await router.push('/home')
  await router.isReady()
  return router
}

describe('CommandPalette, EditorialTabs & MiniPlayerBar v2', () => {
  beforeEach(() => {
    if (typeof HTMLDialogElement !== 'undefined') {
      HTMLDialogElement.prototype.showModal ??= function () { this.setAttribute('open', '') }
      HTMLDialogElement.prototype.close ??= function () { this.removeAttribute('open') }
    }
    setActivePinia(createPinia())
  })

  it('builds and filters dynamic search, navigation, playback, and appearance commands', () => {
    const baseCtx = {
      query: '',
      currentPath: '/home',
      themeMode: 'system' as const,
      hasSession: false,
      playing: false,
      canNext: false,
      audioFocusMode: false,
      showDanmaku: false,
      showSubtitles: false,
      danmakuEnabled: false,
      subtitleEnabled: false,
      sleepTimerMode: 'off' as const,
      sleepTimerFormatted: '',
      navigate: vi.fn(),
      setThemeMode: vi.fn(),
      togglePlayback: vi.fn(),
      playNext: vi.fn(),
      toggleAudioFocus: vi.fn(),
      toggleDanmaku: vi.fn(),
      toggleSubtitles: vi.fn(),
      selectSleepTimer: vi.fn(),
      openPlugins: vi.fn(),
    }

    const idleItems = buildCommandItems(baseCtx)
    expect(idleItems.some((item) => item.group === 'playback')).toBe(false)
    expect(idleItems.some((item) => item.id === 'nav:home' && item.active)).toBe(true)
    expect(idleItems.some((item) => item.id === 'nav:following')).toBe(true)
    expect(idleItems.some((item) => item.id === 'nav:watch-later')).toBe(true)
    expect(idleItems.some((item) => item.id === 'nav:cloud-history')).toBe(true)
    expect(idleItems.some((item) => item.id === 'theme:dark')).toBe(true)

    const activeItems = buildCommandItems({
      ...baseCtx,
      query: '周杰伦',
      hasSession: true,
      playing: true,
      canNext: true,
      sleepTimerMode: 'countdown',
      sleepTimerFormatted: '14:52',
    })
    expect(activeItems.at(-3)!.id).toBe('search:video')
    expect(activeItems.at(-2)!.id).toBe('search:user')
    expect(activeItems.at(-1)!.id).toBe('search:live')
    expect(activeItems.some((item) => item.id === 'playback:toggle' && item.title === '暂停播放')).toBe(true)
    expect(activeItems.some((item) => item.id === 'playback:sleep-off')).toBe(true)
    // UXO #6: danmaku/subtitle commands hidden when showDanmaku/showSubtitles are false
    expect(activeItems.some((item) => item.id === 'playback:danmaku')).toBe(false)
    expect(activeItems.some((item) => item.id === 'playback:subtitles')).toBe(false)
    const optedInItems = buildCommandItems({ ...baseCtx, hasSession: true, showDanmaku: true, showSubtitles: true })
    expect(optedInItems.some((item) => item.id === 'playback:danmaku')).toBe(true)
    expect(optedInItems.some((item) => item.id === 'playback:subtitles')).toBe(true)

    // S3-UXO-3: exact built-in command matches ALWAYS rank at index 0 above generic search fallbacks
    const darkItems = buildCommandItems({ ...baseCtx, query: '深色' })
    const darkRanked = filterCommands(darkItems, '深色')
    expect(darkRanked.map((item) => item.id)).toEqual(['theme:dark', 'search:video', 'search:user', 'search:live'])

    const homeItems = buildCommandItems({ ...baseCtx, query: '首页' })
    const homeRanked = filterCommands(homeItems, '首页')
    expect(homeRanked.map((item) => item.id)).toEqual(['nav:home', 'search:video', 'search:user', 'search:live'])

    const queryOnlyRanked = filterCommands(activeItems, '周杰伦')
    expect(queryOnlyRanked.map((item) => item.id)).toEqual(['search:video', 'search:user', 'search:live'])
  })

  it('toggles via Ctrl+K, isolates shortcuts, runs live search, theme switch, and playback commands', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = await setup()
    const router = await createTestRouter()
    const playerStore = usePlayerStore(pinia)
    const settingsStore = useSettingsStore(pinia)
    const sleepTimerStore = useSleepTimerStore(pinia)
    const updateSpy = vi.spyOn(services.settings, 'update')

    playerStore.replace({
      sessionId: 'sess-1',
      videoId: 'video-1',
      partId: 'part-1',
      title: '测试歌曲',
      authorName: '歌手',
      durationMs: 180_000,
      positionMs: 45_000,
      playing: true,
      quality: 80,
    })

    const onTogglePlayback = vi.fn()
    const onToggleAudioFocus = vi.fn()
    const onSelectSleepTimer = vi.fn((preset) => {
      if (preset === 15) sleepTimerStore.startCountdown(15)
    })

    const wrapper = mount(CommandPalette, {
      attachTo: document.body,
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      props: {
        onTogglePlayback,
        onToggleAudioFocus,
        onSelectSleepTimer,
      },
    })

    expect(playerStore.commandPaletteOpen).toBe(false)
    expect(wrapper.find('[data-testid="command-palette"]').exists()).toBe(false)

    // Ctrl+K opens palette and activates shortcut isolation
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, cancelable: true }))
    await nextTick()
    expect(playerStore.commandPaletteOpen).toBe(true)
    expect(wrapper.find('[data-testid="command-palette"]').exists()).toBe(true)

    // Typing query prepends search video & search UP commands; ArrowDown + Enter searches UP
    const input = wrapper.get('input.command-input')
    await input.setValue('林俊杰')
    await input.trigger('keydown', { key: 'ArrowDown' })
    await input.trigger('keydown', { key: 'Enter' })
    await vi.waitFor(() => {
      expect(router.currentRoute.value.path).toBe('/search')
      expect(router.currentRoute.value.query).toEqual({ q: '林俊杰', tab: 'user' })
    })
    expect(playerStore.commandPaletteOpen).toBe(false)

    // Cmd+K reopens; typing "深色" ranks Dark Theme at index 0 so immediate Enter executes it
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'K', metaKey: true, cancelable: true }))
    await nextTick()
    const input2 = wrapper.get('input.command-input')
    await input2.setValue('深色')
    await input2.trigger('keydown', { key: 'Enter' })
    await vi.waitFor(() => expect(settingsStore.settings.themeMode).toBe('dark'))
    expect(updateSpy).toHaveBeenCalledWith(expect.objectContaining({ themeMode: 'dark' }))

    // Reopen and trigger playback + sleep timer via click, then Escape closes
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, cancelable: true }))
    await nextTick()
    const buttons = wrapper.findAll('button.command-row')
    await buttons.find((btn) => btn.text().includes('切换纯听模式'))!.trigger('click')
    expect(onToggleAudioFocus).toHaveBeenCalledTimes(1)
    expect(playerStore.commandPaletteOpen).toBe(false)

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, cancelable: true }))
    await nextTick()
    await wrapper.findAll('button.command-row').find((btn) => btn.text().includes('定时关闭：15 分钟'))!.trigger('click')
    expect(onSelectSleepTimer).toHaveBeenCalledWith(15)

    // Architect Minor #1: live subtitlesStore.enabled reflects in-player CC state when showSubtitles is true
    settingsStore.setSwitch('showSubtitles', true)
    const subtitlesStore = useSubtitlesStore(pinia)
    subtitlesStore.setPreference(false)
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, cancelable: true }))
    await nextTick()
    expect(wrapper.text()).toContain('开启视频字幕')
    subtitlesStore.setPreference(true)
    await nextTick()
    expect(wrapper.text()).toContain('关闭视频字幕')

    await wrapper.get('input.command-input').trigger('keydown', { key: 'Escape' })
    await nextTick()
    expect(playerStore.commandPaletteOpen).toBe(false)
    wrapper.unmount()
  })

  it('supports keyboard navigation in EditorialTabs', async () => {
    const wrapper = mount(EditorialTabs, {
      attachTo: document.body,
      props: {
        modelValue: 'a',
        ariaLabel: '测试标签',
        items: [
          { value: 'a', label: '推荐' },
          { value: 'b', label: '音乐' },
          { value: 'c', label: '现场' },
        ],
      },
    })

    const tabs = wrapper.findAll('[role="tab"]')
    expect(tabs[0]!.attributes('aria-selected')).toBe('true')
    await tabs[0]!.trigger('keydown', { key: 'ArrowRight' })
    expect(wrapper.emitted('change')?.[0]).toEqual(['b'])
    await tabs[0]!.trigger('keydown', { key: 'End' })
    expect(wrapper.emitted('change')?.[1]).toEqual(['c'])
    wrapper.unmount()
  })

  it('renders clean docked MiniPlayerBar without badge soup and exposes SleepTimer inside drawer', async () => {
    const wrapper = mount(MiniPlayerBar, {
      attachTo: document.body,
      global: { plugins: [createPinia()] },
      props: {
        session: {
          sessionId: 's1',
          videoId: 'v1',
          partId: 'p1',
          title: '夜曲 Live',
          authorName: '音乐现场',
          durationMs: 240_000,
          positionMs: 120_000,
          playing: true,
          quality: 80,
        },
        canNext: true,
        sleepTimerMode: 'countdown',
        sleepTimerPreset: 15,
        sleepTimerFormatted: '14:52',
      },
    })

    expect(wrapper.find('.mini-badge').exists()).toBe(false)
    expect(wrapper.text()).toContain('夜曲 Live')
    expect(wrapper.text()).toContain('音乐现场')
    expect(wrapper.text()).toContain('14:52')

    await wrapper.get('button[aria-label^="定时关闭"]').trigger('click')
    await nextTick()
    expect(wrapper.text()).toContain('15 分钟')
    await wrapper.findAll('button').find((btn) => btn.text().includes('30 分钟'))!.trigger('click')
    expect(wrapper.emitted('selectSleepTimer')?.[0]).toEqual([30])
    wrapper.unmount()
  })

  it('pins pasted Bilibili URL quick-jump at index 0 and exposes music chart shortcuts (UXO #4)', () => {
    const navigated: Array<string | { path: string; query?: Record<string, string> }> = []
    const baseCtx = {
      currentPath: '/home',
      themeMode: 'light' as const,
      hasSession: false,
      playing: false,
      canNext: false,
      audioFocusMode: false,
      showDanmaku: false,
      showSubtitles: false,
      danmakuEnabled: false,
      subtitleEnabled: false,
      sleepTimerMode: 'off' as const,
      sleepTimerFormatted: '',
      navigate: (to: string | { path: string; query?: Record<string, string> }) => navigated.push(to),
      setThemeMode: vi.fn(),
      togglePlayback: vi.fn(),
      playNext: vi.fn(),
      toggleAudioFocus: vi.fn(),
      toggleDanmaku: vi.fn(),
      toggleSubtitles: vi.fn(),
      selectSleepTimer: vi.fn(),
      openPlugins: vi.fn(),
    }

    const urlQuery = 'https://www.bilibili.com/video/BV1xx411c7mD?p=2&t=1m23s'
    const urlItems = filterCommands(buildCommandItems({ ...baseCtx, query: urlQuery }), urlQuery)
    expect(urlItems[0]!.id).toBe('jump:bilibili-video')
    expect(urlItems[0]!.title).toContain('BV1xx411c7mD')
    urlItems[0]!.run()
    expect(navigated[0]).toEqual({ path: '/video/BV1xx411c7mD', query: { p: '2', t: '83' } })

    // CUT-09: legacy /home?category=* music chart commands purged; unified under /ranking
    const allNav = buildCommandItems({ ...baseCtx, query: '' })
    expect(allNav.some((item) => item.id.startsWith('nav:chart-'))).toBe(false)
    const rankItems = filterCommands(buildCommandItems({ ...baseCtx, query: '排行榜' }), '排行榜')
    expect(rankItems[0]!.id).toBe('nav:ranking')
    rankItems[0]!.run()
    expect(navigated[1]).toBe('/ranking')
  })

  it('exposes truthful ShortcutHelpDialog via CommandPalette and closes cleanly on Escape (UXO #4)', async () => {
    const openShortcuts = vi.fn()
    const items = filterCommands(
      buildCommandItems({
        query: '快捷键',
        currentPath: '/home',
        themeMode: 'light',
        hasSession: false,
        playing: false,
        canNext: false,
        audioFocusMode: false,
        danmakuEnabled: false,
        subtitleEnabled: false,
        sleepTimerMode: 'off',
        sleepTimerFormatted: '',
        navigate: vi.fn(),
        setThemeMode: vi.fn(),
        togglePlayback: vi.fn(),
        playNext: vi.fn(),
        toggleAudioFocus: vi.fn(),
        toggleDanmaku: vi.fn(),
        toggleSubtitles: vi.fn(),
        selectSleepTimer: vi.fn(),
        openPlugins: vi.fn(),
        openShortcuts,
      }),
      '快捷键',
    )
    expect(items[0]!.id).toBe('help:shortcuts')
    items[0]!.run()
    expect(openShortcuts).toHaveBeenCalledTimes(1)

    const dialog = mount(ShortcutHelpDialog, { attachTo: document.body })
    expect(dialog.text()).toContain('播放控制')
    expect(dialog.text()).toContain('播放与队列')
    expect(dialog.text()).toContain('导航与效率')
    expect(dialog.text()).toContain('桌面端小窗置顶')
    expect(dialog.text()).toContain('调整队列顺序')

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', cancelable: true }))
    await nextTick()
    expect(dialog.emitted('close')).toHaveLength(1)
    dialog.unmount()
  })

  it('implements Sprint 9 UXO #1 PlayerPluginList top Audio Chain Scenes: zero-chrome when idle, inline save Escape guard, partial/all-disabled recall, and manage/done delete', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = await setup()
    const router = await createTestRouter()
    const applyNodes = vi.fn(async (_nodes: Array<{ pluginId: string; nodeId: string }>) => undefined)

    vi.spyOn(services.plugins, 'list').mockResolvedValue({
      items: [
        {
          manifest: { id: 'vendor.eq', name: '均衡器演示', version: '1.0.0', nodes: [{ id: 'eq-node' }] },
          enabled: true,
          source: null,
          pendingVersion: null,
        } as unknown as Awaited<ReturnType<typeof services.plugins.list>>['items'][number],
        {
          manifest: { id: 'vendor.space', name: '空间演示', version: '1.0.0', nodes: [{ id: 'space-node' }] },
          enabled: false,
          source: null,
          pendingVersion: null,
        } as unknown as Awaited<ReturnType<typeof services.plugins.list>>['items'][number],
      ],
    })

    // 1. No active nodes -> 0 DOM bypass/scene section (CUT-14)!
    const idleWrapper = mount(PlayerPluginList, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      props: { nodes: [], applyNodes },
    })
    await vi.waitFor(() => expect(idleWrapper.find('.plugin-link').exists()).toBe(true))
    expect(idleWrapper.find('[data-testid="audio-scene-section"]').exists()).toBe(false)
    expect(idleWrapper.find('[data-testid="plugin-bypass-section"]').exists()).toBe(false)
    idleWrapper.unmount()

    // 2. Active nodes -> neutral one-click bypass bar appears with zero audio-scene CRUD
    const activeNodes = [
      { pluginId: 'vendor.eq', nodeId: 'eq-node', instanceId: 'runtime-1', parameters: { bass: 2 } },
    ]
    const wrapper = mount(PlayerPluginList, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      props: { nodes: activeNodes, applyNodes },
    })
    await vi.waitFor(() => expect(wrapper.find('[data-testid="plugin-bypass-section"]').exists()).toBe(true))
    expect(wrapper.find('[data-testid="audio-scene-section"]').exists()).toBe(false)
    await wrapper.get('[data-testid="plugin-bypass-btn"]').trigger('click')
    expect(applyNodes).toHaveBeenCalledWith([])
    wrapper.unmount()
  })

  it('routes 关于与诊断 command cleanly to /settings?section=diagnostics (UXO #4)', () => {
    const navigated: Array<string | { path: string; query?: Record<string, string> }> = []
    const items = filterCommands(
      buildCommandItems({
        query: '诊断',
        currentPath: '/home',
        themeMode: 'light',
        hasSession: false,
        playing: false,
        canNext: false,
        audioFocusMode: false,
        danmakuEnabled: false,
        subtitleEnabled: false,
        sleepTimerMode: 'off',
        sleepTimerFormatted: '',
        navigate: (to) => navigated.push(to),
        setThemeMode: vi.fn(),
        togglePlayback: vi.fn(),
        playNext: vi.fn(),
        toggleAudioFocus: vi.fn(),
        toggleDanmaku: vi.fn(),
        toggleSubtitles: vi.fn(),
        selectSleepTimer: vi.fn(),
        openPlugins: vi.fn(),
      }),
      '诊断',
    )
    expect(items[0]!.id).toBe('help:diagnostics')
    items[0]!.run()
    expect(navigated[0]).toEqual({ path: '/settings', query: { section: 'diagnostics' } })
  })

  it('guards against stationary-cursor ghost hover and resets selection to index 0 on query change so ep216794 + Enter jumps directly (S15-SQ2-02)', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = await setup()
    const router = await createTestRouter()

    const wrapper = mount(CommandPalette, {
      attachTo: document.body,
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })

    // Open palette via Ctrl+K
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, cancelable: true }))
    await nextTick()

    const list = wrapper.get('.command-list')
    const initialRows = wrapper.findAll('.command-row')
    expect(initialRows.length).toBeGreaterThanOrEqual(3)

    // Ghost mouseenter on open BEFORE any pointer movement must be ignored
    await initialRows[2]!.trigger('mouseenter')
    expect(initialRows[0]!.attributes('data-selected')).toBe('true')
    expect(initialRows[2]!.attributes('data-selected')).toBeUndefined()

    // Real mouse movement unlocks hover selection and moves selection to row 2
    await list.trigger('mousemove')
    await initialRows[1]!.trigger('mouseenter')
    expect(initialRows[1]!.attributes('data-selected')).toBe('true')

    // Typing/pasting ep216794 resets selectedIndex to 0 AND re-locks ghost hover
    const input = wrapper.get('input[aria-label="快捷命令搜索"]')
    await input.setValue('ep216794')
    await nextTick()

    const jumpRows = wrapper.findAll('.command-row')
    expect(jumpRows.length).toBeGreaterThanOrEqual(2)
    expect(jumpRows[0]!.attributes('data-selected')).toBe('true')
    expect(jumpRows[0]!.text()).toContain('ep216794')

    // Ghost mouseenter on row 2 after list re-layout must NOT steal selection from index 0
    await jumpRows[1]!.trigger('mouseenter')
    expect(jumpRows[0]!.attributes('data-selected')).toBe('true')

    // Pressing Enter jumps directly to /video/ep216794 (NOT /search)
    await input.trigger('keydown', { key: 'Enter' })
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/video/ep216794'))
    wrapper.unmount()
  })

  it('registers nav:pgc-timeline command in Ctrl+K palette and jumps to /favorites?tab=pgc-follow&view=timeline', async () => {
    const navigated: Array<string | { path: string; query?: Record<string, string> }> = []
    const items = buildCommandItems({
      query: '时间表',
      currentPath: '/home',
      isLiveRoute: false,
      themeMode: 'system',
      hasSession: false,
      playing: false,
      canNext: false,
      audioFocusMode: false,
      danmakuEnabled: true,
      subtitleEnabled: true,
      sleepTimerMode: 'off',
      sleepTimerFormatted: '',
      navigate: (to) => { navigated.push(to) },
      setThemeMode: vi.fn(),
      togglePlayback: vi.fn(),
      playNext: vi.fn(),
      toggleAudioFocus: vi.fn(),
      toggleDanmaku: vi.fn(),
      toggleSubtitles: vi.fn(),
      selectSleepTimer: vi.fn(),
      openPlugins: vi.fn(),
      openShortcuts: vi.fn(),
    })

    const matchedByZh = filterCommands(items, '时间表').find((item) => item.id === 'nav:pgc-timeline')
    const matchedByEn = filterCommands(items, 'timeline').find((item) => item.id === 'nav:pgc-timeline')
    expect(matchedByZh?.title).toBe('每日新番时间表')
    expect(matchedByEn?.id).toBe('nav:pgc-timeline')

    await matchedByZh!.run()
    expect(navigated[0]).toEqual({ path: '/favorites', query: { tab: 'pgc-follow', view: 'timeline' } })
  })
})
