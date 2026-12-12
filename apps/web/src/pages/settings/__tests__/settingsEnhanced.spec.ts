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
import { useQueueStore } from '@/stores/queue'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

describe('Enhanced Settings', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('updates themeMode, autoNext, and resumePlayback with optimistic UI and rollback on failure', async () => {
    const services = await setup()
    const updateSpy = vi.spyOn(services.settings, 'update')
    const page = useSettingsPage(services)

    await page.actions.setThemeMode('dark')
    expect(updateSpy).toHaveBeenCalledWith({ themeMode: 'dark' })
    expect(page.vm.value.themeMode).toBe('dark')
    expect(page.vm.value.followSystem).toBe(false)

    await page.actions.setAutoNext(false)
    expect(updateSpy).toHaveBeenCalledWith({ autoNext: false })
    expect(page.vm.value.autoNext).toBe(false)
    expect(useQueueStore().autoNext).toBe(false)

    await page.actions.setResumePlayback(false)
    expect(updateSpy).toHaveBeenCalledWith({ resumePlayback: false })
    expect(page.vm.value.resumePlayback).toBe(false)

    updateSpy.mockRejectedValueOnce(new Error('offline'))
    await page.actions.setAutoNext(true)
    expect(page.vm.value.autoNext).toBe(false)
    expect(useQueueStore().autoNext).toBe(false)
    expect(page.vm.value.message).toContain('保存失败')
  })

  it('renders theme mode segmented control and playback switches', async () => {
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
        autoNext: true,
        resumePlayback: true,
      },
    })

    expect(wrapper.text()).toContain('外观')
    expect(wrapper.text()).toContain('自动连播')
    expect(wrapper.text()).toContain('断点续播')
    expect(wrapper.find('m-segmented').exists()).toBe(true)
    expect(wrapper.findAll('m-switch')).toHaveLength(2)
  })
})
