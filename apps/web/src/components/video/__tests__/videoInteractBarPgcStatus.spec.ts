import { nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import VideoInteractBar from '@/components/video/VideoInteractBar.vue'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import { usePgcFollowStore } from '@/stores/pgcFollow'
import type { PgcMeta } from '@/types/app'

async function createAuthedServices() {
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  return { transport, services }
}

function makePgcMeta(overrides: Partial<PgcMeta> = {}): PgcMeta {
  return {
    seasonId: overrides.seasonId ?? 23850,
    epId: overrides.epId ?? 199612,
    mediaId: overrides.mediaId ?? 100850,
    seasonType: overrides.seasonType ?? 1,
    seasonTitle: overrides.seasonTitle ?? '经典番剧',
    epTitle: overrides.epTitle ?? '第1话 序章',
    badge: overrides.badge ?? '会员',
    publishStatus: overrides.publishStatus ?? '已完结',
    ratingScore: overrides.ratingScore ?? '9.7',
    following: overrides.following ?? false,
    followStatus: overrides.followStatus === undefined ? null : overrides.followStatus,
    isPreview: overrides.isPreview ?? false,
    canInteract: overrides.canInteract ?? true,
  }
}

describe('Sprint 21 Pillar 2 — VideoInteractBar PGC Follow Status Popover', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  afterEach(() => {
    vi.restoreAllMocks()
    vi.useRealTimers()
  })

  it('renders zero PGC follow DOM for ordinary UGC videos', async () => {
    const { services } = await createAuthedServices()
    const wrapper = mount(VideoInteractBar, {
      props: {
        videoId: 'BV1xx411c7mD',
        authorId: '12345',
        authorName: '测试 UP 主',
        alreadyFavorite: false,
        pgc: null,
      },
      global: {
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    try {
      expect(wrapper.find('[data-testid="pgc-follow-btn"]').exists()).toBe(false)
      expect(wrapper.find('[data-testid="pgc-follow-status-menu"]').exists()).toBe(false)
      expect(wrapper.find('.pgc-follow-wrap').exists()).toBe(false)
    } finally {
      wrapper.unmount()
    }
  })

  it('executes 1-tap direct follow when unfollowed, marks pgcFollowStore stale, and blocks guests cleanly', async () => {
    const { services } = await createAuthedServices()
    const authStore = useAuthStore()
    const pgcFollowStore = usePgcFollowStore()
    const followSpy = vi.spyOn(services.pgc, 'follow')

    // Guest guard first
    const savedUser = authStore.user
    authStore.replace('anonymous', null)
    const guestWrapper = mount(VideoInteractBar, {
      props: {
        videoId: 'ep199612',
        authorName: '哔哩哔哩番剧',
        alreadyFavorite: false,
        pgc: makePgcMeta({ following: false, followStatus: null }),
      },
      global: {
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    try {
      await guestWrapper.get('[data-testid="pgc-follow-btn"]').trigger('click')
      expect(followSpy).not.toHaveBeenCalled()
      expect(guestWrapper.text()).toContain('登录')
    } finally {
      guestWrapper.unmount()
    }

    // Authenticated 1-tap follow
    authStore.replace('authenticated', savedUser)
    const wrapper = mount(VideoInteractBar, {
      props: {
        videoId: 'ep199612',
        authorName: '哔哩哔哩番剧',
        alreadyFavorite: false,
        pgc: makePgcMeta({ following: false, followStatus: null }),
      },
      global: {
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    try {
      const btn = wrapper.get('[data-testid="pgc-follow-btn"]')
      expect(btn.text()).toContain('追番')
      expect(btn.find('.follow-caret').exists()).toBe(false)
      expect(btn.attributes('aria-haspopup')).toBeUndefined()

      await btn.trigger('click')
      await vi.waitFor(() => {
        expect(followSpy).toHaveBeenCalledWith({ seasonId: 23850, follow: true })
        expect(btn.text()).toContain('已追番')
        expect(wrapper.emitted('pgcFollowChange')).toEqual([[true]])
        expect(pgcFollowStore.stale).toBe(true)
      })
      expect(wrapper.find('[data-testid="pgc-follow-status-menu"]').exists()).toBe(false)
      expect(btn.find('.follow-caret').exists()).toBe(true)
    } finally {
      wrapper.unmount()
    }
  })

  it('opens status popover when followed, switches status via updateFollowStatus, treats same status as 0-RPC no-op, and marks store stale', async () => {
    const { services } = await createAuthedServices()
    const pgcFollowStore = usePgcFollowStore()
    const updateSpy = vi.spyOn(services.pgc, 'updateFollowStatus')

    const wrapper = mount(VideoInteractBar, {
      props: {
        videoId: 'ep199612',
        authorName: '哔哩哔哩番剧',
        alreadyFavorite: false,
        pgc: makePgcMeta({ following: true, followStatus: 2 }),
      },
      global: {
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    try {
      const btn = wrapper.get('[data-testid="pgc-follow-btn"]')
      expect(btn.text()).toContain('在看')
      expect(btn.attributes('aria-haspopup')).toBe('menu')
      expect(btn.attributes('aria-expanded')).toBe('false')

      // Open popover
      await btn.trigger('click')
      await nextTick()
      expect(btn.attributes('aria-expanded')).toBe('true')
      expect(wrapper.find('[data-testid="pgc-follow-status-menu"]').exists()).toBe(true)
      expect(wrapper.get('[data-testid="pgc-status-option-2"]').attributes('aria-checked')).toBe('true')
      expect(wrapper.get('[data-testid="pgc-status-unfollow"]').text()).toContain('取消追番')

      // Clicking current status (2=在看) closes popover with 0 RPC calls
      await wrapper.get('[data-testid="pgc-status-option-2"]').trigger('click')
      await nextTick()
      expect(updateSpy).not.toHaveBeenCalled()
      expect(wrapper.find('[data-testid="pgc-follow-status-menu"]').exists()).toBe(false)

      // Re-open & switch to 3=看过
      await btn.trigger('click')
      await nextTick()
      await wrapper.get('[data-testid="pgc-status-option-3"]').trigger('click')
      await vi.waitFor(() => {
        expect(updateSpy).toHaveBeenCalledWith({ seasonId: 23850, status: 3 })
        expect(btn.text()).toContain('看过')
        expect(wrapper.text()).toContain('已标记为「看过」')
        expect(pgcFollowStore.stale).toBe(true)
      })
      expect(wrapper.find('[data-testid="pgc-follow-status-menu"]').exists()).toBe(false)
    } finally {
      wrapper.unmount()
    }
  })

  it('rolls back status label and displays humanized Chinese feedback (zero raw API code leak) when updateFollowStatus rejects', async () => {
    const { services } = await createAuthedServices()
    vi.spyOn(services.pgc, 'updateFollowStatus').mockRejectedValueOnce(
      new Error('Bilibili returned API code -352: risk control'),
    )

    const wrapper = mount(VideoInteractBar, {
      props: {
        videoId: 'ep199612',
        authorName: '哔哩哔哩番剧',
        alreadyFavorite: false,
        pgc: makePgcMeta({ following: true, followStatus: 2 }),
      },
      global: {
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    try {
      const btn = wrapper.get('[data-testid="pgc-follow-btn"]')
      await btn.trigger('click')
      await nextTick()
      await wrapper.get('[data-testid="pgc-status-option-1"]').trigger('click')
      await vi.waitFor(() => {
        expect(wrapper.find('.feedback-bar').exists()).toBe(true)
      })
      // Rolled back cleanly to 在看
      expect(btn.text()).toContain('在看')
      const feedbackText = wrapper.get('.feedback-bar').text()
      expect(feedbackText).not.toContain('Bilibili returned API code')
      expect(feedbackText).not.toContain('-352')
    } finally {
      wrapper.unmount()
    }
  })

  it('supports unfollow via popover danger item, rolls back on error, and works for legacy aid=0 PGC seasons', async () => {
    const { services } = await createAuthedServices()
    const pgcFollowStore = usePgcFollowStore()
    const followSpy = vi.spyOn(services.pgc, 'follow')

    const wrapper = mount(VideoInteractBar, {
      props: {
        videoId: 'ep216794',
        authorName: '哔哩哔哩纪录片',
        alreadyFavorite: false,
        pgc: makePgcMeta({
          seasonId: 24439,
          epId: 216794,
          seasonType: 3,
          seasonTitle: '人生一串',
          following: true,
          followStatus: 2,
          canInteract: false, // legacy aid == 0
        }),
      },
      global: {
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    try {
      const btn = wrapper.get('[data-testid="pgc-follow-btn"]')
      expect(btn.attributes('disabled')).toBeUndefined()

      // 1. Failure rollback preserves followed status
      followSpy.mockRejectedValueOnce(new Error('NETWORK_ERROR'))
      await btn.trigger('click')
      await nextTick()
      expect(wrapper.get('[data-testid="pgc-status-unfollow"]').text()).toContain('取消追剧')
      await wrapper.get('[data-testid="pgc-status-unfollow"]').trigger('click')
      await vi.waitFor(() => {
        expect(wrapper.find('.feedback-bar').exists()).toBe(true)
      })
      expect(btn.text()).toContain('在看')

      // 2. Success unfollow resets button to 追剧 and emits pgcFollowChange(false)
      followSpy.mockResolvedValueOnce({ seasonId: 24439, following: false })
      await btn.trigger('click')
      await nextTick()
      await wrapper.get('[data-testid="pgc-status-unfollow"]').trigger('click')
      await vi.waitFor(() => {
        expect(followSpy).toHaveBeenLastCalledWith({ seasonId: 24439, follow: false })
        expect(btn.text()).toContain('追剧')
      })
      expect(btn.find('.follow-caret').exists()).toBe(false)
      expect(wrapper.emitted('pgcFollowChange')).toEqual([[false]])
      expect(pgcFollowStore.stale).toBe(true)
    } finally {
      wrapper.unmount()
    }
  })

  it('dismisses status popover on Escape (restoring focus to trigger) and on backdrop click', async () => {
    const { services } = await createAuthedServices()
    const wrapper = mount(VideoInteractBar, {
      props: {
        videoId: 'ep199612',
        authorName: '哔哩哔哩番剧',
        alreadyFavorite: false,
        pgc: makePgcMeta({ following: true, followStatus: 1 }),
      },
      global: {
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    try {
      const btn = wrapper.get('[data-testid="pgc-follow-btn"]')
      expect(btn.text()).toContain('想看')

      // Open -> Escape closes & restores focus
      await btn.trigger('click')
      await nextTick()
      expect(wrapper.find('[data-testid="pgc-follow-status-menu"]').exists()).toBe(true)
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
      await nextTick()
      expect(wrapper.find('[data-testid="pgc-follow-status-menu"]').exists()).toBe(false)
      expect(document.activeElement).toBe(btn.element)

      // Open -> Backdrop click closes cleanly
      await btn.trigger('click')
      await nextTick()
      expect(wrapper.find('[data-testid="pgc-status-backdrop"]').exists()).toBe(true)
      await wrapper.get('[data-testid="pgc-status-backdrop"]').trigger('click')
      await nextTick()
      expect(wrapper.find('[data-testid="pgc-follow-status-menu"]').exists()).toBe(false)
    } finally {
      wrapper.unmount()
    }
  })
})
