import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { computed, defineComponent, ref } from 'vue'
import { createMemoryHistory, createRouter, RouterView, useRoute, useRouter } from 'vue-router'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import PageTransition from '@/components/app-shell/PageTransition.vue'
import MediaPlayer from '@/components/media/MediaPlayer.vue'
import MiniPlayerBar from '@/components/media/MiniPlayerBar.vue'
import VideoDetailPage from '@/pages/video-detail/index.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useMediaStore } from '@/stores/media'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'

if (typeof HTMLDialogElement !== 'undefined') {
  if (!HTMLDialogElement.prototype.showModal) {
    HTMLDialogElement.prototype.showModal = function showModal() {
      this.setAttribute('open', '')
    }
  }
  if (!HTMLDialogElement.prototype.close) {
    HTMLDialogElement.prototype.close = function close() {
      this.removeAttribute('open')
    }
  }
}

function makeSnapshot(overrides: Record<string, unknown> = {}) {
  return {
    epoch: 1,
    outputGeneration: 1,
    state: 'playing',
    desired: 'playing',
    positionMs: 12_000,
    durationMs: 180_000,
    volume: 1,
    rate: 1,
    bufferedMs: 30_000,
    readyRanges: [[0, 30_000_000], [0, 30_000_000]],
    videoWidth: 1280,
    videoHeight: 720,
    renderedFrames: 1,
    audioFramesSubmitted: 1,
    nodes: [],
    edges: null,
    graphRevision: 0,
    ...overrides,
  }
}

async function mountAppHost(
  initialUrl: string,
  options?: { beforeMount?: (pinia: ReturnType<typeof createPinia>, services: NativeServices) => void },
) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  const relatedSpy = vi.spyOn(services.catalog, 'related')
  const subtitlesSpy = vi.spyOn(services.subtitles, 'list')
  options?.beforeMount?.(pinia, services)

  let currentSnap = makeSnapshot()
  vi.spyOn(services.player, 'attachVideo').mockResolvedValue({ attached: true })
  vi.spyOn(services.player, 'detachVideo').mockResolvedValue({ attached: false })
  vi.spyOn(services.player, 'graph').mockResolvedValue({ nodes: [], edges: null, graphRevision: 0, source: null, resolvedGraph: null } as never)
  const openSpy = vi.spyOn(services.player, 'open').mockImplementation(async () => currentSnap as never)
  vi.spyOn(services.player, 'snapshot').mockImplementation(async () => currentSnap as never)
  vi.spyOn(services.player, 'play').mockImplementation(async () => {
    currentSnap = makeSnapshot({ ...currentSnap, state: 'playing', desired: 'playing' })
    return currentSnap as never
  })
  vi.spyOn(services.player, 'pause').mockImplementation(async () => {
    currentSnap = makeSnapshot({ ...currentSnap, state: 'paused', desired: 'paused' })
    return currentSnap as never
  })
  const stopSpy = vi.spyOn(services.player, 'stop').mockImplementation(async () => {
    currentSnap = makeSnapshot({ ...currentSnap, state: 'idle', desired: 'paused' })
    return currentSnap as never
  })
  const visibilitySpy = vi.spyOn(services.player, 'visibility').mockImplementation(async (visible: boolean) => ({ visible }))

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/home', component: { template: '<div data-page="home">Home</div>' } },
      { path: '/login', component: { template: '<div data-page="login">Login</div>' } },
      {
        path: '/video/:videoId',
        component: VideoDetailPage,
        props: true,
        meta: { mediaEntry: true },
        children: [{ path: 'plugins/:pluginId', component: { template: '<div />' } }],
      },
    ],
  })
  await router.push(initialUrl)
  await router.isReady()

  const Host = defineComponent({
    components: { RouterView, MediaPlayer, MiniPlayerBar },
    setup() {
      const player = usePlayerStore()
      const mediaStore = useMediaStore()
      const queueStore = useQueueStore()
      const settings = useSettingsStore()
      const route = useRoute()
      const r = useRouter()
      const mediaPlayerRef = ref<InstanceType<typeof MediaPlayer> | null>(null)
      const showMiniPlayer = computed(
        () =>
          settings.settings.enableMiniPlayer &&
          !!player.session &&
          !player.expanded &&
          route.path !== '/login' &&
          !(route.meta.mediaEntry === true && route.params.videoId === player.session.videoId),
      )
      const miniPosterUrl = computed(() => {
        const session = player.session
        if (!session) return ''
        if (player.videoContext?.videoId === session.videoId && player.videoContext.posterUrl) {
          return player.videoContext.posterUrl
        }
        return mediaStore.previews[session.videoId]?.coverUrl ?? ''
      })
      const miniParts = computed(() => {
        const session = player.session
        if (!session || player.videoContext?.videoId !== session.videoId) return []
        return player.videoContext.parts
      })
      function openMiniPlayerVideo() {
        if (!player.session) return
        void r.push(`/video/${encodeURIComponent(player.session.videoId)}`)
      }
      function closeMiniPlayer() {
        mediaPlayerRef.value?.selectSleepPreset?.(0)
        player.replace(null)
      }
      return {
        player,
        queueStore,
        settings,
        mediaPlayerRef,
        showMiniPlayer,
        miniPosterUrl,
        miniParts,
        openMiniPlayerVideo,
        closeMiniPlayer,
      }
    },
    template: `
      <div>
        <RouterView />
        <MiniPlayerBar
          v-if="showMiniPlayer && player.session"
          :session="player.session"
          :poster-url="miniPosterUrl"
          :buffering="player.buffering"
          :playback-error="player.playbackError"
          :loop-active="player.loopActive"
          :parts="miniParts"
          :queue-items="queueStore.items"
          :current-queue-index="queueStore.currentIndex"
          :play-mode="queueStore.playMode"
          :auto-next="queueStore.autoNext"
          :can-next="player.canNext"
          @open="openMiniPlayerVideo"
          @toggle="mediaPlayerRef?.togglePlayback()"
          @next="mediaPlayerRef?.playNext()"
          @close="closeMiniPlayer"
          @select-part="mediaPlayerRef?.selectPart($event)"
          @select-queue-item="mediaPlayerRef?.selectQueueItem($event)"
          @remove-queue-item="mediaPlayerRef?.removeQueueItem($event)"
          @cycle-play-mode="mediaPlayerRef?.cyclePlayMode()"
          @toggle-auto-next="mediaPlayerRef?.toggleAutoNext($event)"
          @clear-queue="mediaPlayerRef?.clearQueue()"
          @start-radio="mediaPlayerRef?.startSimilarRadio()"
          @stop-radio="mediaPlayerRef?.stopSimilarRadio()"
        />
        <div class="player-background-dock" inert>
          <MediaPlayer v-if="player.session" ref="mediaPlayerRef" />
        </div>
      </div>
    `,
  })

  const wrapper = mount(Host, {
    global: {
      plugins: [pinia, router],
      provide: { [SERVICES_KEY as symbol]: services },
      stubs: {
        WebVideoSurface: true,
        DanmakuOverlay: true,
        CommentSection: true,
        PlayerPluginList: true,
      },
    },
    attachTo: document.body,
  })

  return { wrapper, services, router, pinia, openSpy, stopSpy, visibilitySpy, relatedSpy, subtitlesSpy }
}

afterEach(() => {
  document.body.replaceChildren()
  vi.restoreAllMocks()
})

describe('VideoDetailPage <-> Persistent Global MediaPlayer integration', () => {
  it('docks MediaPlayer into .media-stage-host and switches parts once without extra getVideo calls', async () => {
    const { wrapper, services, pinia } = await mountAppHost('/video/video-1')
    try {
      const playerStore = usePlayerStore(pinia)
      await vi.waitFor(() => {
        expect(wrapper.findComponent(MediaPlayer).exists()).toBe(true)
        expect(playerStore.dockHost).not.toBeNull()
        expect(playerStore.videoContext?.parts.length).toBeGreaterThan(1)
      })
      const parts = playerStore.videoContext!.parts
      const secondPartId = parts[1]!.partId

      // Player stage must be teleported into .media-stage-host
      const stageHost = wrapper.get('.media-stage-host').element
      expect(stageHost.querySelector('.media-player-stage')).not.toBeNull()

      const createSpy = vi.spyOn(services.playback, 'create')
      const getVideoSpy = vi.spyOn(services.catalog, 'getVideo')

      // Open the serene ··· hub -> queue/parts sidebar and click P2
      await wrapper.get('[aria-label="播放器设置"]').trigger('click')
      await wrapper.get('[aria-label="播放队列"]').trigger('click')
      const partOptions = wrapper.findAll('[aria-label="分P列表"] [role="option"]')
      expect(partOptions).toHaveLength(parts.length)
      await partOptions[1]!.trigger('click')

      await vi.waitFor(() => {
        expect(playerStore.session?.partId).toBe(secondPartId)
      })
      expect(createSpy).toHaveBeenCalledTimes(1)
      expect(getVideoSpy).not.toHaveBeenCalled()
    } finally {
      wrapper.unmount()
    }
  })

  it('honors ?part= on initial load and on same-video query change', async () => {
    const { wrapper, router, pinia } = await mountAppHost('/video/video-1?part=video-1-part-2')
    try {
      await vi.waitFor(() => {
        expect(usePlayerStore(pinia).session?.partId).toBe('video-1-part-2')
      })

      await router.push({ path: '/video/video-1', query: { part: 'video-1-part-1' } })
      await vi.waitFor(() => {
        expect(usePlayerStore(pinia).session?.partId).toBe('video-1-part-1')
      })
    } finally {
      wrapper.unmount()
    }
  })

  it('honors ?fs=1 by expanding MediaPlayer cleanly and removing fs from the route query', async () => {
    const { wrapper, services, router, pinia } = await mountAppHost('/video/video-1?play=1&fs=1')
    const fullscreenSpy = vi.spyOn(services.player, 'fullscreen')
    try {
      await vi.waitFor(() => {
        expect(wrapper.findComponent(MediaPlayer).exists()).toBe(true)
        expect(usePlayerStore(pinia).expanded).toBe(true)
      })
      await vi.waitFor(() => {
        expect(router.currentRoute.value.query.fs).toBeUndefined()
      })
      expect(router.currentRoute.value.query.play).toBe('1')
      expect(fullscreenSpy).toHaveBeenCalledWith(true, false)
    } finally {
      wrapper.unmount()
    }
  })

  it('keeps audio playing via MiniPlayerBar across routes with visibility(false/true) and 0 extra open() on return', async () => {
    const { wrapper, router, pinia, openSpy, stopSpy, visibilitySpy } = await mountAppHost('/video/video-1')
    try {
      const playerStore = usePlayerStore(pinia)
      await vi.waitFor(() => {
        expect(playerStore.dockHost).not.toBeNull()
        expect(openSpy).toHaveBeenCalledTimes(1)
      })
      expect(visibilitySpy).toHaveBeenLastCalledWith(true)

      // Navigate away to /home -> MiniPlayerBar appears, audio keeps playing, video decoding pauses cleanly
      await router.push('/home')
      await vi.waitFor(() => {
        expect(wrapper.findComponent(MiniPlayerBar).exists()).toBe(true)
      })
      expect(stopSpy).not.toHaveBeenCalled()
      expect(visibilitySpy).toHaveBeenLastCalledWith(false)
      expect(playerStore.attached).toBe(true)

      // Pause from MiniPlayerBar
      await wrapper.get('.mini-player-bar [aria-label="暂停"]').trigger('click')
      await vi.waitFor(() => {
        expect(playerStore.playbackIntent).toBe(false)
      })

      // Click MiniPlayerBar main area to return to /video/video-1
      await wrapper.get('.mini-main').trigger('click')
      await vi.waitFor(() => {
        expect(router.currentRoute.value.path).toBe('/video/video-1')
        expect(wrapper.findComponent(MiniPlayerBar).exists()).toBe(false)
        expect(playerStore.dockHost).not.toBeNull()
      })
      expect(visibilitySpy).toHaveBeenLastCalledWith(true)
      // Zero extra open() calls and preserves paused playbackIntent!
      expect(openSpy).toHaveBeenCalledTimes(1)
      expect(playerStore.playbackIntent).toBe(false)
    } finally {
      wrapper.unmount()
    }
  })

  it('stops playback and clears session when closing MiniPlayerBar', async () => {
    const { wrapper, router, pinia, stopSpy } = await mountAppHost('/video/video-1')
    try {
      await vi.waitFor(() => {
        expect(usePlayerStore(pinia).session?.videoId).toBe('video-1')
      })
      await router.push('/home')
      await vi.waitFor(() => {
        expect(wrapper.findComponent(MiniPlayerBar).exists()).toBe(true)
      })

      await wrapper.get('[aria-label="关闭迷你播放器"]').trigger('click')
      await vi.waitFor(() => {
        expect(usePlayerStore(pinia).session).toBeNull()
        expect(wrapper.findComponent(MiniPlayerBar).exists()).toBe(false)
        expect(stopSpy).toHaveBeenCalled()
      })
    } finally {
      wrapper.unmount()
    }
  })

  it('switches to next queue track in background via MiniPlayerBar without hijacking current route', async () => {
    const { wrapper, router, pinia } = await mountAppHost('/video/video-1')
    try {
      const playerStore = usePlayerStore(pinia)
      const queueStore = useQueueStore(pinia)
      await vi.waitFor(() => {
        expect(playerStore.session?.videoId).toBe('video-1')
      })
      // Switch to last part of video-1 so Next advances to queue item video-2
      const parts = playerStore.videoContext!.parts
      const lastPart = parts[parts.length - 1]!
      playerStore.replace({ ...playerStore.session!, partId: lastPart.partId })
      queueStore.setQueue(
        [
          { videoId: 'video-1', partId: lastPart.partId, title: 'Video 1', authorName: 'A', durationMs: 60_000 },
          { videoId: 'video-2', partId: 'video-2-part-1', title: 'Video 2', authorName: 'B', durationMs: 60_000 },
        ],
        0,
      )

      await router.push('/home')
      await vi.waitFor(() => {
        expect(wrapper.findComponent(MiniPlayerBar).exists()).toBe(true)
      })

      await wrapper.get('.mini-player-bar [aria-label="下一个"]').trigger('click')
      await vi.waitFor(() => {
        expect(playerStore.session?.videoId).toBe('video-2')
      })
      // Route stays on /home (zero route hijacking!)
      expect(router.currentRoute.value.path).toBe('/home')
      expect(wrapper.findComponent(MiniPlayerBar).exists()).toBe(true)
    } finally {
      wrapper.unmount()
    }
  })

  it('opens unified FavoritePickerDialog on VideoDetailPage and saves local folder selection', async () => {
    const { wrapper, services } = await mountAppHost('/video/video-1')
    try {
      await vi.waitFor(() => {
        expect(wrapper.find('[aria-label="收藏"]').exists()).toBe(true)
      })
      const addVideoSpy = vi.spyOn(services.favorites, 'addVideo')

      await wrapper.get('[aria-label="收藏"]').trigger('click')
      await vi.waitFor(() => {
        expect(document.body.querySelector('dialog[open]')).not.toBeNull()
      })
      const dialog = document.body.querySelector('dialog[open]')!
      const checkbox = dialog.querySelector<HTMLInputElement>('input[type="checkbox"]')!
      checkbox.checked = true
      checkbox.dispatchEvent(new Event('change', { bubbles: true }))
      await wrapper.vm.$nextTick()

      const confirmBtn = Array.from(dialog.querySelectorAll('button')).find((b) => b.textContent?.includes('完成'))
      expect(confirmBtn).toBeDefined()
      confirmBtn!.click()

      await vi.waitFor(() => {
        expect(addVideoSpy).toHaveBeenCalledTimes(1)
      })
    } finally {
      wrapper.unmount()
    }
  })

  it('pauses video decoding via player.visibility(false) in Audio Focus Mode without stopping audio', async () => {
    const { wrapper, pinia, stopSpy, visibilitySpy } = await mountAppHost('/video/video-1')
    try {
      const playerStore = usePlayerStore(pinia)
      await vi.waitFor(() => {
        expect(playerStore.dockHost).not.toBeNull()
      })
      expect(visibilitySpy).toHaveBeenLastCalledWith(true)

      await wrapper.get('[aria-label="播放器设置"]').trigger('click')
      await wrapper.get('input[aria-label="纯听省电模式"]').setValue(true)
      await vi.waitFor(() => {
        expect(playerStore.audioFocusMode).toBe(true)
        expect(wrapper.find('.audio-focus-stage').exists()).toBe(true)
      })
      expect(visibilitySpy).toHaveBeenLastCalledWith(false)
      expect(stopSpy).not.toHaveBeenCalled()

      await wrapper.get('[aria-label="返回视频"]').trigger('click')
      await vi.waitFor(() => {
        expect(playerStore.audioFocusMode).toBe(false)
      })
      expect(visibilitySpy).toHaveBeenLastCalledWith(true)
    } finally {
      wrapper.unmount()
    }
  })

  it('stops playback immediately when leaving Watch Page with enableMiniPlayer disabled', async () => {
    const { wrapper, router, pinia, stopSpy } = await mountAppHost('/video/video-1', {
      beforeMount: (activePinia) => {
        useSettingsStore(activePinia).setSwitch('enableMiniPlayer', false)
      },
    })
    try {
      const playerStore = usePlayerStore(pinia)
      await vi.waitFor(() => {
        expect(playerStore.session?.videoId).toBe('video-1')
        expect(playerStore.dockHost).not.toBeNull()
      })

      await router.push('/home')
      await vi.waitFor(() => {
        expect(playerStore.session).toBeNull()
        expect(stopSpy).toHaveBeenCalled()
        expect(wrapper.findComponent(MiniPlayerBar).exists()).toBe(false)
      })
    } finally {
      wrapper.unmount()
    }
  })

  it('skips upstream related and subtitle network requests when showRelated and showSubtitles are disabled', async () => {
    const { wrapper, pinia, relatedSpy, subtitlesSpy } = await mountAppHost('/video/video-1', {
      beforeMount: (activePinia) => {
        const settingsStore = useSettingsStore(activePinia)
        settingsStore.setSwitch('showRelated', false)
        settingsStore.setSwitch('showSubtitles', false)
      },
    })
    try {
      await vi.waitFor(() => {
        expect(usePlayerStore(pinia).session?.videoId).toBe('video-1')
      })
      expect(relatedSpy).not.toHaveBeenCalled()
      expect(subtitlesSpy).not.toHaveBeenCalled()
      expect(wrapper.find('.related-list').exists()).toBe(false)
      expect(wrapper.find('.resume-banner').exists()).toBe(false)
    } finally {
      wrapper.unmount()
    }
  })
  it('renders ugc_season collection on VideoDetailPage and switches to another season episode cleanly', async () => {
    const { wrapper, router, pinia } = await mountAppHost('/video/video-1')
    try {
      await vi.waitFor(() => {
        expect(wrapper.findAll('.side-tab-bar button[role="tab"]').length).toBeGreaterThanOrEqual(2)
      })
      const browseTab = wrapper
        .findAll('.side-tab-bar button[role="tab"]')
        .find((btn) => btn.text().includes('相关'))
      if (browseTab) await browseTab.trigger('click')
      await vi.waitFor(() => {
        expect(wrapper.find('.season-title').exists()).toBe(true)
      })
      expect(wrapper.get('.season-title').text()).toContain('周杰伦经典现场精选合集')
      const rows = wrapper.findAll('.season-row')
      expect(rows.length).toBeGreaterThanOrEqual(2)
      expect(rows[0]!.attributes('aria-current')).toBe('true')

      await rows[1]!.trigger('click')
      await vi.waitFor(() => {
        expect(router.currentRoute.value.path).toBe('/video/video-2')
        expect(usePlayerStore(pinia).session?.videoId).toBe('video-2')
      })
    } finally {
      wrapper.unmount()
    }
  })
  it('resolves ?p=2&t=83 deep-link on VideoDetailPage, starts at P2 @ 83s, and strips p/t from URL (Sprint 6)', async () => {
    const { wrapper, router, pinia, openSpy } = await mountAppHost('/video/video-1?p=2&t=83')
    try {
      await vi.waitFor(() => {
        expect(usePlayerStore(pinia).session?.partId).toBe('video-1-part-2')
        expect(openSpy).toHaveBeenCalled()
      })
      const openCall = openSpy.mock.calls.at(-1)?.[0] as { positionMs?: number } | undefined
      expect(openCall?.positionMs).toBe(83_000)

      await vi.waitFor(() => {
        expect(router.currentRoute.value.query.p).toBeUndefined()
        expect(router.currentRoute.value.query.t).toBeUndefined()
      })
      expect(wrapper.find('.resume-banner').exists()).toBe(false)
    } finally {
      wrapper.unmount()
    }
  })
  it('omits Similar Radio entry in PlayerQueuePanel (CUT-12)', async () => {
    const { wrapper, pinia } = await mountAppHost('/video/video-1')
    try {
      const playerStore = usePlayerStore(pinia)
      await vi.waitFor(() => {
        expect(playerStore.dockHost).not.toBeNull()
        expect(playerStore.session?.videoId).toBe('video-1')
      })

      await wrapper.get('[aria-label="播放器设置"]').trigger('click')
      await wrapper.get('[aria-label="播放队列"]').trigger('click')
      expect(wrapper.find('.plugin-panel [aria-label="开启相似电台"]').exists()).toBe(false)
      expect(wrapper.find('[data-testid="player-radio-banner"]').exists()).toBe(false)
    } finally {
      wrapper.unmount()
    }
  })

  it('preserves data-media-live="true" and docked stage while PageTransition runs mediaTransition on Watch -> Home back-navigation (R2-S1-01)', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    await useAppBootstrap(services).start()

    let currentSnap = makeSnapshot({ state: 'playing', desired: 'playing' })
    vi.spyOn(services.player, 'attachVideo').mockResolvedValue({ attached: true })
    vi.spyOn(services.player, 'detachVideo').mockResolvedValue({ attached: false })
    vi.spyOn(services.player, 'graph').mockResolvedValue({ nodes: [], edges: null, graphRevision: 0, source: null, resolvedGraph: null } as never)
    vi.spyOn(services.player, 'open').mockImplementation(async () => currentSnap as never)
    vi.spyOn(services.player, 'snapshot').mockImplementation(async () => currentSnap as never)
    vi.spyOn(services.player, 'play').mockImplementation(async () => {
      currentSnap = makeSnapshot({ ...currentSnap, state: 'playing', desired: 'playing' })
      return currentSnap as never
    })
    vi.spyOn(services.player, 'pause').mockImplementation(async () => {
      currentSnap = makeSnapshot({ ...currentSnap, state: 'paused', desired: 'paused' })
      return currentSnap as never
    })
    const stopSpy = vi.spyOn(services.player, 'stop').mockImplementation(async () => {
      currentSnap = makeSnapshot({ ...currentSnap, state: 'idle', desired: 'paused' })
      return currentSnap as never
    })
    const visibilitySpy = vi.spyOn(services.player, 'visibility').mockImplementation(async (visible: boolean) => ({ visible }))

    const HomeTarget = defineComponent({
      components: { PageFrame },
      template: `
        <PageFrame>
          <div class="home-card-anchor" data-media-key="video-1" data-media-kind="preview">
            <img src="https://example.com/video-1.jpg" alt="video-1" />
          </div>
        </PageFrame>
      `,
    })

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/home', component: HomeTarget, meta: { motionOrder: 0 } },
        { path: '/video/:videoId', component: VideoDetailPage, props: true, meta: { motionDepth: 1, mediaEntry: true } },
      ],
    })
    await router.push('/video/video-1')
    await router.isReady()

    const Host = defineComponent({
      components: { RouterView, PageTransition, MediaPlayer, MiniPlayerBar },
      setup() {
        const player = usePlayerStore()
        const settings = useSettingsStore()
        const route = useRoute()
        const showMiniPlayer = computed(
          () =>
            settings.settings.enableMiniPlayer &&
            !!player.session &&
            !player.expanded &&
            !(route.meta.mediaEntry === true && route.params.videoId === player.session.videoId),
        )
        return { player, showMiniPlayer }
      },
      template: `
        <div>
          <RouterView v-slot="{ Component, route: pageRoute }">
            <PageTransition>
              <component :is="Component" :key="pageRoute.meta.mediaEntry ? '/video/' + pageRoute.params.videoId : pageRoute.path" />
            </PageTransition>
          </RouterView>
          <MiniPlayerBar
            v-if="showMiniPlayer && player.session"
            :session="player.session"
            poster-url=""
          />
          <div class="player-background-dock" inert>
            <MediaPlayer v-if="player.session" />
          </div>
        </div>
      `,
    })

    const origGetComputedStyle = window.getComputedStyle.bind(window)
    vi.spyOn(window, 'getComputedStyle').mockImplementation((el: Element, pseudo?: string | null) => {
      const style = origGetComputedStyle(el, pseudo)
      return new Proxy(style, {
        get(target, prop, receiver) {
          if (prop === 'getPropertyValue') {
            return (name: string) => {
              if (name === '--motion-duration') return '160ms'
              if (name === '--motion-easing') return 'ease'
              return target.getPropertyValue(name)
            }
          }
          const value = Reflect.get(target, prop, receiver)
          return typeof value === 'function' ? value.bind(target) : value
        },
      })
    })

    const capturedAnims: Array<{ element: Element; keyframes: Keyframe[]; anim: { onfinish: (() => void) | null; cancel: ReturnType<typeof vi.fn> } }> = []
    const origAnimate = Element.prototype.animate
    Object.defineProperty(Element.prototype, 'animate', {
      configurable: true,
      writable: true,
      value(this: Element, keyframes: Keyframe[] | PropertyIndexedKeyframes | null) {
        const anim = { onfinish: null as (() => void) | null, cancel: vi.fn() }
        capturedAnims.push({
          element: this,
          keyframes: Array.isArray(keyframes) ? keyframes : [],
          anim,
        })
        return anim
      },
    })

    const origRect = HTMLElement.prototype.getBoundingClientRect
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      if (this.classList.contains('page-frame')) {
        return { left: 0, top: 60, right: 1280, bottom: 800, width: 1280, height: 740, x: 0, y: 60, toJSON: () => ({}) } as DOMRect
      }
      if (this.classList.contains('media-entry')) {
        return { left: 64, top: 72, right: 864, bottom: 522, width: 800, height: 450, x: 64, y: 72, toJSON: () => ({}) } as DOMRect
      }
      if (this.classList.contains('home-card-anchor')) {
        return { left: 40, top: 200, right: 260, bottom: 324, width: 220, height: 124, x: 40, y: 200, toJSON: () => ({}) } as DOMRect
      }
      return origRect.call(this)
    })

    const origNaturalWidth = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'naturalWidth')
    const origNaturalHeight = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'naturalHeight')
    const origComplete = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'complete')
    Object.defineProperty(HTMLImageElement.prototype, 'naturalWidth', { configurable: true, get: () => 1600 })
    Object.defineProperty(HTMLImageElement.prototype, 'naturalHeight', { configurable: true, get: () => 900 })
    Object.defineProperty(HTMLImageElement.prototype, 'complete', { configurable: true, get: () => true })

    const wrapper = mount(Host, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
        stubs: {
          transition: false,
          WebVideoSurface: true,
          DanmakuOverlay: true,
          CommentSection: true,
          PlayerPluginList: true,
        },
      },
      attachTo: document.body,
    })

    try {
      const playerStore = usePlayerStore(pinia)
      await vi.waitFor(() => {
        expect(playerStore.dockHost).not.toBeNull()
        expect(playerStore.session?.videoId).toBe('video-1')
        expect(playerStore.session?.playing).toBe(true)
        expect(wrapper.get('.media-entry').attributes('data-media-live')).toBe('true')
      })

      capturedAnims.length = 0
      await router.push('/home')
      await wrapper.vm.$nextTick()

      // Mid-transition: mediaTransition MUST see data-media-live="true" AND docked live stage intact
      expect(document.body.querySelector('.media-transition')).not.toBeNull()
      const leavingEntry = wrapper.find('.media-entry')
      expect(leavingEntry.exists()).toBe(true)
      expect(leavingEntry.attributes('data-media-live')).toBe('true')
      expect((leavingEntry.element as HTMLElement).style.visibility).not.toBe('hidden')
      expect(playerStore.dockHost).not.toBeNull()
      expect(playerStore.dockHost?.querySelector('.media-player-stage')).not.toBeNull()

      const liveCrossFade = capturedAnims.find(
        (entry) =>
          (entry.element as HTMLElement).className === 'media-transition-card' &&
          entry.keyframes.some((frame) => 'opacity' in frame),
      )
      expect(liveCrossFade).toBeTruthy()
      expect(liveCrossFade!.keyframes).toEqual([
        { opacity: 0, offset: 0 },
        { opacity: 1, offset: 0.3 },
        { opacity: 1, offset: 1 },
      ])

      // MiniPlayerBar appears seamlessly and audio is NEVER stopped
      expect(wrapper.findComponent(MiniPlayerBar).exists()).toBe(true)
      expect(stopSpy).not.toHaveBeenCalled()

      // Complete PageTransition enter animation -> departing Watch page unmounts and clears dock cleanly
      const enterAnim = capturedAnims.find((entry) => entry.anim.onfinish !== null)
      expect(enterAnim).toBeTruthy()
      enterAnim!.anim.onfinish!()

      await vi.waitFor(() => {
        expect(playerStore.dockHost).toBeNull()
        expect(visibilitySpy).toHaveBeenLastCalledWith(false)
      })
      expect(wrapper.findComponent(MiniPlayerBar).exists()).toBe(true)
      expect(stopSpy).not.toHaveBeenCalled()
    } finally {
      wrapper.unmount()
      Object.defineProperty(Element.prototype, 'animate', {
        configurable: true,
        writable: true,
        value: origAnimate,
      })
      if (origNaturalWidth) Object.defineProperty(HTMLImageElement.prototype, 'naturalWidth', origNaturalWidth)
      if (origNaturalHeight) Object.defineProperty(HTMLImageElement.prototype, 'naturalHeight', origNaturalHeight)
      if (origComplete) Object.defineProperty(HTMLImageElement.prototype, 'complete', origComplete)
    }
  })
})
