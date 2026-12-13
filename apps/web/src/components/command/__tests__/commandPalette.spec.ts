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
    expect(activeItems.at(-2)!.id).toBe('search:video')
    expect(activeItems.at(-1)!.id).toBe('search:user')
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
    expect(darkRanked.map((item) => item.id)).toEqual(['theme:dark', 'search:video', 'search:user'])

    const homeItems = buildCommandItems({ ...baseCtx, query: '首页' })
    const homeRanked = filterCommands(homeItems, '首页')
    expect(homeRanked.map((item) => item.id)).toEqual(['nav:home', 'search:video', 'search:user'])

    const queryOnlyRanked = filterCommands(activeItems, '周杰伦')
    expect(queryOnlyRanked.map((item) => item.id)).toEqual(['search:video', 'search:user'])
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
    expect(wrapper.text()).toContain('开启 CC 字幕')
    subtitlesStore.setPreference(true)
    await nextTick()
    expect(wrapper.text()).toContain('关闭 CC 字幕')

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

    const chartItems = filterCommands(buildCommandItems({ ...baseCtx, query: '音乐榜' }), '音乐榜')
    expect(chartItems[0]!.id).toBe('nav:chart-music')
    chartItems[0]!.run()
    expect(navigated[1]).toEqual({ path: '/home', query: { category: 'rank_music' } })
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

    // 1. No active nodes & no saved scenes -> 0 DOM scene section!
    const idleWrapper = mount(PlayerPluginList, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      props: { nodes: [], applyNodes },
    })
    await vi.waitFor(() => expect(idleWrapper.find('.plugin-link').exists()).toBe(true))
    expect(idleWrapper.find('[data-testid="audio-scene-section"]').exists()).toBe(false)
    idleWrapper.unmount()

    // 2. Active nodes -> scene strip appears at TOP above plugin links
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
    await vi.waitFor(() => expect(wrapper.find('[data-testid="audio-scene-section"]').exists()).toBe(true))

    // Verify zero delete icons in default browse mode
    expect(wrapper.find('[data-testid="scene-manage-list"]').exists()).toBe(false)

    // Open inline save form; Escape cancels ONLY the inline form without bubbling
    await wrapper.get('[data-testid="scene-add-btn"]').trigger('click')
    expect(wrapper.find('[data-testid="scene-save-form"]').exists()).toBe(true)
    await wrapper.get('[data-testid="scene-save-form"] input').trigger('keydown', { key: 'Escape' })
    expect(wrapper.find('[data-testid="scene-save-form"]').exists()).toBe(false)

    // Reopen & save scene
    await wrapper.get('[data-testid="scene-add-btn"]').trigger('click')
    await wrapper.get('[data-testid="scene-save-form"] input').setValue('夜间预设')
    await wrapper.get('[data-testid="scene-save-form"]').trigger('submit')
    await vi.waitFor(() => expect(wrapper.text()).toContain('夜间预设'))

    const store = useAudioScenesStore(pinia)
    expect(store.items).toHaveLength(1)
    const savedId = store.items[0]!.id
    // Active highlight matches structurally ignoring transient instanceId
    expect(wrapper.get(`[data-testid="scene-item-${savedId}"]`).classes()).toContain('is-active')

    // 全部直通 calls applyNodes([])
    await wrapper.get('[data-testid="scene-bypass-btn"]').trigger('click')
    expect(applyNodes).toHaveBeenCalledWith([])
    applyNodes.mockClear()

    // Seed a scene whose ONLY plugin is disabled -> MUST NOT call applyNodes([])!
    const disabledOnly = await services.audioScenes.save({
      name: '仅停用插件',
      nodes: [{ pluginId: 'vendor.space', nodeId: 'space-node' }],
    })
    store.setItems(disabledOnly.items)
    await nextTick()
    await wrapper.get(`[data-testid="scene-item-${disabledOnly.item.id}"]`).trigger('click')
    expect(applyNodes).not.toHaveBeenCalled()
    expect(wrapper.get('[data-testid="scene-status"]').text()).toContain('当前播放未更改')

    // Seed a mixed scene (1 enabled + 1 disabled) -> applies enabled node & notes 1 skipped
    const mixed = await services.audioScenes.save({
      name: '混合场景',
      nodes: [
        { pluginId: 'vendor.eq', nodeId: 'eq-node', parameters: { bass: 4 } },
        { pluginId: 'vendor.space', nodeId: 'space-node' },
      ],
    })
    store.setItems(mixed.items)
    await nextTick()
    await wrapper.get(`[data-testid="scene-item-${mixed.item.id}"]`).trigger('click')
    await vi.waitFor(() => expect(applyNodes).toHaveBeenCalledTimes(1))
    const appliedArg = applyNodes.mock.calls[0]![0]
    expect(appliedArg).toHaveLength(1)
    expect(appliedArg[0]!.pluginId).toBe('vendor.eq')
    expect(wrapper.get('[data-testid="scene-status"]').text()).toContain('已跳过 1 个')

    // Accident-proof delete via 管理 / 完成 toggle
    await wrapper.get('[data-testid="scene-manage-toggle"]').trigger('click')
    expect(wrapper.find('[data-testid="scene-manage-list"]').exists()).toBe(true)
    await wrapper.get(`[data-testid="scene-delete-${savedId}"]`).trigger('click')
    await vi.waitFor(() => expect(store.items.some((s) => s.id === savedId)).toBe(false))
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
})
