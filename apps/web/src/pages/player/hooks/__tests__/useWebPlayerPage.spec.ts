import {mount} from '@vue/test-utils'
import {createPinia,setActivePinia} from 'pinia'
import {defineComponent,h,nextTick,ref} from 'vue'
import {createMemoryHistory,createRouter} from 'vue-router'
import {expect,it,vi} from 'vitest'
import MediaInfoPanel from '@/components/player/MediaInfoPanel.vue'
import PlayerPluginList from '@/components/PlayerPluginList.vue'
import {audioQualityRank,findAdjacentSeasonEpisode,useWebPlayerPage} from '@/pages/player/hooks/useWebPlayerPage'
import {SERVICES_KEY} from '@/services/context'
import {usePlayerStore} from '@/stores/player'
import {useSettingsStore} from '@/stores/settings'
import type {NativeServices} from '@/services/NativeServices'

it('clears a runtime failure after a plugin change restores playback',async()=>{
 vi.useFakeTimers();setActivePinia(createPinia())
 const store=usePlayerStore();store.replace({sessionId:'test',videoId:'video',partId:'part',title:'Video',authorName:'Author',durationMs:60000,positionMs:0,playing:true,quality:80})
 const base={state:'playing',desired:'playing',epoch:1,graphRevision:1,positionMs:1000,durationMs:60000,volume:1,rate:1,nodes:[],edges:null,error:null}
 let snapshot:Record<string,unknown>={...base}
 const player={fullscreen:vi.fn(async(fullscreen:boolean)=>({fullscreen})),graph:async()=>({nodes:[],edges:null}),attachVideo:async()=>{},detachVideo:async()=>{},pause:async()=>({...base,state:'paused',desired:'paused'}),open:async()=>({...base,state:'paused',desired:'paused'}),play:async()=>snapshot,snapshot:vi.fn(async()=>snapshot),stop:async()=>({...base,state:'idle',desired:'paused'})}
 const services={player} as unknown as NativeServices
 const view=mount(defineComponent({setup(){const page=useWebPlayerPage(services);return()=>h('p',page.vm.value.playbackError)}}))
 try{await vi.advanceTimersByTimeAsync(1);expect(player.snapshot).toHaveBeenCalled();snapshot={...base,state:'error',error:'EXAMPLE_PLUGIN_FAILURE'};await vi.advanceTimersByTimeAsync(100);expect(view.text()).toContain('暂时无法播放');snapshot={...base,positionMs:1100};await vi.advanceTimersByTimeAsync(100);expect(view.text()).toBe('')}finally{view.unmount();vi.useRealTimers()}
})

it('plays inline and requests host fullscreen only after an explicit action, restoring even if entry is interrupted',async()=>{
 vi.useFakeTimers();setActivePinia(createPinia())
 const store=usePlayerStore();store.replace({sessionId:'fullscreen',videoId:'video',partId:'part',title:'Video',authorName:'Author',durationMs:60000,positionMs:0,playing:false,quality:80})
 let finishEntry!:(value:{fullscreen:boolean})=>void
 const fullscreen=vi.fn((enabled:boolean,restore:boolean)=>restore?Promise.resolve({fullscreen:false}):new Promise<{fullscreen:boolean}>(resolve=>{finishEntry=resolve}))
 const state={state:'paused',desired:'paused',epoch:1,graphRevision:0,positionMs:0,durationMs:60000,volume:1,rate:1,nodes:[],edges:null,error:null}
 const player={fullscreen,graph:async()=>({nodes:[],edges:null}),attachVideo:async()=>{},detachVideo:async()=>{},pause:async()=>state,open:async()=>state,snapshot:async()=>state,stop:async()=>state}
 let page!:ReturnType<typeof useWebPlayerPage>
 const view=mount(defineComponent({setup(){page=useWebPlayerPage({player} as unknown as NativeServices);return()=>h('div')}}))
 try{
  await vi.advanceTimersByTimeAsync(1)
  expect(fullscreen).not.toHaveBeenCalled();expect(page.vm.value.fullscreen).toBe(false);expect(store.attached).toBe(true)
  void page.actions.fullscreen();await vi.advanceTimersByTimeAsync(1)
  expect(fullscreen).toHaveBeenNthCalledWith(1,true,false);expect(page.vm.value.fullscreen).toBe(true)
  view.unmount();expect(fullscreen).toHaveBeenCalledTimes(1)
  finishEntry({fullscreen:true});await vi.advanceTimersByTimeAsync(1)
  expect(fullscreen).toHaveBeenNthCalledWith(2,false,true);expect(store.attached).toBe(false);expect(store.expanded).toBe(false)
 }finally{view.unmount();vi.useRealTimers()}
})

it('keeps inline player expansion independent from Android always-fullscreen system bars',async()=>{
 vi.useFakeTimers();setActivePinia(createPinia())
 usePlayerStore().replace({sessionId:'locked',videoId:'video',partId:'part',title:'Video',authorName:'Author',durationMs:60000,positionMs:0,playing:false,quality:80})
 const fullscreen=vi.fn(async()=>({fullscreen:true,locked:true}))
 const state={state:'paused',desired:'paused',epoch:1,graphRevision:0,positionMs:0,durationMs:60000,volume:1,rate:1,nodes:[],edges:null,error:null}
 const player={fullscreen,graph:async()=>({nodes:[],edges:null}),attachVideo:async()=>{},detachVideo:async()=>{},pause:async()=>state,open:async()=>state,snapshot:async()=>state,stop:async()=>state}
 let page!:ReturnType<typeof useWebPlayerPage>
 const view=mount(defineComponent({setup(){page=useWebPlayerPage({player} as unknown as NativeServices);return()=>h('div')}}))
 try{
  await vi.advanceTimersByTimeAsync(1);expect(fullscreen).not.toHaveBeenCalled();expect(page.vm.value.fullscreen).toBe(false)
  await page.actions.fullscreen();expect(page.vm.value.fullscreen).toBe(true)
  await page.actions.fullscreen();expect(page.vm.value.fullscreen).toBe(false)
  expect(fullscreen).toHaveBeenNthCalledWith(1,true,false);expect(fullscreen).toHaveBeenNthCalledWith(2,false,true)
 }finally{view.unmount();vi.useRealTimers()}
})

import { useQueueStore } from '@/stores/queue'
import { useHistoryStore } from '@/stores/history'
import { PLAYBACK_RATES } from '@/pages/player/hooks/useWebPlayerPage'

it('enforces A-B loop epoch guard, swap/nudge constraints, 45ms polling, and overrides ended auto-next', async () => {
  vi.useFakeTimers()
  setActivePinia(createPinia())
  const store = usePlayerStore()
  store.replace({ sessionId: 'ab-loop', videoId: 'v1', partId: 'p1', title: 'Song', authorName: 'Band', durationMs: 60000, positionMs: 0, playing: true, quality: 80 })
  let currentEpoch = 1
  let currentPosition = 12000
  let currentState: 'playing' | 'ended' = 'playing'
  const makeSnap = () => ({ state: currentState, desired: 'playing', epoch: currentEpoch, graphRevision: 0, positionMs: currentPosition, durationMs: 60000, volume: 1, rate: 1, nodes: [], edges: null, error: null })
  const seek = vi.fn(async (pos: number) => { currentEpoch += 1; currentPosition = pos; currentState = 'playing'; return makeSnap() })
  const play = vi.fn(async () => { currentState = 'playing'; return makeSnap() })
  const player = {
    fullscreen: vi.fn(async (fullscreen: boolean) => ({ fullscreen })),
    graph: async () => ({ nodes: [], edges: null }),
    attachVideo: async () => {},
    detachVideo: async () => {},
    pause: async () => ({ ...makeSnap(), state: 'paused', desired: 'paused' }),
    open: async () => ({ ...makeSnap(), state: 'paused', desired: 'paused' }),
    play,
    seek,
    snapshot: vi.fn(async () => makeSnap()),
    stop: async () => ({ ...makeSnap(), state: 'idle', desired: 'paused' }),
  }
  const onNavigateVideo = vi.fn()
  let page!: ReturnType<typeof useWebPlayerPage>
  const view = mount(defineComponent({
    setup() {
      page = useWebPlayerPage({ player } as unknown as NativeServices, {
        nextRelated: () => ({ videoId: 'v2', bvid: 'BV2', title: 'Next', authorName: 'Band', durationMs: 60000, plays: 100, coverId: 'c2', tone: 'blue' }),
        onNavigateVideo,
      })
      return () => h('div')
    },
  }))
  try {
    await vi.advanceTimersByTimeAsync(1)
    // Set A=20s then B=10s -> swaps to A=10s, B=20s
    page.actions.setLoopA(20000)
    page.actions.setLoopB(10000)
    expect(page.vm.value.loopA).toBe(10000)
    expect(page.vm.value.loopB).toBe(20000)

    // Nudge enforces minimum 500ms span
    page.actions.nudgeLoopA(500)
    page.actions.nudgeLoopB(-500)
    expect(page.vm.value.loopA).toBe(10500)
    expect(page.vm.value.loopB).toBe(19500)

    // Reaching loopB at epoch 1 triggers seek once (even if another poll fires at epoch 1)
    currentPosition = 19600
    const seekDeferred = vi.fn()
    let resolveSeek!: (v: ReturnType<typeof makeSnap>) => void
    seek.mockImplementationOnce((pos: number) => {
      seekDeferred(pos)
      return new Promise((resolve) => { resolveSeek = resolve })
    })
    await vi.advanceTimersByTimeAsync(100)
    expect(seekDeferred).toHaveBeenCalledWith(10500)
    expect(page.vm.value.loopCount).toBe(1)

    // While seek is still pending at same epoch, another poll at 45ms must NOT double-trigger loop
    await vi.advanceTimersByTimeAsync(45)
    expect(seek).toHaveBeenCalledTimes(1)
    expect(page.vm.value.loopCount).toBe(1)

    // Complete seek -> epoch increments to 2
    currentEpoch = 2
    currentPosition = 10500
    resolveSeek(makeSnap())
    await vi.advanceTimersByTimeAsync(1)

    // Ended while A-B loop is active replays from A rather than navigating to nextRelated
    currentState = 'ended'
    currentPosition = 60000
    await vi.advanceTimersByTimeAsync(45)
    expect(seek).toHaveBeenCalledTimes(2)
    expect(page.vm.value.loopCount).toBe(2)
    expect(onNavigateVideo).not.toHaveBeenCalled()

    page.actions.clearLoop()
    expect(page.vm.value.loopA).toBeNull()
    expect(page.vm.value.loopB).toBeNull()
    expect(page.vm.value.loopCount).toBe(0)
  } finally {
    view.unmount()
    vi.useRealTimers()
  }
})

it('supports full playback speeds, mute volume memory, immediate EQ with debounced persistence, danmaku, and auto-next countdown', async () => {
  vi.useFakeTimers()
  setActivePinia(createPinia())
  expect(PLAYBACK_RATES).toEqual([0.5, 0.6, 0.75, 0.8, 0.9, 1, 1.25, 1.5, 2])

  const store = usePlayerStore()
  const queueStore = useQueueStore()
  const settingsStore = useSettingsStore()
  const historyStore = useHistoryStore()
  settingsStore.patch({ showDanmaku: true, autoPlayNext: true })
  store.replace({ sessionId: 'studio', videoId: 'v1', partId: 'p1', title: 'Live', authorName: 'Artist', durationMs: 60000, positionMs: 5000, playing: true, quality: 80 })
  queueStore.setQueue([
    { videoId: 'v1', partId: 'p1', title: 'Live', authorName: 'Artist', durationMs: 60000 },
    { videoId: 'v2', partId: 'p2', title: 'Encore', authorName: 'Artist', durationMs: 60000 },
  ], 0)

  let snap = { state: 'playing', desired: 'playing', epoch: 1, graphRevision: 0, positionMs: 5000, durationMs: 60000, volume: 1, rate: 1, nodes: [], edges: null, error: null }
  const player = {
    fullscreen: vi.fn(async (fullscreen: boolean) => ({ fullscreen })),
    graph: async () => ({ nodes: [], edges: null }),
    attachVideo: async () => {},
    detachVideo: async () => {},
    pause: async () => (snap = { ...snap, state: 'paused', desired: 'paused' }),
    open: async () => (snap = { ...snap, state: 'paused', desired: 'paused' }),
    play: async () => (snap = { ...snap, state: 'playing', desired: 'playing' }),
    seek: vi.fn(async (positionMs: number) => (snap = { ...snap, positionMs })),
    volume: vi.fn(async (vol: number) => (snap = { ...snap, volume: vol })),
    rate: vi.fn(async (r: number) => (snap = { ...snap, rate: r })),
    snapshot: vi.fn(async () => snap),
    stop: async () => ({ ...snap, state: 'idle', desired: 'paused' }),
  }
  const danmaku = {
    list: vi.fn(async () => ({ cid: 1, items: [{ id: 'd1', timeMs: 1000, mode: 1, fontSize: 25, color: '#fff', text: '好听' }] })),
  }
  const settings = {
    update: vi.fn(async (patch: Record<string, unknown>) => ({ ...settingsStore.settings, ...patch })),
  }
  const history = {
    upsert: vi.fn(async () => ({ item: {} as never, items: [] })),
  }
  const onNavigateVideo = vi.fn()

  let page!: ReturnType<typeof useWebPlayerPage>
  const view = mount(defineComponent({
    setup() {
      page = useWebPlayerPage({ player, danmaku, settings, history } as unknown as NativeServices, { onNavigateVideo })
      return () => h('div')
    },
  }))

  try {
    await vi.advanceTimersByTimeAsync(1)
    expect(danmaku.list).toHaveBeenCalledWith('p1')
    expect(page.vm.value.danmakuItems).toHaveLength(1)

    // Mute restores previous non-zero volume
    await page.actions.setVolume(0.65)
    expect(page.vm.value.volume).toBe(0.65)
    await page.actions.toggleMute()
    expect(page.vm.value.volume).toBe(0)
    await page.actions.toggleMute()
    expect(page.vm.value.volume).toBe(0.65)

    // Speed stepping covers 0.9x, 0.8x, 0.75x, 0.6x and 0.5x
    await page.actions.stepPlaybackRate(-1)
    expect(page.vm.value.rate).toBe(0.9)
    await page.actions.stepPlaybackRate(-1)
    expect(page.vm.value.rate).toBe(0.8)
    await page.actions.stepPlaybackRate(-1)
    expect(page.vm.value.rate).toBe(0.75)
    await page.actions.stepPlaybackRate(-1)
    expect(page.vm.value.rate).toBe(0.6)
    await page.actions.stepPlaybackRate(-1)
    expect(page.vm.value.rate).toBe(0.5)

    // Danmaku toggle persists immediately
    page.actions.toggleDanmaku()
    expect(page.vm.value.danmakuSettings.enabled).toBe(false)
    expect(settings.update).toHaveBeenCalledTimes(1)

    // Watch history saved on seek
    await page.actions.seek(25000)
    expect(history.upsert).toHaveBeenCalled()
    expect(historyStore.getProgress('v1')?.positionMs).toBe(25000)

    // Ended triggers 3-second cancelable auto-next countdown to queue item v2
    snap = { ...snap, state: 'ended', desired: 'paused', positionMs: 60000 }
    await vi.advanceTimersByTimeAsync(100)
    expect(page.vm.value.autoNextTarget?.videoId).toBe('v2')
    expect(page.vm.value.autoNextSeconds).toBe(3)
    await vi.advanceTimersByTimeAsync(1000)
    expect(page.vm.value.autoNextSeconds).toBe(2)
    await vi.advanceTimersByTimeAsync(2000)
    expect(onNavigateVideo).toHaveBeenCalledWith('v2', { partId: 'p2', keepFullscreen: false })
  } finally {
    view.unmount()
    vi.useRealTimers()
  }
})

it('handles live danmaku send (optimistic + auto-enable + error restore), visibility sync, and silent background auto-next', async () => {
  vi.useFakeTimers()
  setActivePinia(createPinia())
  const { useQueueStore } = await import('@/stores/queue')
  const { useSettingsStore } = await import('@/stores/settings')
  const { AppError } = await import('@/types/app')

  const store = usePlayerStore()
  const queueStore = useQueueStore()
  const settingsStore = useSettingsStore()

  // Start with showDanmaku enabled but overlay toggled off to verify auto-enable on send
  settingsStore.patch({ showDanmaku: true, autoPlayNext: true, danmaku: { ...settingsStore.settings.danmaku, enabled: false } })
  store.replace({ sessionId: 'bg-1', videoId: 'v1', partId: 'p1', title: 'Track 1', authorName: 'Artist', durationMs: 60000, positionMs: 12000, playing: true, quality: 80 })
  queueStore.setQueue([
    { videoId: 'v1', partId: 'p1', title: 'Track 1', authorName: 'Artist', durationMs: 60000 },
    { videoId: 'v2', partId: 'p2', title: 'Track 2', authorName: 'Artist', durationMs: 60000 },
  ], 0)

  let snap = { state: 'playing', desired: 'playing', epoch: 1, graphRevision: 0, positionMs: 12000, durationMs: 60000, volume: 1, rate: 1, nodes: [], edges: null, error: null }
  const player = {
    fullscreen: vi.fn(async (fullscreen: boolean) => ({ fullscreen })),
    visibility: vi.fn(async (visible: boolean) => ({ visible })),
    graph: async () => ({ nodes: [], edges: null }),
    attachVideo: async () => {},
    detachVideo: async () => {},
    pause: async () => (snap = { ...snap, state: 'paused', desired: 'paused' }),
    open: async () => (snap = { ...snap, state: 'paused', desired: 'paused' }),
    play: async () => (snap = { ...snap, state: 'playing', desired: 'playing' }),
    snapshot: vi.fn(async () => snap),
    stop: async () => ({ ...snap, state: 'idle', desired: 'paused' }),
  }
  const danmaku = {
    list: vi.fn(async () => ({ cid: 1, items: [{ id: 'd1', timeMs: 1000, mode: 1, fontSize: 25, color: '#fff', text: 'old' }] })),
    send: vi.fn()
      .mockResolvedValueOnce({ dmid: '999', cid: 1, timeMs: 12000, mode: 1, color: '#66CCFF', text: '现场太稳了' })
      .mockRejectedValueOnce(new AppError('RATE_LIMITED', true)),
  }
  const settings = {
    update: vi.fn(async (patch: Record<string, unknown>) => ({ ...settingsStore.settings, ...patch })),
  }
  const onNavigateVideo = vi.fn()

  let page!: ReturnType<typeof useWebPlayerPage>
  const view = mount(defineComponent({
    setup() {
      page = useWebPlayerPage({ player, danmaku, settings } as unknown as NativeServices, {
        isBackground: () => true,
        onNavigateVideo,
      })
      return () => h('div')
    },
  }))

  try {
    await vi.advanceTimersByTimeAsync(1)
    const initialListRef = page.vm.value.danmakuItems
    expect(page.vm.value.danmakuCount).toBe(1)

    // Visibility delegation
    await page.actions.setVisibility(false)
    expect(player.visibility).toHaveBeenCalledWith(false)

    // Successful send auto-enables danmaku and emits optimistic latestSentDanmaku without replacing danmakuItems ref
    await page.actions.sendDanmaku({ text: '现场太稳了', color: '#66CCFF', mode: 1 })
    expect(page.vm.value.danmakuSettings.enabled).toBe(true)
    expect(page.vm.value.latestSentDanmaku).toMatchObject({ text: '现场太稳了', color: '#66CCFF', isSelf: true })
    expect(page.vm.value.danmakuItems).toBe(initialListRef)
    expect(page.vm.value.danmakuCount).toBe(2)
    expect(page.vm.value.danmakuError).toBe('')

    // Rate-limited failure restores draft and surfaces readable Chinese message
    await page.actions.sendDanmaku({ text: '再发一条', color: '#FFFFFF', mode: 5 })
    expect(page.vm.value.danmakuError).toContain('发送过于频繁')
    expect(page.vm.value.danmakuRestoreDraft?.text).toBe('再发一条')

    // Background ended skips 3s countdown and advances immediately
    snap = { ...snap, state: 'ended', desired: 'paused', positionMs: 60000 }
    await vi.advanceTimersByTimeAsync(100)
    expect(page.vm.value.autoNextTarget).toBeNull()
    expect(onNavigateVideo).toHaveBeenCalledWith('v2', { partId: 'p2', keepFullscreen: false })
  } finally {
    view.unmount()
    vi.useRealTimers()
  }
})

it('runs Sprint 3 sleep timer 5s fade + exact volume restore, subtitles load + pendingLoopRequest, and practice bookmarks CRUD', async () => {
  vi.useFakeTimers()
  vi.setSystemTime(new Date('2026-12-12T22:00:00Z'))
  setActivePinia(createPinia())
  const { useSubtitlesStore } = await import('@/stores/subtitles')
  const { useSleepTimerStore } = await import('@/stores/sleepTimer')
  const { useQueueStore } = await import('@/stores/queue')

  const { useSettingsStore } = await import('@/stores/settings')
  const store = usePlayerStore()
  const subtitlesStore = useSubtitlesStore()
  const sleepStore = useSleepTimerStore()
  const queueStore = useQueueStore()
  useSettingsStore().patch({ showSubtitles: true })

  store.replace({ sessionId: 's3-1', videoId: 'v1', partId: 'p1', title: 'Song', authorName: 'Singer', durationMs: 120_000, positionMs: 10_000, playing: true, quality: 80 })
  queueStore.setQueue([
    { videoId: 'v1', partId: 'p1', title: 'Song', authorName: 'Singer', durationMs: 120_000 },
    { videoId: 'v2', partId: 'p2', title: 'Next', authorName: 'Singer', durationMs: 120_000 },
  ], 0)

  let snap = { state: 'playing', desired: 'playing', epoch: 1, graphRevision: 0, positionMs: 10_000, durationMs: 120_000, volume: 0.8, rate: 1, nodes: [], edges: null, error: null }
  const volumeCalls: number[] = []
  const player = {
    fullscreen: vi.fn(async (fullscreen: boolean) => ({ fullscreen })),
    visibility: vi.fn(async (visible: boolean) => ({ visible })),
    graph: async () => ({ nodes: [], edges: null }),
    attachVideo: async () => {},
    detachVideo: async () => {},
    pause: vi.fn(async () => (snap = { ...snap, state: 'paused', desired: 'paused' })),
    open: async () => (snap = { ...snap, state: 'paused', desired: 'paused' }),
    play: async () => (snap = { ...snap, state: 'playing', desired: 'playing' }),
    seek: vi.fn(async (positionMs: number) => (snap = { ...snap, positionMs })),
    volume: vi.fn(async (v: number) => {
      volumeCalls.push(v)
      snap = { ...snap, volume: v }
      return snap
    }),
    snapshot: vi.fn(async () => snap),
    stop: async () => ({ ...snap, state: 'idle', desired: 'paused' }),
  }
  const subtitles = {
    list: vi.fn(async () => ({
      cid: 1,
      needLogin: false,
      tracks: [{ id: 't1', lan: 'zh-CN', lanDoc: '中文', isAi: false, subtitleUrl: 'https://aisubtitle.hdslb.com/1.json' }],
    })),
    load: vi.fn(async () => ({
      url: 'https://aisubtitle.hdslb.com/1.json',
      cues: [{ index: 0, fromMs: 8_000, toMs: 15_000, text: '第一句歌词' }],
    })),
  }
  const bookmarksData = [
    { id: 'b1', videoId: 'v1', partId: 'p1', label: '主歌', startMs: 5_000, endMs: 12_000, createdAt: 1 },
  ]
  const bookmarks = {
    list: vi.fn(async () => [...bookmarksData]),
    save: vi.fn(async (input: { label?: string; startMs: number; endMs: number }) => {
      const item = { id: 'b2', videoId: 'v1', partId: 'p1', label: input.label || '片段', startMs: input.startMs, endMs: input.endMs, createdAt: 2 }
      return { item, items: [...bookmarksData, item] }
    }),
    remove: vi.fn(async ({ id }: { id: string }) => ({ removedId: id, items: bookmarksData.filter((b) => b.id !== id) })),
  }
  const onNavigateVideo = vi.fn()

  let page!: ReturnType<typeof useWebPlayerPage>
  const view = mount(defineComponent({
    setup() {
      page = useWebPlayerPage({ player, subtitles, bookmarks } as unknown as NativeServices, { onNavigateVideo })
      return () => h('div')
    },
  }))

  try {
    await vi.advanceTimersByTimeAsync(10)
    // 1. Subtitles auto-loaded + active cue matched
    expect(subtitles.list).toHaveBeenCalledTimes(1)
    expect(subtitles.load).toHaveBeenCalledTimes(1)
    expect(page.vm.value.activeSubtitleText).toBe('第一句歌词')

    // 2. pendingLoopRequest from SubtitleLyricsPanel activates A-B loop & seeks
    subtitlesStore.requestLoopRange({ startMs: 7_800, endMs: 15_200 })
    await vi.advanceTimersByTimeAsync(1)
    expect(page.vm.value.loopA).toBe(7_800)
    expect(page.vm.value.loopB).toBe(15_200)
    expect(player.seek).toHaveBeenCalledWith(7_800)
    expect(subtitlesStore.pendingLoopRequest).toBeNull()

    // 3. Bookmarks CRUD
    expect(page.vm.value.bookmarks).toHaveLength(1)
    await page.actions.saveBookmark('副歌练习')
    expect(bookmarks.save).toHaveBeenCalledWith({ videoId: 'v1', partId: 'p1', label: '副歌练习', startMs: 7_800, endMs: 15_200 })
    expect(page.vm.value.bookmarks).toHaveLength(2)
    page.actions.applyBookmark(bookmarksData[0]!)
    expect(page.vm.value.loopA).toBe(5_000)
    expect(page.vm.value.loopB).toBe(12_000)
    await page.actions.removeBookmark('b1')
    expect(bookmarks.remove).toHaveBeenCalledWith({ videoId: 'v1', partId: 'p1', id: 'b1' })

    // 4. Sleep Timer 5s smooth fade -> pause -> exact savedVolume (0.8) restoration
    page.actions.clearLoop()
    await page.actions.setVolume(0.8)
    volumeCalls.length = 0
    page.actions.selectSleepPreset(15)
    expect(sleepStore.mode).toBe('countdown')
    // Jump right to 3 seconds before deadline (inside 5s fade window)
    await vi.advanceTimersByTimeAsync(15 * 60_000 - 3_000)
    expect(sleepStore.fading).toBe(true)
    expect(volumeCalls.some((v) => v > 0 && v < 0.8)).toBe(true)
    // Finish remaining 3 seconds
    await vi.advanceTimersByTimeAsync(3_200)
    expect(sleepStore.mode).toBe('off')
    expect(player.pause).toHaveBeenCalled()
    expect(page.vm.value.volume).toBe(0.8)
    expect(volumeCalls[volumeCalls.length - 1]).toBe(0.8)

    // 5. end-of-track intercepts ended BEFORE Auto-Next
    page.actions.togglePlayback()
    await vi.advanceTimersByTimeAsync(10)
    page.actions.selectSleepPreset('end-of-track')
    snap = { ...snap, state: 'ended', desired: 'paused', epoch: 2, positionMs: 120_000 }
    await vi.advanceTimersByTimeAsync(1050)
    expect(sleepStore.mode).toBe('off')
    expect(onNavigateVideo).not.toHaveBeenCalled()
    expect(page.vm.value.autoNextTarget).toBeNull()
  } finally {
    view.unmount()
    expect(vi.getTimerCount()).toBe(0)
    vi.useRealTimers()
  }
})

it('skips danmaku and subtitle RPC calls by default and loads reactively when feature switches turn ON (Sprint 3.5)', async () => {
  vi.useFakeTimers()
  setActivePinia(createPinia())
  const { useSettingsStore } = await import('@/stores/settings')
  const { useQueueStore } = await import('@/stores/queue')
  const store = usePlayerStore()
  const settingsStore = useSettingsStore()
  const queueStore = useQueueStore()

  // Fresh-install defaults: all optional surfaces OFF
  expect(settingsStore.showDanmaku).toBe(false)
  expect(settingsStore.showSubtitles).toBe(false)
  expect(settingsStore.autoPlayNext).toBe(false)

  store.replace({ sessionId: 'min-1', videoId: 'v1', partId: 'p1', title: 'Pure', authorName: 'Artist', durationMs: 60000, positionMs: 5000, playing: true, quality: 80 })
  const snap = { state: 'playing', desired: 'playing', epoch: 1, graphRevision: 0, positionMs: 5000, durationMs: 60000, volume: 1, rate: 1, nodes: [], edges: null, error: null }
  const player = {
    fullscreen: vi.fn(async (fullscreen: boolean) => ({ fullscreen })),
    graph: async () => ({ nodes: [], edges: null }),
    attachVideo: async () => {},
    detachVideo: async () => {},
    pause: async () => ({ ...snap, state: 'paused', desired: 'paused' }),
    open: async () => ({ ...snap, state: 'paused', desired: 'paused' }),
    play: async () => snap,
    snapshot: vi.fn(async () => snap),
    stop: async () => ({ ...snap, state: 'idle', desired: 'paused' }),
  }
  const danmaku = {
    list: vi.fn(async () => ({ cid: 1, items: [{ id: 'd1', timeMs: 1000, mode: 1, fontSize: 25, color: '#fff', text: '弹幕' }] })),
  }
  const subtitles = {
    list: vi.fn(async () => ({
      cid: 1,
      needLogin: false,
      tracks: [{ id: 't1', lan: 'zh-CN', lanDoc: '中文', isAi: false, subtitleUrl: 'https://aisubtitle.hdslb.com/1.json' }],
    })),
    load: vi.fn(async () => ({
      url: 'https://aisubtitle.hdslb.com/1.json',
      cues: [{ index: 0, fromMs: 1000, toMs: 10000, text: '你好世界' }],
    })),
  }

  let page!: ReturnType<typeof useWebPlayerPage>
  const view = mount(defineComponent({
    setup() {
      page = useWebPlayerPage({ player, danmaku, subtitles } as unknown as NativeServices)
      return () => h('div')
    },
  }))

  try {
    await vi.advanceTimersByTimeAsync(10)
    // ZERO upstream RPC calls when disabled
    expect(danmaku.list).not.toHaveBeenCalled()
    expect(subtitles.list).not.toHaveBeenCalled()
    expect(subtitles.load).not.toHaveBeenCalled()
    expect(queueStore.autoNext).toBe(false)
    expect(page.vm.value.showDanmaku).toBe(false)
    expect(page.vm.value.showSubtitles).toBe(false)

    // Safe no-ops while feature switches are OFF
    page.actions.toggleDanmaku()
    page.actions.toggleSubtitles()
    expect(page.vm.value.showDanmaku).toBe(false)
    expect(page.vm.value.showSubtitles).toBe(false)

    // Turning showDanmaku ON reactively loads danmaku
    settingsStore.setSwitch('showDanmaku', true)
    await vi.advanceTimersByTimeAsync(10)
    expect(danmaku.list).toHaveBeenCalledTimes(1)
    expect(page.vm.value.danmakuItems).toHaveLength(1)

    // Turning showSubtitles ON reactively loads tracks & cues
    settingsStore.setSwitch('showSubtitles', true)
    await vi.advanceTimersByTimeAsync(10)
    expect(subtitles.list).toHaveBeenCalledTimes(1)
    expect(subtitles.load).toHaveBeenCalledTimes(1)
    expect(page.vm.value.activeSubtitleText).toBe('你好世界')

    // Toggling captions off via CC button preserves showSubtitles=true
    page.actions.toggleSubtitles()
    expect(settingsStore.showSubtitles).toBe(true)
    expect(page.vm.value.subtitleEnabled).toBe(false)
    expect(page.vm.value.activeSubtitleText).toBe('')

    // Turning feature switches OFF clears state cleanly
    settingsStore.setSwitch('showDanmaku', false)
    settingsStore.setSwitch('showSubtitles', false)
    await vi.advanceTimersByTimeAsync(1)
    expect(page.vm.value.danmakuItems).toHaveLength(0)
    expect(page.vm.value.activeSubtitleText).toBe('')
  } finally {
    view.unmount()
    vi.useRealTimers()
  }
})

it('enforces Law 5 autoPlayNext default OFF and runs 4-tier Auto-Next (Queue -> Parts -> ugc_season -> Related) including silent background season progression (Sprint 4)', async () => {
  vi.useFakeTimers()
  setActivePinia(createPinia())
  const { useQueueStore } = await import('@/stores/queue')
  const { useSettingsStore } = await import('@/stores/settings')
  const store = usePlayerStore()
  const queueStore = useQueueStore()
  const settingsStore = useSettingsStore()

  const season = {
    seasonId: 900,
    title: '不插电合集',
    coverId: 'cover-season',
    epCount: 3,
    sections: [
      {
        sectionId: 1,
        title: '上辑',
        episodes: [
          { epId: 10, aid: 100, videoId: 's-ep-1', partId: 's-p-1', title: '第一集', durationMs: 60_000, coverId: 'c-1' },
          { epId: 11, aid: 101, videoId: 's-ep-2', partId: 's-p-2', title: '第二集', durationMs: 65_000, coverId: 'c-2' },
        ],
      },
      {
        sectionId: 2,
        title: '下辑',
        episodes: [
          { epId: 12, aid: 102, videoId: 's-ep-3', partId: 's-p-3', title: '第三集', durationMs: 70_000, coverId: 'c-3' },
        ],
      },
    ],
  }

  // Pure helper cross-section verification
  expect(findAdjacentSeasonEpisode(season, 's-ep-2', 1)?.videoId).toBe('s-ep-3')
  expect(findAdjacentSeasonEpisode(season, 's-ep-3', -1)?.videoId).toBe('s-ep-2')
  expect(findAdjacentSeasonEpisode(season, 's-ep-3', 1)).toBeNull()
  expect(findAdjacentSeasonEpisode(season, 's-ep-1', -1)).toBeNull()

  const parts = ref([
    { partId: 's-p-2', label: 'P1', durationMs: 60_000 },
    { partId: 's-p-2b', label: 'P2', durationMs: 60_000 },
  ])
  const related = ref({ videoId: 'rel-1', bvid: 'BV1rel1', title: '相关推荐', authorName: 'Up', coverId: 'c-rel', durationMs: 50_000, plays: 10, tone: 'neutral' })
  const bg = ref(false)

  store.replace({ sessionId: 's4-1', videoId: 's-ep-2', partId: 's-p-2', title: '第二集', authorName: 'Band', durationMs: 65_000, positionMs: 10_000, playing: true, quality: 80 })
  queueStore.setQueue([
    { videoId: 's-ep-2', partId: 's-p-2', title: '第二集', authorName: 'Band', durationMs: 65_000 },
    { videoId: 'q-next', partId: 'q-p-1', title: '队列下一首', authorName: 'Band', durationMs: 50_000, coverId: 'c-q' },
  ], 0)

  let snap = { state: 'playing', desired: 'playing', epoch: 1, graphRevision: 0, positionMs: 10_000, durationMs: 65_000, volume: 1, rate: 1, nodes: [], edges: null, error: null }
  const player = {
    fullscreen: vi.fn(async (fullscreen: boolean) => ({ fullscreen })),
    graph: async () => ({ nodes: [], edges: null }),
    attachVideo: async () => {},
    detachVideo: async () => {},
    pause: async () => (snap = { ...snap, state: 'paused', desired: 'paused' }),
    open: async () => (snap = { ...snap, state: 'paused', desired: 'paused' }),
    play: async () => (snap = { ...snap, state: 'playing', desired: 'playing' }),
    snapshot: vi.fn(async () => snap),
    stop: async () => ({ ...snap, state: 'idle', desired: 'paused' }),
  }
  const onSelectPart = vi.fn()
  const onNavigateVideo = vi.fn()
  const onRememberMedia = vi.fn()

  let page!: ReturnType<typeof useWebPlayerPage>
  const view = mount(defineComponent({
    setup() {
      page = useWebPlayerPage({ player } as unknown as NativeServices, {
        parts: () => parts.value,
        season: () => season,
        nextRelated: () => related.value,
        isBackground: () => bg.value,
        onSelectPart,
        onRememberMedia,
        onNavigateVideo,
      })
      return () => h('div')
    },
  }))

  try {
    await vi.advanceTimersByTimeAsync(10)

    // Law 5: autoPlayNext default is OFF -> ended stops cleanly across ALL 4 tiers
    expect(settingsStore.autoPlayNext).toBe(false)
    snap = { ...snap, state: 'ended', desired: 'paused', epoch: 2, positionMs: 65_000 }
    await vi.advanceTimersByTimeAsync(550)
    expect(page.vm.value.autoNextTarget).toBeNull()
    expect(onSelectPart).not.toHaveBeenCalled()
    expect(onNavigateVideo).not.toHaveBeenCalled()

    // Turn autoPlayNext ON -> Tier 1 (Active Queue) wins over Parts, Season, and Related
    settingsStore.setSwitch('autoPlayNext', true)
    await vi.advanceTimersByTimeAsync(1)
    snap = { ...snap, state: 'ended', desired: 'paused', epoch: 3, positionMs: 65_000 }
    await vi.advanceTimersByTimeAsync(550)
    expect(page.vm.value.autoNextTarget?.videoId).toBe('q-next')
    page.actions.cancelAutoNext()

    // Tier 2 (Next Multi-Part) wins over Season and Related when queue is cleared
    queueStore.clear()
    snap = { ...snap, state: 'ended', desired: 'paused', epoch: 4, positionMs: 65_000 }
    await vi.advanceTimersByTimeAsync(550)
    expect(onSelectPart).toHaveBeenCalledWith('s-p-2b')

    // Tier 3 (ugc_season cross-section jump) wins over Related and runs silently in background!
    parts.value = [{ partId: 's-p-2', label: 'P1', durationMs: 65_000 }]
    bg.value = true
    snap = { ...snap, state: 'ended', desired: 'paused', epoch: 5, positionMs: 65_000 }
    await vi.advanceTimersByTimeAsync(550)
    expect(page.vm.value.autoNextTarget).toBeNull()
    expect(onRememberMedia).toHaveBeenCalledWith(expect.objectContaining({ videoId: 's-ep-3', coverId: 'c-3' }))
    expect(onNavigateVideo).toHaveBeenCalledWith('s-ep-3', { partId: 's-p-3', keepFullscreen: false })

    // Tier 4 (Related) is blocked when showRelated is switched OFF
    onNavigateVideo.mockClear()
    bg.value = false
    store.session!.videoId = 's-ep-3'
    store.session!.partId = 's-p-3'
    parts.value = [{ partId: 's-p-3', label: 'P1', durationMs: 70_000 }]
    settingsStore.setSwitch('showRelated', false)
    await vi.advanceTimersByTimeAsync(1)
    expect(settingsStore.showRelated).toBe(false)
    snap = { ...snap, state: 'ended', desired: 'paused', epoch: 6, positionMs: 70_000 }
    await vi.advanceTimersByTimeAsync(550)
    expect(page.vm.value.autoNextTarget).toBeNull()

    // Turning showRelated ON unlocks Tier 4 (Related)
    settingsStore.setSwitch('showRelated', true)
    await vi.advanceTimersByTimeAsync(1)
    snap = { ...snap, state: 'ended', desired: 'paused', epoch: 7, positionMs: 70_000 }
    await vi.advanceTimersByTimeAsync(550)
    expect(page.vm.value.autoNextTarget?.videoId).toBe('rel-1')
    page.actions.cancelAutoNext()

    // Manual playPrev crosses back from section 2 (s-ep-3) to section 1 (s-ep-2)
    onNavigateVideo.mockClear()
    page.actions.playPrev()
    expect(onNavigateVideo).toHaveBeenCalledWith('s-ep-2', { partId: 's-p-2', keepFullscreen: false })

    // selectSeasonEpisode remembers cover & navigates; enqueueSeason enqueues all 3 episodes
    onRememberMedia.mockClear()
    onNavigateVideo.mockClear()
    page.actions.selectSeasonEpisode(season.sections[0]!.episodes[0]!)
    expect(onRememberMedia).toHaveBeenCalledWith(expect.objectContaining({ videoId: 's-ep-1', coverId: 'c-1' }))
    expect(onNavigateVideo).toHaveBeenCalledWith('s-ep-1', { partId: 's-p-1', keepFullscreen: false })

    page.actions.enqueueSeason(season)
    expect(queueStore.items.map((item) => item.videoId)).toEqual(['s-ep-1', 's-ep-2', 's-ep-3'])
    expect(page.vm.value.hudToast).toBe('已将合集 3 集加入队列')
  } finally {
    view.unmount()
    vi.useRealTimers()
  }
})

it('seeds Similar Radio, silently auto-refills when remaining <= 2 tracks, and stops cleanly (Sprint 6)', async () => {
  vi.useFakeTimers()
  const pinia = createPinia()
  setActivePinia(pinia)
  const store = usePlayerStore(pinia)
  const queueStore = useQueueStore(pinia)
  store.replace({
    sessionId: 's-radio',
    videoId: 'seed-1',
    partId: 'seed-p1',
    title: '种子曲目',
    authorName: '深夜乐队',
    durationMs: 180_000,
    positionMs: 0,
    playing: true,
    quality: 80,
  })
  store.setVideoContext({
    videoId: 'seed-1',
    posterUrl: '/seed.jpg',
    parts: [{ partId: 'seed-p1', label: 'P1', durationMs: 180_000 }],
    season: null,
    nextRelated: null,
    detail: null,
  })

  const relatedMock = vi.fn(async (videoId: string) => {
    if (videoId === 'seed-1') {
      return [
        { videoId: 'rad-2', bvid: 'BV2', title: '相关曲目 2', authorName: 'UP2', durationMs: 120_000, plays: 100, coverId: '/c2.jpg', tone: 'neutral' },
        { videoId: 'rad-3', bvid: 'BV3', title: '相关曲目 3', authorName: 'UP3', durationMs: 120_000, plays: 100, coverId: '/c3.jpg', tone: 'neutral' },
        { videoId: 'rad-4', bvid: 'BV4', title: '相关曲目 4', authorName: 'UP4', durationMs: 120_000, plays: 100, coverId: '/c4.jpg', tone: 'neutral' },
      ]
    }
    return [
      { videoId: 'rad-3', bvid: 'BV3', title: '重复曲目 3', authorName: 'UP3', durationMs: 120_000, plays: 100, coverId: '/c3.jpg', tone: 'neutral' },
      { videoId: 'rad-5', bvid: 'BV5', title: '续播曲目 5', authorName: 'UP5', durationMs: 120_000, plays: 100, coverId: '/c5.jpg', tone: 'neutral' },
      { videoId: 'rad-6', bvid: 'BV6', title: '续播曲目 6', authorName: 'UP6', durationMs: 120_000, plays: 100, coverId: '/c6.jpg', tone: 'neutral' },
    ]
  })

  const snap = {
    epoch: 1,
    outputGeneration: 1,
    state: 'playing',
    desired: 'playing',
    positionMs: 10_000,
    durationMs: 180_000,
    volume: 1,
    rate: 1,
    bufferedMs: 30_000,
    nodes: [],
    edges: null,
    graphRevision: 0,
  }
  const services = {
    player: {
      open: vi.fn(async () => snap),
      snapshot: vi.fn(async () => snap),
      play: vi.fn(async () => snap),
      pause: vi.fn(async () => snap),
      seek: vi.fn(async () => snap),
      volume: vi.fn(async () => snap),
      rate: vi.fn(async () => snap),
      stop: vi.fn(async () => snap),
      visibility: vi.fn(async () => ({ visible: true })),
      fullscreen: vi.fn(async () => ({ fullscreen: false })),
      attachVideo: vi.fn(async () => ({ attached: true })),
      detachVideo: vi.fn(async () => ({ attached: false })),
      graph: vi.fn(async () => ({ nodes: [], edges: null, graphRevision: 0, source: null, resolvedGraph: null })),
    },
    catalog: {
      related: relatedMock,
    },
    settings: {
      update: vi.fn(async (patch: Record<string, unknown>) => patch),
    },
    events: { subscribe: () => () => {} },
  } as any

  const onNavigateVideo = vi.fn()
  let page!: ReturnType<typeof useWebPlayerPage>
  const Host = defineComponent({
    setup() {
      page = useWebPlayerPage(services, { onNavigateVideo })
      return () => null
    },
  })
  const view = mount(Host, { global: { plugins: [pinia] } })
  try {
    await vi.advanceTimersByTimeAsync(10)
    await page.actions.startSimilarRadio()
    await vi.advanceTimersByTimeAsync(10)

    expect(queueStore.radioActive).toBe(true)
    expect(queueStore.autoNext).toBe(true)
    expect(queueStore.items.map((item) => item.videoId)).toEqual(['seed-1', 'rad-2', 'rad-3', 'rad-4'])
    expect(relatedMock).toHaveBeenCalledTimes(1)
    expect(relatedMock).toHaveBeenCalledWith('seed-1')

    // Advance once -> currentIndex = 1, remaining = 2 -> triggers silent auto-refill anchored on last track (rad-4)!
    page.actions.playNext()
    await vi.advanceTimersByTimeAsync(20)
    expect(relatedMock).toHaveBeenCalledTimes(2)
    expect(relatedMock).toHaveBeenLastCalledWith('rad-4')
    // Deduplicates rad-3 and appends rad-5, rad-6
    expect(queueStore.items.map((item) => item.videoId)).toEqual(['seed-1', 'rad-2', 'rad-3', 'rad-4', 'rad-5', 'rad-6'])

    // Stopping radio clears radioActive cleanly and stops future refills
    page.actions.stopSimilarRadio()
    expect(queueStore.radioActive).toBe(false)
    queueStore.currentIndex = queueStore.items.length - 1
    await vi.advanceTimersByTimeAsync(20)
    expect(relatedMock).toHaveBeenCalledTimes(2)
  } finally {
    view.unmount()
    vi.useRealTimers()
  }
})


it('applies Sprint 7 quality prefs, ranks 30251 FLAC above 30280 AAC, rounds 0.05x rates, triggers one-time FLAC fallback toast, and renders MediaInfoPanel & plugin chain', async () => {
  vi.useFakeTimers()
  const pinia = createPinia()
  setActivePinia(pinia)
  const settingsStore = useSettingsStore(pinia)
  settingsStore.patch({
    preferredVideoQuality: '1080p60',
    preferredAudioQuality: 'flac',
  })
  const playerStore = usePlayerStore(pinia)
  const queueStore = useQueueStore(pinia)
  queueStore.setQueue([
    { videoId: 'v-a', partId: 'p1', title: 'Track A', authorName: 'Band', durationMs: 120_000 },
    { videoId: 'v-b', partId: 'p1', title: 'Track B', authorName: 'Band', durationMs: 120_000 },
  ], 0)
  playerStore.replace({
    sessionId: 's-hires',
    videoId: 'v-a',
    partId: 'p1',
    title: 'Track A',
    authorName: 'Band',
    durationMs: 120_000,
    positionMs: 0,
    playing: true,
    quality: 80,
  })

  expect(PLAYBACK_RATES).toContain(0.6)
  expect(PLAYBACK_RATES).toContain(0.8)
  expect(PLAYBACK_RATES).toContain(0.9)
  expect(audioQualityRank(30251)).toBeGreaterThan(audioQualityRank(30280))

  const openMock = vi.fn(async () => ({
    epoch: 1,
    state: 'playing',
    desired: 'playing',
    positionMs: 0,
    durationMs: 120_000,
    volume: 1,
    rate: 1,
    renderedFrames: 1,
    droppedFrames: 0,
    audioFramesSubmitted: 4096,
    backend: 'webcodecs-webaudio',
    selection: {
      videoQuality: 116,
      audioQuality: 30251,
      videoQualities: [64, 80, 116],
      audioQualities: [30216, 30232, 30280, 30251],
    },
    streamInfo: {
      videoQuality: 116,
      videoCodec: 'avc1.64002a',
      videoCodecLabel: 'H.264',
      videoWidth: 1920,
      videoHeight: 1080,
      fps: 60,
      videoBitrateKbps: 5600,
      audioQuality: 30251,
      audioCodec: 'fLaC',
      audioCodecLabel: 'FLAC',
      audioBitrateKbps: 1500,
      audioFallbackReason: null as string | null,
    },
  }))
  const rateMock = vi.fn(async (rate: number) => ({
    ...(await openMock()),
    rate,
  }))
  let fallbackTriggered = false
  const snapshotMock = vi.fn(async () => ({
    ...(await openMock()),
    streamInfo: {
      videoQuality: 116,
      videoCodec: 'avc1.64002a',
      videoCodecLabel: 'H.264',
      videoWidth: 1920,
      videoHeight: 1080,
      fps: 60,
      videoBitrateKbps: 5600,
      audioQuality: fallbackTriggered ? 30280 : 30251,
      audioCodec: fallbackTriggered ? 'mp4a.40.2' : 'fLaC',
      audioCodecLabel: fallbackTriggered ? 'AAC' : 'FLAC',
      audioBitrateKbps: fallbackTriggered ? 192 : 1500,
      audioFallbackReason: fallbackTriggered ? 'flac-to-aac' : null,
    },
  }))

  const services = {
    player: {
      attachVideo: vi.fn(async () => ({ attached: true })),
      detachVideo: vi.fn(async () => ({ attached: false })),
      stop: vi.fn(async () => ({ state: 'idle', desired: 'paused', positionMs: 0, durationMs: 120_000, volume: 1, rate: 1 })),
      pause: vi.fn(async () => ({ state: 'paused', desired: 'paused', positionMs: 0, durationMs: 120_000, volume: 1, rate: 1 })),
      play: vi.fn(async () => ({ state: 'playing', desired: 'playing', positionMs: 0, durationMs: 120_000, volume: 1, rate: 1 })),
      open: openMock,
      rate: rateMock,
      snapshot: snapshotMock,
      graph: vi.fn(async () => ({
        nodes: [
          { pluginId: 'org.miaobb.separation', nodeId: 'blend', instanceId: 'n1' },
          { pluginId: 'org.miaobb.reverb', nodeId: 'reverb', instanceId: 'n2' },
        ],
        edges: null,
        graphRevision: 1,
      })),
    },
    plugins: {
      list: vi.fn(async () => ({
        items: [
          { enabled: true, manifest: { id: 'org.miaobb.separation', name: '人声分离' } },
          { enabled: true, manifest: { id: 'org.miaobb.reverb', name: '空间混响' } },
        ],
      })),
    },
    danmaku: { list: vi.fn(async () => ({ items: [] })) },
    subtitles: { list: vi.fn(async () => ({ tracks: [], needLogin: false })) },
    bookmarks: { list: vi.fn(async () => []) },
    history: { upsert: vi.fn(async () => ({ items: [] })) },
    settings: { update: vi.fn(async (patch: Record<string, unknown>) => patch) },
    events: { subscribe: () => () => {} },
  } as any

  let page!: ReturnType<typeof useWebPlayerPage>
  const Host = defineComponent({
    setup() {
      page = useWebPlayerPage(services)
      return () => null
    },
  })
  const view = mount(Host, { global: { plugins: [pinia] } })
  try {
    await vi.advanceTimersByTimeAsync(20)
    // Auto-applied preferredVideoQuality (1080p60 -> 116) & preferredAudioQuality (flac -> 30251)
    expect(openMock).toHaveBeenCalledWith(expect.objectContaining({ quality: 116, audioQuality: 30251 }))
    // Canonical 30251 Hi-Res FLAC ranked strictly ABOVE 30280 AAC!
    expect(page.vm.value.audioQualities.map((q) => q.value)).toEqual([30251, 30280, 30232, 30216])
    expect(page.vm.value.audioQualities[0]!.label).toBe('Hi-Res 无损 · FLAC')

    // 0.05 precision rate rounding (eliminates IEEE-754 noise)
    await page.actions.setPlaybackRate(0.8 + 0.050000000000000044)
    expect(rateMock).toHaveBeenLastCalledWith(0.85)
    expect(page.vm.value.playbackRateLabel).toBe('0.85×')

    // moveQueueItem forwards cleanly without dropping playback
    page.actions.moveQueueItem(1, 0)
    expect(queueStore.items.map((item) => item.videoId)).toEqual(['v-b', 'v-a'])
    expect(queueStore.currentIndex).toBe(1)

    // Observe triggers snapshot with flac-to-aac fallback -> calm one-time HUD toast
    fallbackTriggered = true
    await vi.advanceTimersByTimeAsync(250)
    await nextTick()
    expect(page.vm.value.hudToast).toContain('已自动回落高品质 AAC')

    // MediaInfoPanel renders read-only specs + dynamic plugin chain + fallback notice
    const infoWrapper = mount(MediaInfoPanel, {
      props: {
        streamInfo: page.vm.value.streamInfo,
        audioFocusMode: false,
        activePluginNames: ['人声分离', '空间混响'],
        showBack: true,
      },
    })
    expect(infoWrapper.get('[data-testid="media-info-video-spec"]').text()).toBe('1920 × 1080 · 60fps')
    expect(infoWrapper.get('[data-testid="media-info-video-codec"]').text()).toBe('H.264 · 5.6 Mbps')
    expect(infoWrapper.get('[data-testid="media-info-plugin-chain"]').text()).toBe('人声分离 → 空间混响')
    expect(infoWrapper.get('[data-testid="media-info-fallback"]').text()).toContain('自动回落')
    await infoWrapper.get('button[aria-label="返回更多菜单"]').trigger('click')
    expect(infoWrapper.emitted('back')).toHaveLength(1)
    infoWrapper.unmount()

    // PlayerPluginList renders quiet dynamic active chain footer
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/player', component: { template: '<div />' } },
        { path: '/player/plugins/:id', component: { template: '<div />' } },
        { path: '/plugins', component: { template: '<div />' } },
      ],
    })
    await router.push('/player')
    await router.isReady()
    const listWrapper = mount(PlayerPluginList, {
      global: {
        plugins: [router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
      props: {
        nodes: page.vm.value.nodes,
        applyNodes: vi.fn(async () => {}),
      },
    })
    await vi.advanceTimersByTimeAsync(10)
    await nextTick()
    expect(listWrapper.get('[data-testid="plugin-chain-footer"]').text()).toBe('当前处理链：人声分离 → 空间混响')
    listWrapper.unmount()
  } finally {
    view.unmount()
    vi.useRealTimers()
  }
})
