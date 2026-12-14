import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'
import VideoTile, { type VideoTileItem } from '@/components/media/VideoTile.vue'
import VideoTileContextMenu from '@/components/media/VideoTileContextMenu.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useQueueStore } from '@/stores/queue'
import { useTileMenuStore } from '@/stores/tileMenu'
import { useWatchLaterStore } from '@/stores/watchLater'

function makeRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/login', component: { template: '<div>login</div>' } },
      { path: '/space/:mid', component: { template: '<div>space</div>' } },
    ],
  })
}

function makeTile(index: number): VideoTileItem {
  return {
    videoId: `video-${index}`,
    bvid: `BV1tile000${index}`,
    aid: 100_000 + index,
    title: `测试音乐现场 ${index}`,
    authorName: `UP主${index}`,
    authorId: `mid-${index}`,
    coverUrl: `/cover-${index}.jpg`,
    durationLabel: '04:15',
    durationMs: 255_000,
    playCountLabel: '12万',
  }
}

async function mountHost(options?: {
  authenticated?: boolean
  removeLabel?: string
  showMenu?: boolean
}) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  const router = makeRouter()
  await router.push('/')
  await router.isReady()

  const authStore = useAuthStore(pinia)
  if (options?.authenticated) {
    authStore.replace('authenticated', {
      userId: '10001',
      displayName: '测试用户',
      avatarId: '',
    })
  }

  const onRemoveSpy = vi.fn()
  const onOpenSpy = vi.fn()
  const tiles = [makeTile(1), makeTile(2), makeTile(3)]

  const Host = defineComponent({
    components: { VideoTile, VideoTileContextMenu },
    setup() {
      return {
        tiles,
        removeLabel: options?.removeLabel ?? '',
        showMenu: options?.showMenu ?? true,
        onRemoveSpy,
        onOpenSpy,
      }
    },
    template: `
      <div class="tile-grid">
        <VideoTile
          v-for="tile in tiles"
          :key="tile.videoId"
          :video="tile"
          :menu-remove-label="removeLabel"
          :show-menu="showMenu"
          @open="onOpenSpy"
          @menu-remove="onRemoveSpy(tile.videoId)"
        />
        <VideoTileContextMenu />
      </div>
    `,
  })

  const wrapper = mount(Host, {
    global: {
      plugins: [pinia, router],
      provide: { [SERVICES_KEY as symbol]: services },
    },
    attachTo: document.body,
  })
  await flushPromises()
  return { wrapper, pinia, services, router, onRemoveSpy, onOpenSpy }
}

afterEach(() => {
  document.body.replaceChildren()
  vi.useRealTimers()
  vi.restoreAllMocks()
})

describe('Singleton VideoTileContextMenu + VideoTile', () => {
  it('renders 0 menu/backdrop DOM nodes at rest across multiple tiles and guarantees max 1 open menu', async () => {
    const { wrapper, onOpenSpy } = await mountHost()
    try {
      expect(document.body.querySelector('[data-testid="tile-context-menu"]')).toBeNull()
      expect(document.body.querySelector('[data-testid="tile-menu-backdrop"]')).toBeNull()
      expect(wrapper.find('.tile-actions').exists()).toBe(false)

      const triggers = wrapper.findAll('.tile-menu-btn')
      expect(triggers).toHaveLength(3)

      // Clicking ··· opens singleton menu without triggering card navigation
      await triggers[0]!.trigger('click')
      await flushPromises()
      expect(onOpenSpy).not.toHaveBeenCalled()
      expect(document.body.querySelectorAll('[data-testid="tile-context-menu"]')).toHaveLength(1)
      expect(document.body.querySelectorAll('[data-testid="tile-menu-backdrop"]')).toHaveLength(1)
      expect(triggers[0]!.attributes('aria-expanded')).toBe('true')
      expect(triggers[1]!.attributes('aria-expanded')).toBe('false')

      // Opening tile 2 replaces tile 1 menu (still max 1 menu in DOM)
      await triggers[1]!.trigger('click')
      await flushPromises()
      expect(document.body.querySelectorAll('[data-testid="tile-context-menu"]')).toHaveLength(1)
      expect(triggers[0]!.attributes('aria-expanded')).toBe('false')
      expect(triggers[1]!.attributes('aria-expanded')).toBe('true')

      // Clicking transparent backdrop swallows click & unmounts menu completely
      document.body.querySelector<HTMLElement>('[data-testid="tile-menu-backdrop"]')!.click()
      await flushPromises()
      expect(document.body.querySelector('[data-testid="tile-context-menu"]')).toBeNull()
      expect(document.body.querySelector('[data-testid="tile-menu-backdrop"]')).toBeNull()
    } finally {
      wrapper.unmount()
    }
  })

  it('executes Play Next (insertNext), Enqueue, Watch Later toggle, Author Space, and optional Remove action', async () => {
    const { wrapper, pinia, services, router, onRemoveSpy } = await mountHost({
      authenticated: true,
      removeLabel: '移出记录',
    })
    const watchLaterAddSpy = vi.spyOn(services.watchLater, 'add').mockResolvedValue({ added: true })
    const watchLaterRemoveSpy = vi.spyOn(services.watchLater, 'remove').mockResolvedValue({ removed: true })
    const queueStore = useQueueStore(pinia)
    const watchLaterStore = useWatchLaterStore(pinia)

    queueStore.setQueue(
      [
        { videoId: 'current-0', partId: 'p1', title: '正在播放', authorName: 'A', durationMs: 60_000 },
        { videoId: 'later-9', partId: 'p1', title: '队尾曲目', authorName: 'Z', durationMs: 60_000 },
      ],
      0,
    )

    try {
      // Retired #actions cover delete overlay renders 0 DOM across all grids (Sprint 10 UXO #1)
      expect(wrapper.find('.tile-actions').exists()).toBe(false)

      const triggers = wrapper.findAll('.tile-menu-btn')

      // 1. 下一个播放 -> calls queueStore.insertNext right after currentIndex (index 1)
      await triggers[0]!.trigger('click')
      await flushPromises()
      const playNextBtn = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'))
        .find((el) => el.textContent?.includes('下一个播放'))!
      playNextBtn.click()
      await flushPromises()
      expect(queueStore.items.map((i) => i.videoId)).toEqual(['current-0', 'video-1', 'later-9'])
      expect(document.body.querySelector('[data-testid="tile-menu-toast"]')?.textContent).toContain('已设为下一个播放')

      // 2. 加入播放队列 -> appends to tail
      await triggers[1]!.trigger('click')
      await flushPromises()
      const enqueueBtn = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'))
        .find((el) => el.textContent?.includes('加入播放队列'))!
      enqueueBtn.click()
      await flushPromises()
      expect(queueStore.items.map((i) => i.videoId)).toEqual(['current-0', 'video-1', 'later-9', 'video-2'])

      // 3. 加入稍后再看 -> calls watchLater.add & updates store; reopening shows 移出稍后再看
      await triggers[0]!.trigger('click')
      await flushPromises()
      const addWatchLaterBtn = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'))
        .find((el) => el.textContent?.includes('加入稍后再看'))!
      addWatchLaterBtn.click()
      await flushPromises()
      expect(watchLaterAddSpy).toHaveBeenCalledWith(expect.objectContaining({ videoId: 'video-1' }))
      expect(watchLaterStore.hasVideo('video-1')).toBe(true)

      await triggers[0]!.trigger('click')
      await flushPromises()
      const removeWatchLaterBtn = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'))
        .find((el) => el.textContent?.includes('移出稍后再看'))!
      removeWatchLaterBtn.click()
      await flushPromises()
      expect(watchLaterRemoveSpy).toHaveBeenCalledWith(expect.objectContaining({ videoId: 'video-1' }))
      expect(watchLaterStore.hasVideo('video-1')).toBe(false)

      // 4. Optional destructive row emits menuRemove cleanly
      await triggers[2]!.trigger('click')
      await flushPromises()
      const removeItemBtn = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'))
        .find((el) => el.textContent?.includes('移出记录'))!
      expect(removeItemBtn.classList.contains('is-danger')).toBe(true)
      removeItemBtn.click()
      await flushPromises()
      expect(onRemoveSpy).toHaveBeenCalledWith('video-3')

      // 5. 前往 UP 主空间 navigates cleanly
      await triggers[0]!.trigger('click')
      await flushPromises()
      const spaceBtn = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'))
        .find((el) => el.textContent?.includes('前往 UP 主空间'))!
      spaceBtn.click()
      await flushPromises()
      expect(router.currentRoute.value.path).toBe('/space/mid-1')
    } finally {
      wrapper.unmount()
    }
  })

  it('shows login toast for guest Watch Later tap and supports full keyboard nav + Escape focus restoration + micro-scroll guard', async () => {
    vi.useFakeTimers()
    const { wrapper, pinia, router } = await mountHost({ authenticated: false })
    const tileMenu = useTileMenuStore(pinia)
    try {
      const triggerEl = wrapper.findAll('.tile-menu-btn')[0]!.element as HTMLButtonElement
      // Open via keyboard (ArrowDown) -> auto-focuses first menuitem
      await wrapper.findAll('.tile-menu-btn')[0]!.trigger('keydown', { key: 'ArrowDown' })
      await flushPromises()

      const items = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'))
      expect(items.length).toBeGreaterThanOrEqual(4)
      expect(document.activeElement).toBe(items[0])

      // ArrowDown -> End -> Home -> ArrowUp wrap cycling
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }))
      expect(document.activeElement).toBe(items[1])
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'End', bubbles: true }))
      expect(document.activeElement).toBe(items[items.length - 1])
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Home', bubbles: true }))
      expect(document.activeElement).toBe(items[0])
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }))
      expect(document.activeElement).toBe(items[items.length - 1])

      // Touch micro-scroll guard: scroll within 80ms does NOT dismiss
      Object.defineProperty(window, 'scrollY', { value: 40, configurable: true })
      window.dispatchEvent(new Event('scroll'))
      await flushPromises()
      expect(tileMenu.active).not.toBeNull()

      // Escape closes menu and restores focus to originating anchor button
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
      await flushPromises()
      expect(tileMenu.active).toBeNull()
      expect(document.activeElement).toBe(triggerEl)

      // Reopen, advance > 80ms, micro-scroll < 8px stays open, >= 8px dismisses!
      Object.defineProperty(window, 'scrollY', { value: 0, configurable: true })
      await wrapper.findAll('.tile-menu-btn')[0]!.trigger('click')
      await flushPromises()
      vi.advanceTimersByTime(120)

      Object.defineProperty(window, 'scrollY', { value: 4, configurable: true })
      window.dispatchEvent(new Event('scroll'))
      await flushPromises()
      expect(tileMenu.active).not.toBeNull()

      Object.defineProperty(window, 'scrollY', { value: 24, configurable: true })
      window.dispatchEvent(new Event('scroll'))
      await flushPromises()
      expect(tileMenu.active).toBeNull()

      // Guest tapping 加入稍后再看 shows login toast with 去登录 CTA
      await wrapper.findAll('.tile-menu-btn')[0]!.trigger('click')
      await flushPromises()
      const watchLaterBtn = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'))
        .find((el) => el.textContent?.includes('加入稍后再看'))!
      watchLaterBtn.click()
      await flushPromises()
      expect(document.body.querySelector('[data-testid="tile-menu-toast"]')?.textContent).toContain('请先登录')
      document.body.querySelector<HTMLButtonElement>('.toast-login-btn')!.click()
      await flushPromises()
      expect(router.currentRoute.value.path).toBe('/login')
    } finally {
      wrapper.unmount()
    }
  })

  it('respects showMenu: false by omitting trigger button', async () => {
    const { wrapper } = await mountHost({ showMenu: false })
    try {
      expect(wrapper.findAll('.tile-menu-btn')).toHaveLength(0)
    } finally {
      wrapper.unmount()
    }
  })
  it('restores full WatchLaterItem and total count cleanly when services.watchLater.remove rejects', async () => {
    const { wrapper, pinia, services } = await mountHost({ authenticated: true })
    const watchLaterStore = useWatchLaterStore(pinia)
    const originalItem = {
      videoId: 'video-1',
      bvid: 'BV1tile0001',
      aid: 100_001,
      partId: 'video-1-part-1',
      title: '测试音乐现场 1（保留进度）',
      authorName: 'UP主1',
      authorId: 'mid-1',
      coverId: '/cover-1.jpg',
      durationMs: 255_000,
      plays: 120_000,
      tone: 'neutral',
      progressMs: 85_000,
      progressPercent: 33,
      watched: false,
      addAt: 1_710_000_000,
      invalid: false,
    }
    watchLaterStore.setItems([originalItem], 1)
    vi.spyOn(services.watchLater, 'remove').mockRejectedValueOnce(new Error('network timeout'))

    try {
      await wrapper.findAll('.tile-menu-btn')[0]!.trigger('click')
      await flushPromises()
      const removeBtn = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'))
        .find((el) => el.textContent?.includes('移出稍后再看'))!
      removeBtn.click()
      await flushPromises()

      expect(watchLaterStore.hasVideo('video-1')).toBe(true)
      expect(watchLaterStore.total).toBe(1)
      expect(watchLaterStore.items).toHaveLength(1)
      expect(watchLaterStore.items[0]).toEqual(originalItem)
      expect(document.body.querySelector('[data-testid="tile-menu-toast"]')?.textContent).toContain('稍后再看操作失败')
    } finally {
      wrapper.unmount()
    }
  })
  it('deduplicates Watch Later row when menuRemoveLabel is 移出稍后再看 (S4-UXO-1)', async () => {
    const { wrapper, pinia, onRemoveSpy } = await mountHost({
      authenticated: true,
      removeLabel: '移出稍后再看',
    })
    useWatchLaterStore(pinia).markAdded('video-1')
    try {
      await wrapper.findAll('.tile-menu-btn')[0]!.trigger('click')
      await flushPromises()
      const items = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'))
      const watchLaterRows = items.filter((el) => el.textContent?.includes('稍后再看'))
      expect(watchLaterRows).toHaveLength(1)
      expect(watchLaterRows[0]!.classList.contains('is-danger')).toBe(true)
      expect(watchLaterRows[0]!.textContent).toContain('移出稍后再看')

      watchLaterRows[0]!.click()
      await flushPromises()
      expect(onRemoveSpy).toHaveBeenCalledWith('video-1')
    } finally {
      wrapper.unmount()
    }
  })

  it('focuses first menuitem when pressing ArrowDown on trigger after mouse-clicking ··· open (S4-UXO-2)', async () => {
    const { wrapper } = await mountHost({ authenticated: false })
    try {
      const triggerWrapper = wrapper.findAll('.tile-menu-btn')[0]!
      const triggerEl = triggerWrapper.element as HTMLButtonElement
      triggerEl.focus()
      // Simulate pointer click (detail: 1 -> openedByKeyboard: false, focus stays on trigger)
      triggerEl.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1 }))
      await flushPromises()
      const items = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'))
      expect(items.length).toBeGreaterThanOrEqual(4)
      expect(document.activeElement).toBe(triggerEl)

      // Pressing ArrowDown on trigger bubbles to VideoTileContextMenu and focuses first menuitem
      triggerEl.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }))
      await flushPromises()
      expect(document.activeElement).toBe(items[0])
    } finally {
      wrapper.unmount()
    }
  })

  it('suppresses native browser contextmenu on open backdrop/menu and switches cleanly when right-clicking a second tile (R2-S2-05)', async () => {
    const { wrapper, pinia } = await mountHost({ authenticated: false })
    const tileMenu = useTileMenuStore(pinia)
    const originalElementFromPoint = document.elementFromPoint

    try {
      const cards = wrapper.findAll('[data-testid="video-card"]')
      expect(cards.length).toBeGreaterThanOrEqual(2)

      // Open context menu on tile 1 via right-click
      const firstCtx = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 120, clientY: 160 })
      cards[0]!.element.dispatchEvent(firstCtx)
      await flushPromises()
      expect(firstCtx.defaultPrevented).toBe(true)
      expect(tileMenu.active?.target.videoId).toBe('video-1')

      // Right-clicking on the open menu itself suppresses native menu without closing
      const menuEl = document.body.querySelector('[data-testid="tile-context-menu"]')!
      const menuCtx = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 140, clientY: 180 })
      menuEl.dispatchEvent(menuCtx)
      await flushPromises()
      expect(menuCtx.defaultPrevented).toBe(true)
      expect(tileMenu.active?.target.videoId).toBe('video-1')

      // Right-clicking backdrop over tile 2 suppresses native menu and opens tile 2 menu at pointer coords
      const backdropEl = document.body.querySelector('[data-testid="tile-menu-backdrop"]')!
      document.elementFromPoint = vi.fn(() => cards[1]!.element)
      const secondCtx = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 420, clientY: 260 })
      backdropEl.dispatchEvent(secondCtx)
      await flushPromises()
      expect(secondCtx.defaultPrevented).toBe(true)
      expect(tileMenu.active?.target.videoId).toBe('video-2')
      expect(tileMenu.active?.anchorRect.left).toBe(420)
      expect(tileMenu.active?.anchorRect.top).toBe(260)

      // Right-clicking backdrop over empty space suppresses native menu and closes cleanly
      document.elementFromPoint = vi.fn(() => document.body)
      const emptyCtx = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 20, clientY: 20 })
      document.body.querySelector('[data-testid="tile-menu-backdrop"]')!.dispatchEvent(emptyCtx)
      await flushPromises()
      expect(emptyCtx.defaultPrevented).toBe(true)
      expect(tileMenu.active).toBeNull()
    } finally {
      if (originalElementFromPoint) {
        document.elementFromPoint = originalElementFromPoint
      } else {
        delete (document as { elementFromPoint?: unknown }).elementFromPoint
      }
      wrapper.unmount()
    }
  })
})
