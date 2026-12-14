import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import FollowingPageView from '@/pages/following/components/FollowingPageView.vue'
import { useFollowingPage } from '@/pages/following/hooks/useFollowingPage'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'

async function setup() {
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  return { transport, services }
}

describe('FollowingPage live users discovery (Pillar 2)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('fetches liveUsers within the single following.portal RPC with zero extra live.followed requests, isolates ARIA role="group" with 1px divider, and navigates to /live/{roomId}', async () => {
    const { transport, services } = await setup()
    const requestSpy = vi.spyOn(transport, 'request')
    const liveFollowedSpy = vi.spyOn(services.live, 'followed')
    const visited: Array<string | { path: string; query?: Record<string, string> }> = []
    const page = useFollowingPage(services, (to) => visited.push(to))

    await page.actions.ensureLoaded()

    const portalCalls = requestSpy.mock.calls.filter(([method]) => method === 'following.portal')
    const liveFollowedCalls = requestSpy.mock.calls.filter(([method]) => method === 'live.followed')
    expect(portalCalls).toHaveLength(1)
    expect(liveFollowedCalls).toHaveLength(0)
    expect(liveFollowedSpy).not.toHaveBeenCalled()

    expect(page.vm.value.ups.length).toBeGreaterThan(0)
    expect(page.vm.value.liveUsers?.length ?? 0).toBeGreaterThan(0)

    const firstLive = page.vm.value.liveUsers![0]!
    const wrapper = mount(FollowingPageView, {
      props: {
        model: page.vm.value,
      },
      attrs: {
        onOpenLiveRoom: (roomId: number) => page.actions.openLiveRoom(roomId),
      },
    })

    const strip = wrapper.find('.up-strip')
    expect(strip.exists()).toBe(true)
    expect(strip.attributes('data-no-pull-refresh')).toBe('true')

    const liveGroup = wrapper.find('[data-testid="following-live-strip"]')
    expect(liveGroup.exists()).toBe(true)
    expect(liveGroup.attributes('role')).toBe('group')
    expect(liveGroup.attributes('aria-label')).toBe('正在直播的关注主播')

    const tablist = wrapper.find('[role="tablist"]')
    expect(tablist.exists()).toBe(true)
    // Live anchor group MUST NOT be nested inside role="tablist"
    expect(tablist.find('[data-testid="following-live-strip"]').exists()).toBe(false)
    expect(tablist.find('[data-testid="following-live-item"]').exists()).toBe(false)

    const divider = wrapper.find('[data-testid="following-live-divider"]')
    expect(divider.exists()).toBe(true)
    expect(divider.attributes('aria-hidden')).toBe('true')

    const liveItems = wrapper.findAll('[data-testid="following-live-item"]')
    expect(liveItems).toHaveLength(page.vm.value.liveUsers!.length)
    expect(liveItems[0]!.attributes('aria-label')).toBe(`进入 ${firstLive.name} 的直播间：${firstLive.title}`)
    expect(liveItems[0]!.find('.up-live-dot').exists()).toBe(true)
    expect(liveItems[0]!.find('.up-live-sub').text()).toBe('直播中')

    await liveItems[0]!.trigger('click')
    expect(visited).toEqual([`/live/${firstLive.roomId}`])

    wrapper.unmount()
  })

  it('renders strictly 0 DOM for live strip and divider when liveUsers is empty', async () => {
    const { transport, services } = await setup()
    transport.setFollowingLiveUsers([])
    const page = useFollowingPage(services, () => undefined)

    await page.actions.ensureLoaded()
    expect(page.vm.value.ups.length).toBeGreaterThan(0)
    expect(page.vm.value.liveUsers).toEqual([])

    const wrapper = mount(FollowingPageView, {
      props: { model: page.vm.value },
    })

    expect(wrapper.find('[data-testid="following-live-strip"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="following-live-item"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="following-live-divider"]').exists()).toBe(false)
    // Existing UP filter tablist still renders normally
    expect(wrapper.find('[role="tablist"]').exists()).toBe(true)
    wrapper.unmount()
  })

  it('renders strictly 0 DOM and makes 0 portal requests in guest mode', async () => {
    const { transport, services } = await setup()
    const authStore = useAuthStore()
    authStore.status = 'anonymous'
    authStore.user = null

    const requestSpy = vi.spyOn(transport, 'request')
    const page = useFollowingPage(services, () => undefined)

    await page.actions.ensureLoaded()
    expect(requestSpy.mock.calls.filter(([method]) => method === 'following.portal')).toHaveLength(0)
    expect(page.vm.value.loggedIn).toBe(false)
    expect(page.vm.value.liveUsers).toEqual([])

    const wrapper = mount(FollowingPageView, {
      props: { model: page.vm.value },
    })

    expect(wrapper.find('[data-testid="following-login-gate"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="following-live-strip"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="following-live-item"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="following-live-divider"]').exists()).toBe(false)
    wrapper.unmount()
  })

  it('filters blocked UPs out of liveUsers and omits divider when ups is empty', async () => {
    const { transport, services } = await setup()
    transport.setFollowingLiveUsers([
      {
        mid: '90001',
        name: '被屏蔽主播',
        avatarResourceId: 'mock-avatar-1',
        roomId: 123456,
        title: '不应出现',
      },
      {
        mid: '90002',
        name: '声景直播间',
        avatarResourceId: 'mock-avatar-2',
        roomId: 654321,
        title: '黑胶试听夜',
      },
    ])
    const blocklist = useBlocklistStore()
    blocklist.hydrate({ keywords: [], ups: [{ mid: '90001', name: '被屏蔽主播', createdAt: Date.now() }] })

    const page = useFollowingPage(services, () => undefined)
    await page.actions.ensureLoaded()

    expect(page.vm.value.liveUsers?.map((u) => u.mid)).toEqual(['90002'])

    // Even when ups is empty, live strip renders without divider
    const wrapper = mount(FollowingPageView, {
      props: {
        model: {
          ...page.vm.value,
          ups: [],
        },
      },
    })
    expect(wrapper.find('[data-testid="following-live-strip"]').exists()).toBe(true)
    expect(wrapper.findAll('[data-testid="following-live-item"]')).toHaveLength(1)
    expect(wrapper.find('[data-testid="following-live-divider"]').exists()).toBe(false)
    expect(wrapper.find('.up-strip [role="tablist"]').exists()).toBe(false)
    wrapper.unmount()
  })
})
