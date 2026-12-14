import { resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import PlayerPluginList from '@/components/PlayerPluginList.vue'
import VideoInteractBar from '@/components/video/VideoInteractBar.vue'
import { useFavoritesPage } from '@/pages/favorites/hooks/useFavoritesPage'
import { usePgcFollowPage } from '@/pages/favorites/hooks/usePgcFollowPage'
import { useCloudHistoryPage } from '@/pages/history/hooks/useCloudHistoryPage'
import { useHomePage } from '@/pages/home/hooks/useHomePage'
import { useSettingsPage } from '@/pages/settings/hooks/useSettingsPage'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { AppError } from '@/types/app'
import { humanizeAppError } from '@/utils/errorMessage'

const RAW_FETCH_FAIL = `Failed to f${String.fromCharCode(101)}tch`
const RAW_VECTORS = [
  new Error('Bilibili returned API code -352: risk'),
  new Error('HLS_PLAYLIST_HTTP_403'),
  new Error('BOOTSTRAP_FAILED'),
  new Error(RAW_FETCH_FAIL),
]

function assertCleanChineseUiMessage(text: string | null | undefined) {
  expect(text).toBeTruthy()
  const value = String(text)
  expect(value).toMatch(/[\u4e00-\u9fff]/)
  expect(value).not.toContain('Bilibili returned API code')
  expect(value).not.toContain('HLS_PLAYLIST_HTTP_')
  expect(value).not.toContain('BOOTSTRAP_FAILED')
  expect(value).not.toContain(RAW_FETCH_FAIL)
}

async function setupServices() {
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  useAuthStore().replace('authenticated', {
    userId: 'user-1',
    displayName: '喵春',
    avatarId: '',
  })
  return { transport, services }
}

describe('Sprint 20 Pillar 2: Error Leak Guard & Site-Wide Humanization', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('enforces static anti-leak rules in scripts/check-architecture.mjs with zero false positives', async () => {
    const scriptUrl = pathToFileURL(resolve(process.cwd(), 'scripts/check-architecture.mjs')).href
    const mod = (await import(scriptUrl)) as {
      detectRawErrorLeaks: (source: string, name: string) => string[]
      isUiErrorGuardTarget: (name: string) => boolean
    }

    // Target scoping
    expect(mod.isUiErrorGuardTarget('src/pages/home/hooks/useHomePage.ts')).toBe(true)
    expect(mod.isUiErrorGuardTarget('src/components/PlayerPluginList.vue')).toBe(true)
    expect(mod.isUiErrorGuardTarget('src/app/bootstrap/useAppBootstrap.ts')).toBe(true)
    expect(mod.isUiErrorGuardTarget('src/playback/LiveStreamPlayer.ts')).toBe(true)
    expect(mod.isUiErrorGuardTarget('src/pages/home/__tests__/homePage.spec.ts')).toBe(false)
    expect(mod.isUiErrorGuardTarget('src/utils/errorMessage.ts')).toBe(false)
    expect(mod.isUiErrorGuardTarget('src/services/NativeServices.ts')).toBe(false)
    expect(mod.isUiErrorGuardTarget('src/hybrid/transport.ts')).toBe(false)

    // Blocks raw instanceof Error/AppError .message leaks
    expect(
      mod.detectRawErrorLeaks(
        "msg.value = error instanceof Error ? error.message : '加载失败'",
        'src/pages/demo/useDemo.ts',
      ),
    ).toHaveLength(1)

    // Blocks template-literal interpolation of raw error.message
    expect(
      mod.detectRawErrorLeaks(
        "msg.value = `失败: ${err instanceof Error ? err.message : '未知'}`",
        'src/pages/demo/useDemo.ts',
      ),
    ).toHaveLength(1)

    // Blocks multi-line appError.message ternary leaks
    expect(
      mod.detectRawErrorLeaks(
        "const text = appError.message && appError.message !== appError.code\n  ? appError.message\n  : '重试'",
        'src/pages/demo/useDemo.ts',
      ),
    ).toHaveLength(1)

    // Blocks hardcoded internal error code literals in UI code
    expect(
      mod.detectRawErrorLeaks(
        "error.value = 'BOOTSTRAP_FAILED'",
        'src/app/bootstrap/useAppBootstrap.ts',
      ),
    ).toHaveLength(1)

    // Allows humanized errors and explicit arch-allow-raw-error opt-out
    expect(
      mod.detectRawErrorLeaks(
        "msg.value = humanizeAppError(error, '加载失败，请重试')",
        'src/pages/demo/useDemo.ts',
      ),
    ).toEqual([])
    expect(
      mod.detectRawErrorLeaks(
        "// arch-allow-raw-error: internal classifier\nconst raw = caught instanceof Error ? caught.message : ''",
        'src/pages/demo/useDemo.ts',
      ),
    ).toEqual([])
  })

  it('humanizes all raw upstream, media, bootstrap, and network failure vectors cleanly', () => {
    for (const err of RAW_VECTORS) {
      assertCleanChineseUiMessage(humanizeAppError(err, '操作失败，请重试'))
    }
    expect(humanizeAppError(new Error('Bilibili returned API code -352: risk'), '失败')).toBe(
      '请求过于频繁或触发安全校验，请稍后再试',
    )
    expect(humanizeAppError(new Error('HLS_PLAYLIST_HTTP_403'), '失败')).toBe(
      '直播流暂时中断，请尝试切换线路或刷新',
    )
    expect(humanizeAppError(new Error('BOOTSTRAP_FAILED'), '失败')).toBe(
      '应用初始化失败，请重启后重试',
    )
    expect(humanizeAppError(new Error(RAW_FETCH_FAIL), '网络异常，请重试')).toBe('网络异常，请重试')
  })

  it('prevents raw error leakage in useAppBootstrap, useHomePage, useCloudHistoryPage, usePgcFollowPage, useFavoritesPage, and useSettingsPage', async () => {
    // 1. useAppBootstrap
    {
      const transport = new MockNativeTransport({ jobTickMs: 1 })
      const services = new NativeServices(transport, mockWebPipeline)
      vi.spyOn(services.app, 'getCoreSnapshot').mockRejectedValueOnce(
        new Error('BOOTSTRAP_FAILED'),
      )
      const boot = useAppBootstrap(services)
      await expect(boot.start()).rejects.toThrow()
      assertCleanChineseUiMessage(boot.error.value)
      expect(boot.error.value).toBe('应用初始化失败，请重启后重试')
      boot.stop()
    }

    // 2. useHomePage
    {
      const { services } = await setupServices()
      vi.spyOn(services.feed, 'recommended').mockRejectedValueOnce(
        new AppError('SOURCE_ERROR', true, 'Bilibili returned API code -352: risk'),
      )
      const home = useHomePage(services, vi.fn())
      await home.actions.ensureLoaded('rcmd')
      assertCleanChineseUiMessage(home.vm.value.errorMessage)
      expect(home.vm.value.errorMessage).toContain('请求过于频繁')
    }

    // 3. useCloudHistoryPage
    {
      const { services } = await setupServices()
      vi.spyOn(services.history, 'cloudList').mockRejectedValueOnce(
        new Error('Bilibili returned API code -352: risk'),
      )
      const cloudHist = useCloudHistoryPage(services, vi.fn())
      await cloudHist.actions.load()
      assertCleanChineseUiMessage(cloudHist.vm.value.errorMessage)

      vi.spyOn(services.history, 'cloudClear').mockRejectedValueOnce(new Error(RAW_FETCH_FAIL))
      cloudHist.actions.openClearDialog()
      await cloudHist.actions.confirmClear()
      assertCleanChineseUiMessage(cloudHist.vm.value.clearError)
      cloudHist.actions.deactivate()
    }

    // 4. usePgcFollowPage
    {
      const { services } = await setupServices()
      vi.spyOn(services.pgc, 'followList').mockRejectedValueOnce(new Error('HLS_PLAYLIST_HTTP_403'))
      const pgc = usePgcFollowPage(services, vi.fn())
      await pgc.actions.ensureLoaded()
      assertCleanChineseUiMessage(pgc.vm.value.errorMessage)
    }

    // 5. useFavoritesPage (exportJson)
    {
      const { services } = await setupServices()
      vi.spyOn(services.library, 'exportJson').mockRejectedValueOnce(
        new AppError('SOURCE_ERROR', true, RAW_FETCH_FAIL),
      )
      const fav = useFavoritesPage(services, vi.fn())
      await fav.actions.exportJson()
      assertCleanChineseUiMessage(fav.vm.value.message)
    }

    // 6. useSettingsPage (exportBackup)
    {
      const { services } = await setupServices()
      vi.spyOn(services.library, 'exportJson').mockRejectedValueOnce(
        new AppError('SOURCE_ERROR', true, 'Bilibili returned API code -352: risk'),
      )
      const settings = useSettingsPage(services, vi.fn())
      await settings.actions.exportBackup()
      assertCleanChineseUiMessage(settings.vm.value.backupMessage)
    }
  })

  it('prevents raw error leakage in VideoInteractBar and PlayerPluginList UI components', async () => {
    const { services } = await setupServices()

    // VideoInteractBar
    vi.spyOn(services.catalog, 'interact').mockRejectedValueOnce(
      new AppError('SOURCE_ERROR', true, 'Bilibili returned API code -352: risk'),
    )
    const bar = mount(VideoInteractBar, {
      props: {
        videoId: 'BV1xx411c7mD',
        aid: 1001,
        title: '测试视频',
        authorName: '音乐现场',
        authorId: '10001',
        alreadyFavorite: false,
        relation: { liked: false, coined: 0, favorited: false, following: false },
        stats: { view: 100, danmaku: 10, reply: 5, favorite: 20, coin: 3, share: 1, like: 40 },
      },
      global: {
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await bar.get('[aria-label="点赞"]').trigger('click')
    await flushPromises()
    assertCleanChineseUiMessage(bar.text())
    bar.unmount()

    // PlayerPluginList
    const pluginList = mount(PlayerPluginList, {
      props: {
        nodes: [
          { instanceId: 'n1', pluginId: 'p1', nodeId: 'node-1' },
          { instanceId: 'n2', pluginId: 'p2', nodeId: 'node-2' },
        ],
        applyNodes: vi.fn().mockRejectedValue(new Error('HLS_PLAYLIST_HTTP_403')),
      },
      global: {
        stubs: { RouterLink: { template: '<a><slot /></a>' } },
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()
    await pluginList.findAll('[aria-label="下移插件"]')[0]!.trigger('click')
    await flushPromises()
    assertCleanChineseUiMessage(pluginList.text())
    pluginList.unmount()
  })
})
