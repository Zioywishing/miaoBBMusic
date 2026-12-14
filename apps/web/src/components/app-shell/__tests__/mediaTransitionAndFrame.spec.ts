import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h, KeepAlive, nextTick } from 'vue'
import { createMemoryHistory, createRouter, RouterView } from 'vue-router'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'
import AppShell from '@/components/app-shell/AppShell.vue'
import { createMediaTransition } from '@/components/app-shell/mediaTransition'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import VideoTile, { type VideoTileItem } from '@/components/media/VideoTile.vue'
import VideoTileContextMenu from '@/components/media/VideoTileContextMenu.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useSettingsStore } from '@/stores/settings'
import { useTileMenuStore } from '@/stores/tileMenu'

interface CapturedAnimation {
  element: Element
  keyframes: Keyframe[]
  options: KeyframeAnimationOptions | number | undefined
  cancel: ReturnType<typeof vi.fn>
}

function mockRect(el: Element, rect: { left: number; top: number; width: number; height: number }) {
  const domRect = {
    x: rect.left,
    y: rect.top,
    left: rect.left,
    top: rect.top,
    width: rect.width,
    height: rect.height,
    right: rect.left + rect.width,
    bottom: rect.top + rect.height,
    toJSON: () => ({}),
  } as DOMRect
  vi.spyOn(el, 'getBoundingClientRect').mockReturnValue(domRect)
}

function parseTransform(transform: string): { tx: number; ty: number; sx: number; sy: number } {
  const match = /translate3d\(([\d.eE+-]+)px,\s*([\d.eE+-]+)px,\s*0(?:px)?\)\s*scale\(([\d.eE+-]+),\s*([\d.eE+-]+)\)/.exec(transform)
  if (!match) {
    throw new Error(`Unexpected transform format: ${transform}`)
  }
  return {
    tx: Number(match[1]),
    ty: Number(match[2]),
    sx: Number(match[3]),
    sy: Number(match[4]),
  }
}

afterEach(() => {
  document.body.replaceChildren()
  vi.restoreAllMocks()
})

describe('PageFrame scroll preservation (UXA-04)', () => {
  it('freezes savedScrollTop when leaving /home even if browser clamps scrollTop while exiting', async () => {
    const HomeStub = defineComponent({
      name: 'HomeStub',
      components: { PageFrame },
      template: '<PageFrame><div style="height: 2400px">Home</div></PageFrame>',
    })
    const DetailStub = defineComponent({
      name: 'DetailStub',
      components: { PageFrame },
      template: '<PageFrame watch-page><div>Detail</div></PageFrame>',
    })

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/home', component: HomeStub },
        { path: '/video/:videoId', component: DetailStub },
      ],
    })
    await router.push('/home')
    await router.isReady()

    const Host = defineComponent({
      render() {
        return h(RouterView, null, {
          default: ({ Component }: { Component: ReturnType<typeof defineComponent> }) =>
            h(KeepAlive, null, [Component ? h(Component) : null]),
        })
      },
    })

    const wrapper = mount(Host, {
      global: { plugins: [router] },
      attachTo: document.body,
    })

    const homeFrame = wrapper.get('[data-page-path="/home"]').element as HTMLElement
    homeFrame.scrollTop = 920
    homeFrame.dispatchEvent(new Event('scroll'))
    expect(homeFrame.dataset.savedScrollTop).toBe('920')

    // Leave /home -> /video/BV1: simulate PageTransition setting inert and browser clamping scrollTop
    await router.push('/video/BV1')
    await nextTick()

    homeFrame.inert = true
    homeFrame.scrollTop = 808
    homeFrame.dispatchEvent(new Event('scroll'))
    expect(homeFrame.dataset.savedScrollTop).toBe('920')

    // Even if inert is cleared before route returns, route.path !== path still guards savedScrollTop
    homeFrame.inert = false
    homeFrame.scrollTop = 760
    homeFrame.dispatchEvent(new Event('scroll'))
    expect(homeFrame.dataset.savedScrollTop).toBe('920')

    // Return to /home -> onActivated restores exact 920px scrollTop
    await router.push('/home')
    await nextTick()
    const restoredFrame = wrapper.get('[data-page-path="/home"]').element as HTMLElement
    expect(restoredFrame.scrollTop).toBe(920)
    expect(restoredFrame.dataset.savedScrollTop).toBe('920')

    wrapper.unmount()
  })
})

describe('GPU-composited mediaTransition (UXA-03 & UXA-14)', () => {
  function setupAnimateSpy(): CapturedAnimation[] {
    const captured: CapturedAnimation[] = []
    Element.prototype.animate = vi.fn(function (
      this: Element,
      keyframes: Keyframe[] | PropertyIndexedKeyframes | null,
      options?: number | KeyframeAnimationOptions,
    ) {
      const cancel = vi.fn()
      captured.push({
        element: this,
        keyframes: Array.isArray(keyframes) ? keyframes : [],
        options,
        cancel,
      })
      return { cancel } as unknown as Animation
    })
    return captured
  }

  function makePageWithAnchor(options: {
    pageRect: { left: number; top: number; width: number; height: number }
    anchorRect: { left: number; top: number; width: number; height: number }
    key: string
    kind: string
    live?: boolean
    radius?: string
    withImage?: boolean
    imgNaturalWidth?: number
    imgNaturalHeight?: number
  }) {
    const page = document.createElement('div')
    const anchor = document.createElement('div')
    anchor.dataset.mediaKey = options.key
    anchor.dataset.mediaKind = options.kind
    if (options.live) anchor.dataset.mediaLive = 'true'
    if (options.radius) anchor.style.borderTopLeftRadius = options.radius
    if (options.withImage !== false) {
      const img = document.createElement('img')
      img.src = 'https://example.com/poster.jpg'
      Object.defineProperty(img, 'complete', { value: true })
      Object.defineProperty(img, 'naturalWidth', { value: options.imgNaturalWidth ?? 1600 })
      Object.defineProperty(img, 'naturalHeight', { value: options.imgNaturalHeight ?? 900 })
      anchor.append(img)
    }
    page.append(anchor)
    document.body.append(page)
    mockRect(page, options.pageRect)
    mockRect(anchor, options.anchorRect)
    return { page, anchor }
  }

  it('animates card and image strictly via lockstep GPU transforms with zero clipPath animation and 0px detachment across aspect shifts', () => {
    const captured = setupAnimateSpy()
    Object.defineProperty(window, 'innerWidth', { configurable: true, value: 1280 })
    Object.defineProperty(window, 'innerHeight', { configurable: true, value: 800 })

    // Partially scrolled 16:9 card flying into a 4:3 target box (tests both viewport clip & counter-scale math!)
    const src = makePageWithAnchor({
      pageRect: { left: 0, top: 60, width: 1280, height: 740 },
      anchorRect: { left: 40, top: 20, width: 180, height: 101.25 },
      key: 'BV1lockstep',
      kind: 'preview',
      radius: '12px',
    })
    const dst = makePageWithAnchor({
      pageRect: { left: 0, top: 60, width: 1280, height: 740 },
      anchorRect: { left: 200, top: 80, width: 640, height: 480 },
      key: 'BV1lockstep',
      kind: 'detail',
      radius: '12px',
    })

    const run = createMediaTransition()
    const handle = run(src.page, dst.page, { duration: 320, fill: 'both' })
    expect(handle).toBeDefined()

    // Verify ZERO clipPath keyframes anywhere
    for (const anim of captured) {
      for (const frame of anim.keyframes) {
        expect(frame).not.toHaveProperty('clipPath')
      }
    }

    const overlay = document.body.querySelector<HTMLElement>('.media-transition')!
    expect(overlay).toBeTruthy()
    // Outer static viewport clip wrapper bounds match scrollport (top = 60, height = 740)
    expect(overlay.style.top).toBe('60px')
    expect(overlay.style.height).toBe('740px')
    expect(overlay.style.overflow).toBe('hidden')
    // Overlay itself is NEVER animated
    expect(captured.some((c) => c.element === overlay)).toBe(false)

    const cardAnim = captured.find((c) => (c.element as HTMLElement).className === 'media-transition-card')!
    const imgAnim = captured.find((c) => c.element.tagName === 'IMG')!
    expect(cardAnim).toBeTruthy()
    expect(imgAnim).toBeTruthy()
    expect(cardAnim.keyframes.length).toBeGreaterThanOrEqual(24)
    expect(imgAnim.keyframes.length).toBe(cardAnim.keyframes.length)
    expect((cardAnim.options as KeyframeAnimationOptions).easing).toBe('linear')
    expect((imgAnim.options as KeyframeAnimationOptions).easing).toBe('linear')

    const baseW = 640
    const baseH = 480
    const vpTop = 60
    const vpLeft = 0
    const aw = 1600
    const ah = 900

    for (let i = 0; i < cardAnim.keyframes.length; i++) {
      const cf = cardAnim.keyframes[i]!
      const imf = imgAnim.keyframes[i]!
      expect(imf.offset).toBe(cf.offset)

      const c = parseTransform(String(cf.transform))
      const im = parseTransform(String(imf.transform))

      const cardLeft = vpLeft + c.tx
      const cardTop = vpTop + c.ty
      const cardW = baseW * c.sx
      const cardH = baseH * c.sy

      const imgScreenLeft = cardLeft + c.sx * im.tx
      const imgScreenTop = cardTop + c.sy * im.ty
      const imgScreenW = aw * (c.sx * im.sx)
      const imgScreenH = ah * (c.sy * im.sy)

      // Exact undistorted 16:9 aspect ratio at every single frame
      expect(imgScreenW / imgScreenH).toBeCloseTo(aw / ah, 4)
      // Exact centering inside the clipped card frame
      expect(imgScreenLeft + imgScreenW / 2).toBeCloseTo(cardLeft + cardW / 2, 4)
      expect(imgScreenTop + imgScreenH / 2).toBeCloseTo(cardTop + cardH / 2, 4)
      // Complete coverage of the card frame (0.0px L-shaped void!)
      expect(imgScreenLeft).toBeLessThanOrEqual(cardLeft + 1e-4)
      expect(imgScreenTop).toBeLessThanOrEqual(cardTop + 1e-4)
      expect(imgScreenLeft + imgScreenW).toBeGreaterThanOrEqual(cardLeft + cardW - 1e-4)
      expect(imgScreenTop + imgScreenH).toBeGreaterThanOrEqual(cardTop + cardH - 1e-4)
    }

    handle!.cancel()
    expect(document.body.querySelector('.media-transition')).toBeNull()
  })

  it('keeps live docked video visible on frame 0 and cross-fades poster opacity 0 -> 1 over first 30% (UXA-14)', () => {
    const captured = setupAnimateSpy()
    Object.defineProperty(window, 'innerWidth', { configurable: true, value: 1280 })
    Object.defineProperty(window, 'innerHeight', { configurable: true, value: 800 })

    // Live playing docked detail surface (no poster img child; uses target artwork)
    const src = makePageWithAnchor({
      pageRect: { left: 0, top: 60, width: 1280, height: 740 },
      anchorRect: { left: 64, top: 72, width: 800, height: 450 },
      key: 'BV1livefly',
      kind: 'detail',
      live: true,
      withImage: false,
      radius: '12px',
    })
    const dst = makePageWithAnchor({
      pageRect: { left: 0, top: 60, width: 1280, height: 740 },
      anchorRect: { left: 40, top: 200, width: 220, height: 123.75 },
      key: 'BV1livefly',
      kind: 'preview',
      radius: '12px',
    })

    const run = createMediaTransition()
    const handle = run(src.page, dst.page, { duration: 320, fill: 'both' })
    expect(handle).toBeDefined()

    // Live source element MUST remain visible under the cross-fading poster
    expect(src.anchor.style.visibility).not.toBe('hidden')
    // Target preview card IS hidden until arrival
    expect(dst.anchor.style.visibility).toBe('hidden')

    const opacityAnim = captured.find(
      (c) => (c.element as HTMLElement).className === 'media-transition-card' && c.keyframes.some((k) => 'opacity' in k),
    )
    expect(opacityAnim).toBeTruthy()
    expect(opacityAnim!.keyframes).toEqual([
      { opacity: 0, offset: 0 },
      { opacity: 1, offset: 0.3 },
      { opacity: 1, offset: 1 },
    ])

    handle!.cancel()
    expect(dst.anchor.style.visibility).toBe('')
  })
})

describe('AppShell mobile title & nav-mode-top folding (UXD-06 & UXD-08)', () => {
  it('shows 扩展插件 title on /plugins/:pluginId and marks optional top-nav entries folded when collapseMobileOptins is active', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const settingsStore = useSettingsStore(pinia)
    settingsStore.setSwitch('showRankingNav', true)
    settingsStore.setSwitch('showLiveNav', true)
    settingsStore.setSwitch('showDownloadsNav', true)
    settingsStore.setSwitch('showMessagesNav', true)

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/home', component: { template: '<div />' } },
        { path: '/following', component: { template: '<div />' } },
        { path: '/search', component: { template: '<div />' } },
        { path: '/history', component: { template: '<div />' } },
        { path: '/favorites', component: { template: '<div />' } },
        { path: '/ranking', component: { template: '<div />' } },
        { path: '/live', component: { template: '<div />' } },
        { path: '/downloads', component: { template: '<div />' } },
        { path: '/messages', component: { template: '<div />' } },
        { path: '/player', component: { template: '<div />' } },
        { path: '/login', component: { template: '<div />' } },
        { path: '/settings', component: { template: '<div />' } },
        { path: '/plugins', component: { template: '<div />' } },
        { path: '/plugins/:pluginId', component: { template: '<div />' } },
      ],
    })
    await router.push('/plugins/org.example.eq')
    await router.isReady()

    const wrapper = mount(AppShell, {
      global: { plugins: [pinia, router] },
      props: { mobileNavPosition: 'top' },
    })

    // UXD-08: /plugins/:pluginId shows 扩展插件 instead of Miao
    expect(wrapper.get('.mobile-title').text()).toBe('扩展插件')

    // UXD-06: nav-mode-top folds optional entries cleanly into topbar-more-optins
    expect(wrapper.find('[data-testid="topbar-more-optins"]').exists()).toBe(true)
    expect(wrapper.get('[data-testid="topnav-ranking-link"]').classes()).toContain('is-folded-mobile')
    expect(wrapper.get('[data-testid="topnav-live-link"]').classes()).toContain('is-folded-mobile')
    expect(wrapper.get('[data-testid="topnav-downloads-link"]').classes()).toContain('is-folded-mobile')
    expect(wrapper.get('[data-testid="topbar-messages-link"]').classes()).toContain('is-folded-mobile')

    wrapper.unmount()
  })
})

describe('VideoTile right-click context menu (UXB-08)', () => {
  it('opens tileMenu anchored at pointer coordinates on right-click and repositions on repeated right-click', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: { template: '<div />' } },
        { path: '/space/:mid', component: { template: '<div />' } },
      ],
    })
    await router.push('/')
    await router.isReady()

    const tile: VideoTileItem = {
      videoId: 'video-ctx-1',
      bvid: 'BV1ctx0001',
      title: '右键菜单测试视频',
      authorName: '测试UP',
      authorId: '1001',
      coverUrl: '/cover.jpg',
      durationLabel: '03:45',
    }

    const Host = defineComponent({
      components: { VideoTile, VideoTileContextMenu },
      props: { showMenu: { type: Boolean, default: true } },
      setup() {
        return { tile }
      },
      template: '<div><VideoTile :video="tile" :show-menu="showMenu" /><VideoTileContextMenu /></div>',
    })

    const wrapper = mount(Host, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    const tileMenu = useTileMenuStore(pinia)
    const card = wrapper.get('[data-testid="video-card"]').element

    const ctx1 = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 320, clientY: 260 })
    card.dispatchEvent(ctx1)
    await flushPromises()
    expect(ctx1.defaultPrevented).toBe(true)
    expect(tileMenu.active?.target.videoId).toBe('video-ctx-1')
    expect(tileMenu.active?.anchorRect.left).toBe(320)
    expect(tileMenu.active?.anchorRect.top).toBe(260)
    expect(document.body.querySelector('[data-testid="tile-context-menu"]')).not.toBeNull()

    // Second right-click at a new position keeps menu open and moves anchor to new cursor position
    const ctx2 = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 510, clientY: 390 })
    card.dispatchEvent(ctx2)
    await flushPromises()
    expect(tileMenu.active?.anchorRect.left).toBe(510)
    expect(tileMenu.active?.anchorRect.top).toBe(390)

    // When showMenu is false, contextmenu is not intercepted
    tileMenu.close()
    await wrapper.setProps({ showMenu: false })
    const ctx3 = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 200, clientY: 200 })
    card.dispatchEvent(ctx3)
    expect(ctx3.defaultPrevented).toBe(false)
    expect(tileMenu.active).toBeNull()

    wrapper.unmount()
  })
})
