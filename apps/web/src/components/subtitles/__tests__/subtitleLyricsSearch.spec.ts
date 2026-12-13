import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createMemoryHistory, createRouter } from 'vue-router'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import SubtitleLyricsPanel from '@/components/subtitles/SubtitleLyricsPanel.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useSettingsStore } from '@/stores/settings'
import { useSubtitlesStore } from '@/stores/subtitles'
import type { SubtitleCue } from '@/types/subtitles'

function makeCues(count: number): SubtitleCue[] {
  return Array.from({ length: count }, (_, i) => ({
    index: i,
    fromMs: (i + 1) * 3_000,
    toMs: (i + 1) * 3_000 + 2_500,
    text: i % 5 === 0 ? `第 ${i + 1} 句 晴天 副歌练习` : `第 ${i + 1} 句 间奏木吉他伴奏`,
  }))
}

async function setupLyricsTest(cues: SubtitleCue[], showSubtitles = true) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  await useAppBootstrap(services).start()
  useSettingsStore(pinia).setSwitch('showSubtitles', showSubtitles)
  useSubtitlesStore(pinia).setPreference(true, 'zh-CN')

  vi.spyOn(services.subtitles, 'list').mockResolvedValue({
    cid: 777_001,
    needLogin: false,
    tracks: [{ id: 'tr-zh', lan: 'zh-CN', lanDoc: '中文', subtitleUrl: 'https://mock/zh.json', isAi: false }],
  })
  vi.spyOn(services.subtitles, 'load').mockResolvedValue({ url: 'https://mock/zh.json', cues })

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/video/:videoId', component: { template: '<div />' } }],
  })
  await router.push('/video/video-lyrics')
  await router.isReady()

  const wrapper = mount(SubtitleLyricsPanel, {
    props: {
      videoId: 'video-lyrics',
      partId: 'part-lyrics',
      positionMs: 4_000,
      durationMs: 240_000,
    },
    global: {
      plugins: [pinia, router],
      provide: { [SERVICES_KEY as symbol]: services },
    },
    attachTo: document.body,
  })
  await flushPromises()
  return { wrapper, pinia, services }
}

describe('SubtitleLyricsPanel live-filtering quick-search (UXO #4)', () => {
  beforeEach(() => {
    vi.restoreAllMocks()
  })

  afterEach(() => {
    document.body.innerHTML = ''
  })

  it('renders 0 search DOM nodes when showSubtitles is false or cues.length < 15', async () => {
    const shortRes = await setupLyricsTest(makeCues(14), true)
    expect(shortRes.wrapper.find('[data-testid="lyrics-search-row"]').exists()).toBe(false)
    shortRes.wrapper.unmount()

    const offRes = await setupLyricsTest(makeCues(25), false)
    expect(offRes.wrapper.find('[data-testid="lyrics-search-row"]').exists()).toBe(false)
    offRes.wrapper.unmount()
  })

  it('filters live when showSubtitles is true and cues >= 15, highlights safely without v-html, seeks on Enter, and traps Escape to clear query', async () => {
    const { wrapper } = await setupLyricsTest(makeCues(20), true)
    try {
      expect(wrapper.find('[data-testid="lyrics-search-row"]').exists()).toBe(true)
      const input = wrapper.get('[data-testid="lyrics-search-input"]')

      // XSS-like input renders as safe plain text with zero injected HTML elements
      await input.setValue('<img src=x>')
      expect(wrapper.find('[data-testid="lyrics-no-match"]').exists()).toBe(true)
      expect(wrapper.find('img').exists()).toBe(false)

      // Live filter matching 4 of 20 cues (indices 0, 5, 10, 15)
      await input.setValue('晴天')
      expect(wrapper.get('[data-testid="lyrics-match-count"]').text()).toBe('4/20')
      expect(wrapper.findAll('.lyric-row')).toHaveLength(4)
      expect(wrapper.findAll('.is-match')).toHaveLength(4)
      expect(wrapper.findAll('.is-match')[0]!.text()).toBe('晴天')

      // Enter seeks to first matching cue (index 0 -> fromMs = 3_000)
      await input.trigger('keydown', { key: 'Enter' })
      expect(wrapper.emitted('seek')?.[0]).toEqual([3_000])

      // Escape trap guard (Architect Blocker #1):
      // 1) When searchQuery is non-empty, Escape clears query and does NOT bubble
      const parentKeydownSpy = vi.fn()
      document.body.addEventListener('keydown', parentKeydownSpy)
      try {
        const escNonEmpty = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
        input.element.dispatchEvent(escNonEmpty)
        await flushPromises()

        expect(escNonEmpty.defaultPrevented).toBe(true)
        expect(parentKeydownSpy).not.toHaveBeenCalled()
        expect((input.element as HTMLInputElement).value).toBe('')
        expect(wrapper.findAll('.lyric-row')).toHaveLength(20)

        // 2) When searchQuery is empty, Escape bubbles cleanly to close drawer
        const escEmpty = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
        input.element.dispatchEvent(escEmpty)
        await flushPromises()
        expect(parentKeydownSpy).toHaveBeenCalledTimes(1)
      } finally {
        document.body.removeEventListener('keydown', parentKeydownSpy)
      }

      // Clear button also clears cleanly
      await input.setValue('副歌')
      await wrapper.get('[data-testid="lyrics-search-clear"]').trigger('click')
      expect((input.element as HTMLInputElement).value).toBe('')
    } finally {
      wrapper.unmount()
    }
  })
})
