import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import SpacePageView from '@/pages/space/components/SpacePageView.vue'
import { useSpacePage } from '@/pages/space/hooks/useSpacePage'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { AppError } from '@/types/app'

async function setup() {
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  return services
}

describe('SpacePage', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('loads UP profile and videos, toggles follow optimistically, sorts, and filters', async () => {
    const services = await setup()
    const interactSpy = vi.spyOn(services.catalog, 'interact')
    const videosSpy = vi.spyOn(services.space, 'videos')
    const visited: string[] = []
    const page = useSpacePage(services, '10001', (path) => visited.push(path))

    await page.actions.load()
    expect(page.vm.value.profileStatus).toBe('ready')
    expect(page.vm.value.profile?.name).toBeTruthy()
    expect(page.vm.value.videosStatus).toBe('ready')
    expect(page.vm.value.videos.length).toBeGreaterThan(0)

    const initialFollowing = page.vm.value.profile!.following
    await page.actions.toggleFollow()
    expect(interactSpy).toHaveBeenCalledWith({
      action: initialFollowing ? 'unfollow' : 'follow',
      targetMid: '10001',
    })
    expect(page.vm.value.profile!.following).toBe(!initialFollowing)

    page.actions.setOrder('click')
    await vi.waitFor(() => expect(videosSpy).toHaveBeenLastCalledWith(expect.objectContaining({ mid: '10001', order: 'click' })))

    page.actions.setKeyword('不存在的关键词xyz')
    await page.actions.searchVideos()
    expect(page.vm.value.videosStatus).toBe('empty')
  })

  it('keeps profile visible and shows login prompt when space.videos returns guest auth/rate-limit error', async () => {
    const services = await setup()
    useAuthStore().replace('anonymous', null)
    vi.spyOn(services.space, 'videos').mockRejectedValueOnce(new AppError('AUTH_REQUIRED', false, 'guest rate limit -352'))
    const visited: string[] = []
    const page = useSpacePage(services, '10001', (path) => visited.push(path))

    await page.actions.load()
    expect(page.vm.value.profileStatus).toBe('ready')
    expect(page.vm.value.profile).not.toBeNull()
    expect(page.vm.value.videosStatus).toBe('error')
    expect(page.vm.value.videosRequireLogin).toBe(true)
    expect(page.vm.value.videosError).toBe('登录后查看该 UP 主全部投稿')

    const wrapper = mount(SpacePageView, {
      props: {
        model: page.vm.value,
        loadMoreTrigger: () => undefined,
      },
    })
    expect(wrapper.text()).toContain(page.vm.value.profile!.name)
    expect(wrapper.text()).toContain('登录后查看该 UP 主全部投稿')
    expect(wrapper.text()).toContain('去登录')
    expect(wrapper.text()).toContain('重试')
  })
})
