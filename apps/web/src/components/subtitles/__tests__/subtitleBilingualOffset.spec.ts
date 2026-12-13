import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import AudioFocusStage from '@/components/player/AudioFocusStage.vue'
import SubtitleOverlay from '@/components/player/SubtitleOverlay.vue'
import SubtitleLyricsPanel from '@/components/subtitles/SubtitleLyricsPanel.vue'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY } from '@/services/context'
import { useSettingsStore } from '@/stores/settings'
import {
  SUBTITLE_OFFSET_MAX_MS,
  SUBTITLE_OFFSET_MIN_MS,
  useSubtitlesStore,
} from '@/stores/subtitles'
import type { SubtitleCue, SubtitleTrack } from '@/types/subtitles'

const TRACKS: SubtitleTrack[] = [
  { id: 'tr-zh', lan: 'zh-CN', lanDoc: '中文', subtitleUrl: 'https://mock/zh.json', isAi: false },
  { id: 'tr-ja', lan: 'ja', lanDoc: '日本語', subtitleUrl: 'https://mock/ja.json', isAi: false },
]

function makeBilingualCues(count: number): { zh: SubtitleCue[]; ja: SubtitleCue[] } {
  const zh: SubtitleCue[] = []
  const ja: SubtitleCue[] = []
  for (let i = 0; i < count; i++) {
    const fromMs = (i + 1) * 4_000
    const toMs = fromMs + 3_000
    zh.push({ index: i, fromMs, toMs, text: `中文歌词第 ${i + 1} 句` })
    ja.push({
      index: i,
      fromMs,
      toMs,
      text: i === 2 ? '星降る夜に歌おう' : `日本語歌詞 ${i + 1}`,
    })
  }
  return { zh, ja }
}

describe('Sprint 8 Bilingual Dual-Line Subtitles & ±5.0s Offset', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  afterEach(() => {
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('enforces store offset clamping, unified sign convention, cache reuse, and auto-reset invariants', () => {
    const store = useSubtitlesStore()
    const { zh, ja } = makeBilingualCues(5)

    store.beginTracks('cid-1')
    store.setTracks('cid-1', TRACKS, false)
    store.setCues(TRACKS[0]!.subtitleUrl, zh)

    // Default: secondaryTrackId === null, offsetMs === 0
    expect(store.secondaryTrackId).toBeNull()
    expect(store.offsetMs).toBe(0)

    // Selecting primary as secondary is ignored
    expect(store.selectSecondaryTrack('tr-zh')).toBeNull()
    expect(store.secondaryTrackId).toBeNull()

    // Selecting uncached secondary returns track to load
    const toLoad = store.selectSecondaryTrack('tr-ja')
    expect(toLoad?.id).toBe('tr-ja')
    expect(store.secondaryCuesStatus).toBe('loading')
    store.completeSecondaryCues(TRACKS[1]!.subtitleUrl, ja)
    expect(store.secondaryCuesStatus).toBe('ready')
    expect(store.secondaryCues).toHaveLength(5)

    // Re-selecting cached secondary returns null (0 extra network load!)
    store.selectSecondaryTrack(null)
    expect(store.secondaryTrackId).toBeNull()
    expect(store.selectSecondaryTrack('tr-ja')).toBeNull()
    expect(store.secondaryTrackId).toBe('tr-ja')
    expect(store.secondaryCuesStatus).toBe('ready')

    // Unified sign convention: cue 0 is [4000, 7000). With offsetMs = +500, active at [4500, 7500)
    store.stepOffsetMs(500)
    expect(store.offsetMs).toBe(500)
    expect(store.activeCueAt(4_200)).toBeNull()
    expect(store.activeCueAt(4_600)?.index).toBe(0)
    expect(store.activeSecondaryCueAt(4_600)?.text).toBe('日本語歌詞 1')
    expect(store.activeCueAt(7_300)?.index).toBe(0)

    // Clamp to [-5000, 5000]
    store.setOffsetMs(9_999)
    expect(store.offsetMs).toBe(SUBTITLE_OFFSET_MAX_MS)
    store.setOffsetMs(-9_999)
    expect(store.offsetMs).toBe(SUBTITLE_OFFSET_MIN_MS)
    store.resetOffset()
    expect(store.offsetMs).toBe(0)

    // Switching primary to current secondary auto-clears secondaryTrackId
    store.selectTrack('tr-ja')
    expect(store.activeTrackId).toBe('tr-ja')
    expect(store.secondaryTrackId).toBeNull()

    // beginTracks (video/part switch) resets secondary + offsetMs
    store.selectSecondaryTrack('tr-zh')
    store.stepOffsetMs(1_000)
    store.beginTracks('cid-2')
    expect(store.secondaryTrackId).toBeNull()
    expect(store.secondaryCues).toEqual([])
    expect(store.offsetMs).toBe(0)
  })

  it('gates bilingual & offset controls under showSubtitles, loads secondary lazily, searches both languages, and shifts seek/loop by offset', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
    await useAppBootstrap(services).start()
    const { zh, ja } = makeBilingualCues(16)

    vi.spyOn(services.subtitles, 'list').mockResolvedValue({
      cid: 901,
      needLogin: false,
      tracks: TRACKS,
    })
    const loadSpy = vi.spyOn(services.subtitles, 'load').mockImplementation(async ({ url }) => ({
      url,
      cues: url.includes('ja') ? ja : zh,
    }))

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/video/:videoId', component: { template: '<div />' } }],
    })
    await router.push('/video/video-bilingual')
    await router.isReady()

    // Law 5: showSubtitles === false -> 0 tools-bar / search-bar DOM
    useSettingsStore(pinia).setSwitch('showSubtitles', false)
    useSubtitlesStore(pinia).setPreference(true, 'zh-CN')

    const wrapper = mount(SubtitleLyricsPanel, {
      props: {
        videoId: 'video-bilingual',
        partId: 'part-1',
        positionMs: 4_500,
        durationMs: 120_000,
      },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      attachTo: document.body,
    })
    await flushPromises()

    expect(wrapper.find('[data-testid="lyrics-tools-bar"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="subtitle-secondary-select"]').exists()).toBe(false)
    expect(loadSpy).toHaveBeenCalledTimes(1) // Primary only, 0 secondary loades

    // Enable showSubtitles -> tools bar & secondary select appear (still 0 secondary load until selected!)
    useSettingsStore(pinia).setSwitch('showSubtitles', true)
    await flushPromises()
    expect(wrapper.find('[data-testid="lyrics-tools-bar"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="subtitle-secondary-select"]').exists()).toBe(true)
    expect(loadSpy).toHaveBeenCalledTimes(1)

    // Pick secondary Japanese track -> lazy load #2, paired secondary text rendered
    const secSelect = wrapper.get('[data-testid="subtitle-secondary-select"]')
    ;(secSelect.element as HTMLElement & { value: string }).value = 'tr-ja'
    await secSelect.trigger('change')
    await flushPromises()

    expect(loadSpy).toHaveBeenCalledTimes(2)
    const secLines = wrapper.findAll('[data-testid="cue-secondary-text"]')
    expect(secLines).toHaveLength(16)
    expect(secLines[2]!.text()).toBe('星降る夜に歌おう')

    // Bilingual live search matches secondary Japanese text safely with .is-match
    await wrapper.get('[data-testid="lyrics-search-input"]').setValue('星降る')
    expect(wrapper.get('[data-testid="lyrics-match-count"]').text()).toBe('1/16')
    expect(wrapper.findAll('.lyric-row')).toHaveLength(1)
    expect(wrapper.findAll('.is-match')[0]!.text()).toBe('星降る')
    await wrapper.get('[data-testid="lyrics-search-clear"]').trigger('click')

    // Offset +0.5s shifts displayed cue timestamp, seek emit, and loopLine endpoints
    await wrapper.get('[data-testid="subtitle-offset-up"]').trigger('click')
    expect(wrapper.get('[data-testid="subtitle-offset-reset"]').text()).toBe('+0.5s')

    // Cue 0 has fromMs=4000, toMs=7000; with +500ms offset -> seek=4500, loop=[4300, 7700]
    await wrapper.findAll('.cue-seek-btn')[0]!.trigger('click')
    expect(wrapper.emitted('seek')?.[0]).toEqual([4_500])

    await wrapper.findAll('.cue-loop-btn')[0]!.trigger('click')
    expect(wrapper.emitted('loopLine')?.[0]).toEqual([{ startMs: 4_300, endMs: 7_700 }])

    // 1-tap reset snaps back to 0.0s
    await wrapper.get('[data-testid="subtitle-offset-reset"]').trigger('click')
    expect(wrapper.get('[data-testid="subtitle-offset-reset"]').text()).toBe('0.0s')
    expect((wrapper.get('[data-testid="subtitle-offset-reset"]').element as HTMLButtonElement).disabled).toBe(true)

    wrapper.unmount()
  })

  it('renders single-plate dual-line SubtitleOverlay and dual-line AudioFocusStage cleanly', async () => {
    const overlay = mount(SubtitleOverlay, {
      props: {
        text: '中文主字幕',
        secondaryText: 'English secondary line',
        visible: true,
        compact: false,
      },
    })
    expect(overlay.findAll('.subtitle-pill')).toHaveLength(1)
    expect(overlay.get('.subtitle-primary').text()).toBe('中文主字幕')
    expect(overlay.get('[data-testid="subtitle-secondary-line"]').text()).toBe('English secondary line')
    await overlay.setProps({ compact: true })
    expect(overlay.get('.subtitle-overlay').classes()).toContain('is-compact')
    overlay.unmount()

    const stage = mount(AudioFocusStage, {
      props: {
        active: true,
        playing: true,
        title: '夜曲',
        authorName: '音乐现场',
        activeCueText: '为你弹奏肖邦的夜曲',
        secondaryCueText: 'Playing Chopin Nocturne for you',
      },
    })
    expect(stage.get('.focus-lyric').text()).toBe('为你弹奏肖邦的夜曲')
    expect(stage.get('[data-testid="focus-lyric-secondary"]').text()).toBe('Playing Chopin Nocturne for you')
    stage.unmount()
  })
})
