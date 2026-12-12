import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { createMemoryHistory, createRouter, RouterView } from 'vue-router'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import MediaPlayer from '@/components/media/MediaPlayer.vue'
import VideoDetailPage from '@/pages/video-detail/index.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { usePlayerStore } from '@/stores/player'

function makeSnapshot(overrides: Record<string, unknown> = {}) {
  return {
    epoch: 1,
    outputGeneration: 1,
    state: 'playing',
    desired: 'playing',
    positionMs: 0,
    durationMs: 180_000,
    volume: 1,
    rate: 1,
    bufferedMs: 15_000,
    readyRanges: [[0, 15_000_000], [0, 15_000_000]],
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

async function mountVideoDetail(initialUrl: string) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()

  const snap = makeSnapshot()
  vi.spyOn(services.player, 'attachVideo').mockResolvedValue({ attached: true })
  vi.spyOn(services.player, 'detachVideo').mockResolvedValue({ attached: false })
  vi.spyOn(services.player, 'graph').mockResolvedValue({ nodes: [], edges: null, graphRevision: 0, source: null, resolvedGraph: null } as never)
  vi.spyOn(services.player, 'open').mockResolvedValue(snap as never)
  vi.spyOn(services.player, 'snapshot').mockResolvedValue(snap as never)
  vi.spyOn(services.player, 'play').mockResolvedValue(snap as never)
  vi.spyOn(services.player, 'pause').mockResolvedValue({ ...snap, state: 'paused', desired: 'paused' } as never)
  vi.spyOn(services.player, 'stop').mockResolvedValue({ ...snap, state: 'idle', desired: 'paused' } as never)

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/home', component: { template: '<div />' } },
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
    components: { RouterView },
    template: '<RouterView />',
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

  return { wrapper, services, router, pinia }
}

afterEach(() => {
  document.body.replaceChildren()
  vi.restoreAllMocks()
})

describe('VideoDetailPage <-> MediaPlayer integration', () => {
  it('passes parts to MediaPlayer and switches parts once via actions.play without extra getVideo fetches', async () => {
    const { wrapper, services, pinia } = await mountVideoDetail('/video/video-1')
    try {
      await vi.waitFor(() => {
        expect(wrapper.findComponent(MediaPlayer).exists()).toBe(true)
      })
      const mediaPlayer = wrapper.findComponent(MediaPlayer)
      const parts = mediaPlayer.props('parts')
      expect(parts?.length).toBeGreaterThan(1)
      const secondPartId = parts![1]!.partId

      const createSpy = vi.spyOn(services.playback, 'create')
      const getVideoSpy = vi.spyOn(services.catalog, 'getVideo')

      // Open the player's queue/parts sidebar and click P2
      await wrapper.get('[aria-label="播放队列"]').trigger('click')
      const partOptions = wrapper.findAll('[aria-label="分P列表"] [role="option"]')
      expect(partOptions).toHaveLength(parts!.length)
      await partOptions[1]!.trigger('click')

      await vi.waitFor(() => {
        expect(usePlayerStore(pinia).session?.partId).toBe(secondPartId)
      })
      expect(createSpy).toHaveBeenCalledTimes(1)
      expect(getVideoSpy).not.toHaveBeenCalled()
    } finally {
      wrapper.unmount()
    }
  })

  it('honors ?part= on initial load and on same-video query change', async () => {
    const { wrapper, router, pinia } = await mountVideoDetail('/video/video-1?part=video-1-part-2')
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
    const { wrapper, services, router, pinia } = await mountVideoDetail('/video/video-1?play=1&fs=1')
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
})
