import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { createMemoryHistory, createRouter } from 'vue-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import SettingsPageView from '@/pages/settings/components/SettingsPageView.vue'
import { useSettingsPage } from '@/pages/settings/hooks/useSettingsPage'
import { NativeServices } from '@/services/NativeServices'
import { useVideoDetailPage } from '@/pages/video-detail/hooks/useVideoDetailPage'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useSubtitlesStore } from '@/stores/subtitles'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

describe('Enhanced Settings (Sprint 3.5 4-Group User-Control Hub)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('persists themeMode, all 10 feature switches, and resumePlayback with optimistic UI and rollback on failure', async () => {
    const services = await setup()
    const updateSpy = vi.spyOn(services.settings, 'update')
    const page = useSettingsPage(services)

    // Minimalist defaults hydrated from bootstrap
    expect(page.vm.value.showHomeCategories).toBe(false)
    expect(page.vm.value.showSearchDiscovery).toBe(false)
    expect(page.vm.value.showDanmaku).toBe(false)
    expect(page.vm.value.showSubtitles).toBe(false)
    expect(page.vm.value.autoPlayNext).toBe(false)
    expect(page.vm.value.enableMiniPlayer).toBe(true)
    expect(page.vm.value.showComments).toBe(true)
    expect(page.vm.value.showRelated).toBe(true)
    expect(page.vm.value.showCommentBadges).toBe(false)
    expect(page.vm.value.showResumePrompt).toBe(false)
    expect(page.vm.value.showFollowingNav).toBe(false)
    expect(page.vm.value.showRankingNav).toBe(false)
    expect(page.vm.value.showVideoChapters).toBe(false)
    expect(page.vm.value.mobileNavPosition).toBe('auto')
    expect(page.vm.value.preferredVideoQuality).toBe('auto')
    expect(page.vm.value.preferredAudioQuality).toBe('auto')
    expect(page.vm.value.restoreQueueOnLaunch).toBe(false)

    await page.actions.setThemeMode('dark')
    expect(updateSpy).toHaveBeenCalledWith({ themeMode: 'dark' })
    expect(page.vm.value.themeMode).toBe('dark')
    expect(page.vm.value.followSystem).toBe(false)

    await page.actions.setFeatureSwitch('showFollowingNav', true)
    expect(updateSpy).toHaveBeenCalledWith({ showFollowingNav: true })
    expect(page.vm.value.showFollowingNav).toBe(true)

    await page.actions.setFeatureSwitch('showRankingNav', true)
    expect(updateSpy).toHaveBeenCalledWith({ showRankingNav: true })
    expect(page.vm.value.showRankingNav).toBe(true)

    await page.actions.setFeatureSwitch('showVideoChapters', true)
    expect(updateSpy).toHaveBeenCalledWith({ showVideoChapters: true })
    expect(page.vm.value.showVideoChapters).toBe(true)

    await page.actions.setMobileNavPosition('top')
    expect(updateSpy).toHaveBeenCalledWith({ mobileNavPosition: 'top' })
    expect(page.vm.value.mobileNavPosition).toBe('top')

    updateSpy.mockRejectedValueOnce(new Error('offline'))
    await page.actions.setMobileNavPosition('bottom')
    expect(page.vm.value.mobileNavPosition).toBe('top')
    expect(page.vm.value.message).toContain('保存失败')

    await page.actions.setFeatureSwitch('showHomeCategories', true)
    expect(updateSpy).toHaveBeenCalledWith({ showHomeCategories: true })
    expect(page.vm.value.showHomeCategories).toBe(true)

    await page.actions.setFeatureSwitch('autoPlayNext', true)
    expect(page.vm.value.autoPlayNext).toBe(true)
    expect(useQueueStore().autoNext).toBe(true)

    await page.actions.setFeatureSwitch('showSubtitles', true)
    expect(page.vm.value.showSubtitles).toBe(true)
    expect(useSubtitlesStore().enabled).toBe(true)

    await page.actions.setResumePlayback(false)
    expect(updateSpy).toHaveBeenCalledWith({ resumePlayback: false })
    expect(page.vm.value.resumePlayback).toBe(false)

    // Rollback on failure
    updateSpy.mockRejectedValueOnce(new Error('offline'))
    await page.actions.setFeatureSwitch('autoPlayNext', false)
    expect(page.vm.value.autoPlayNext).toBe(true)
    expect(useQueueStore().autoNext).toBe(true)
    expect(page.vm.value.message).toContain('保存失败')
  })

  it('renders 4 breathable hairline groups, borderless underline appearance options, accordion shortcuts, and 11 switches', async () => {
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/settings', component: { template: '<div />' } }, { path: '/plugins', component: { template: '<div />' } }],
    })
    await router.push('/settings')
    await router.isReady()

    const wrapper = mount(SettingsPageView, {
      global: { plugins: [router] },
      props: {
        storageLoaded: true,
        userName: '喵春',
        loggedIn: true,
        message: '',
        mediaStorage: { label: '播放缓存', sizeLabel: '12 MB', widthStyle: '20%' },
        totalStorageLabel: '60 MB',
        themeMode: 'dark',
      },
    })

    expect(wrapper.text()).toContain('账号与外观')
    expect(wrapper.text()).toContain('界面精简')
    expect(wrapper.text()).toContain('播放体验')
    expect(wrapper.text()).toContain('插件与存储')
    // REF-02: 5 optional nav entries collapsed into 导航栏入口定制 accordion
    expect(wrapper.find('[data-testid="settings-nav-accordion"]').exists()).toBe(true)
    expect(wrapper.text()).toContain('顶栏显示「动态」')
    expect(wrapper.text()).toContain('显示排行榜入口')
    expect(wrapper.text()).toContain('首页分类栏')
    expect(wrapper.text()).toContain('搜索热榜与历史')
    expect(wrapper.text()).toContain('后台迷你播放条')
    // CUT-07: redundant nested shortcut dialog trigger removed
    expect(wrapper.text()).not.toContain('在弹窗中查看快捷键一览')
    // CUT-08: duplicate showResumePrompt row removed, single honest 断点续播 kept
    expect(wrapper.text()).not.toContain('观看进度继续提示')
    expect(wrapper.text()).toContain('断点续播')
    // REF-04: neutral MiaoBili copy
    expect(wrapper.text()).toContain('视频字幕')
    expect(wrapper.text()).toContain('自动连播')
    expect(wrapper.text()).not.toContain('字幕与互动歌词')
    expect(wrapper.text()).not.toContain('自动连播下一首')
    expect(wrapper.find('m-segmented').exists()).toBe(false)
    expect(wrapper.text()).toContain('手机端导航位置')
    const themeRadios = wrapper.findAll('[aria-label="外观模式"] [role="radio"]')
    const navRadios = wrapper.findAll('[aria-label="手机端导航位置"] [role="radio"]')
    expect(themeRadios).toHaveLength(3)
    expect(navRadios).toHaveLength(3)
    expect(wrapper.find('m-accordion').exists()).toBe(true)
    expect(wrapper.text()).toContain('首选画质')
    expect(wrapper.text()).toContain('首选音质')
    expect(wrapper.text()).toContain('启动时恢复上次播放队列')
    expect(wrapper.find('[data-testid="settings-video-quality"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="settings-audio-quality"]').exists()).toBe(true)
    expect(wrapper.text()).toContain('播放器触控手势')
    expect(wrapper.find('[data-testid="settings-player-gestures"]').exists()).toBe(true)
    expect(wrapper.findAll('m-switch')).toHaveLength(19)

    // REF-02: disabling showComments dims & disables showCommentBadges child row
    await wrapper.setProps({ showComments: false })
    expect(wrapper.get('[data-testid="setting-comment-badges-row"]').classes()).toContain('is-disabled')
    expect(wrapper.get('m-switch[aria-label="评论等级与属地"]').attributes('disabled')).toBeDefined()

    await themeRadios[1]!.trigger('click')
    expect(wrapper.emitted('themeMode')?.[0]).toEqual(['light'])

    await navRadios[2]!.trigger('click')
    expect(wrapper.emitted('mobileNavPosition')?.[0]).toEqual(['top'])
  })

  it('exports and imports backups cleanly in Settings and surfaces calm error on malformed JSON', async () => {
    const services = await setup()
    const page = useSettingsPage(services)

    await page.actions.exportBackup()
    expect(page.vm.value.backupError).toBe(false)
    expect(page.vm.value.backupMessage).toContain('已导出备份')

    await page.actions.importBackup()
    expect(page.vm.value.backupError).toBe(false)
    expect(page.vm.value.backupMessage).toContain('已导入')

    vi.spyOn(services.system, 'openTextFile').mockResolvedValueOnce({
      canceled: false,
      filename: 'broken.json',
      content: '{broken',
      supported: true,
    })
    await page.actions.importBackup()
    expect(page.vm.value.backupError).toBe(true)
    expect(page.vm.value.backupMessage).toContain('格式无效')

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/settings', component: { template: '<div />' } }, { path: '/plugins', component: { template: '<div />' } }],
    })
    await router.push('/settings')
    await router.isReady()

    const wrapper = mount(SettingsPageView, {
      global: { plugins: [router] },
      props: {
        storageLoaded: true,
        userName: '喵春',
        loggedIn: true,
        message: '',
        mediaStorage: { label: '播放缓存', sizeLabel: '12 MB', widthStyle: '20%' },
        totalStorageLabel: '60 MB',
        backupMessage: page.vm.value.backupMessage,
        backupError: page.vm.value.backupError,
      },
    })
    expect(wrapper.find('[data-testid="settings-export-backup"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="settings-import-backup"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="backup-status"]').classes()).toContain('is-error')
    wrapper.unmount()
  })

  it('persists preferredVideoQuality, preferredAudioQuality, and restoreQueueOnLaunch with rollback on failure', async () => {
    const services = await setup()
    const updateSpy = vi.spyOn(services.settings, 'update')
    const page = useSettingsPage(services)

    await page.actions.setPreferredVideoQuality('1080p60')
    expect(updateSpy).toHaveBeenCalledWith({ preferredVideoQuality: '1080p60' })
    expect(page.vm.value.preferredVideoQuality).toBe('1080p60')

    await page.actions.setPreferredAudioQuality('flac')
    expect(updateSpy).toHaveBeenCalledWith({ preferredAudioQuality: 'flac' })
    expect(page.vm.value.preferredAudioQuality).toBe('flac')

    await page.actions.setFeatureSwitch('restoreQueueOnLaunch', true)
    expect(updateSpy).toHaveBeenCalledWith({ restoreQueueOnLaunch: true })
    expect(page.vm.value.restoreQueueOnLaunch).toBe(true)

    updateSpy.mockRejectedValueOnce(new Error('offline'))
    await page.actions.setPreferredAudioQuality('standard')
    expect(page.vm.value.preferredAudioQuality).toBe('flac')
    expect(page.vm.value.message).toContain('保存失败')
  })

  it('lazy-loads 关于与诊断 only on expand and copies redacted diagnostic summary (UXO #4)', async () => {
    const services = await setup()
    const diagSpy = vi.spyOn(services.diagnostics, 'summary')
    const writeText = vi.fn(async (_text: string) => undefined)
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText },
    })

    const page = useSettingsPage(services)
    expect(page.vm.value.diagnosticsOpen).toBe(false)
    expect(page.vm.value.diagnosticsSummary).toBeNull()
    expect(diagSpy).not.toHaveBeenCalled()

    page.actions.toggleDiagnostics(true)
    await vi.waitFor(() => expect(page.vm.value.diagnosticsSummary).not.toBeNull())
    expect(diagSpy).toHaveBeenCalledTimes(1)
    expect(page.vm.value.diagnosticsSummary!.appVersion).toBe('1.0.0')

    await page.actions.copyDiagnostics()
    expect(writeText).toHaveBeenCalledTimes(1)
    expect(writeText.mock.calls[0]![0]).toContain('MiaoBili v1.0.0')
    expect(page.vm.value.diagnosticsCopyState).toBe('copied')

    const wrapper = mount(SettingsPageView, {
      global: { stubs: { RouterLink: { template: '<a><slot /></a>' } } },
      props: {
        userName: '测试',
        loggedIn: true,
        message: '',
        mediaStorage: { label: '播放缓存', sizeLabel: '12 MB', widthStyle: '40%' },
        totalStorageLabel: '12 MB',
        diagnosticsOpen: true,
        diagnosticsSummary: page.vm.value.diagnosticsSummary,
        diagnosticsCopyState: page.vm.value.diagnosticsCopyState,
      },
    })
    expect(wrapper.find('[data-testid="settings-diagnostics-section"]').exists()).toBe(true)
    expect(wrapper.text()).toContain('MiaoBili v1.0.0')
    expect(wrapper.text()).toContain('已复制脱敏摘要')
    wrapper.unmount()
  })

  it('truthfully resumes playback from watch history when resumePlayback is enabled and starts from 0 when disabled (CUT-08)', async () => {
    const services = await setup()
    const settingsStore = useSettingsStore()
    const playerStore = usePlayerStore()

    // MockNativeTransport seeds video-1 in watch history at 42_000ms
    expect(settingsStore.settings.resumePlayback).toBe(true)
    const detailOn = useVideoDetailPage(services, 'video-1', vi.fn())
    await detailOn.actions.load()
    await detailOn.actions.autoplay()
    expect(playerStore.session?.positionMs).toBe(42_000)

    // Turn resumePlayback OFF -> opening starts cleanly from 0
    playerStore.replace(null)
    settingsStore.patch({ resumePlayback: false })
    const detailOff = useVideoDetailPage(services, 'video-1', vi.fn())
    await detailOff.actions.load()
    await detailOff.actions.autoplay()
    expect(playerStore.session?.positionMs).toBe(0)
  })
})
