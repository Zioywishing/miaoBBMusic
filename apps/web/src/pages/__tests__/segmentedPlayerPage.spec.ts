import { beforeEach, expect, it, vi } from 'vitest'
import { defineComponent, nextTick } from 'vue'
import { mount, flushPromises } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import type { NativeServices } from '@/services/NativeServices'
import { usePlayerStore } from '@/stores/player'
import { useSegmentedPlayerPage } from '@/pages/player/hooks/useSegmentedPlayerPage'
import PlayerView from '@/pages/player/components/PlayerView.vue'

const doubles = vi.hoisted(() => ({ players: [] as any[] }))
vi.mock('@/playback/ResourcePlaybackController', () => ({ ResourcePlaybackController: class {
  port: any; position = 0; desired = 'paused'; state = 'paused'
  constructor(_media: any, readonly observe: any) { doubles.players.push(this) }
  snapshot() { return { position: this.position, desired: this.desired, state: this.state } }
  load = vi.fn(async (port: any, position: number) => { this.port = port; this.position = position })
  play = vi.fn(() => { this.desired = 'playing'; this.state = 'playing'; this.observe({ ...this.snapshot() }) })
  pause = vi.fn(() => { this.desired = 'paused'; this.state = 'paused'; this.observe({ ...this.snapshot() }) })
  seek = vi.fn(async (position: number) => { this.position = position })
  switchAudio = vi.fn(async () => {})
  switchResource = vi.fn(async (_port: any) => {})
  dispose = vi.fn(async () => { await this.port?.release() })
} }))
function session(id = 'one') { return { sessionId: 'resource:' + id, videoId: id, partId: id + '-part', title: id, authorName: 'artist', durationMs: 60000, positionMs: 0, playing: false, quality: 80, audioMode: 'original' as const, mediaUrl: '', videoUrl: '', audioUrl: '' } }
function resource() { return { get: vi.fn(async () => ({ timeline: { durationMicros: 60e6 } })), release: vi.fn(async () => {}) } }
function fixture() {
  const port = resource(), artifact = { release: vi.fn(async () => {}) }
  const task = { taskId: 'job', state: 'completed', phase: 'inference', revision: 4, generation: 1, artifactKey: 'artifact' }
  const playback = { resolve: vi.fn(async () => port), configuration: vi.fn(async () => ({ modelHash: 'model', processingVersion: 'processing' })), ensure: vi.fn(async () => task), task: vi.fn(async () => task), artifact: vi.fn(async () => artifact), releaseRequest: vi.fn(async () => {}), command: vi.fn(async () => task) }
  const legacy = vi.fn(() => { throw Error('Legacy player API must not be called') })
  const services = { playback, player: { create: legacy, update: legacy, setAudioMode: legacy }, separation: { start: legacy, cancel: legacy } } as unknown as NativeServices
  let hook!: ReturnType<typeof useSegmentedPlayerPage>
  const component = defineComponent({ setup() { hook = useSegmentedPlayerPage(services); return {} }, template: '<video data-player-media />' })
  const wrapper = mount(component, { attachTo: document.body })
  return { wrapper, hook: () => hook, playback, port, legacy }
}
beforeEach(() => { setActivePinia(createPinia()); doubles.players.length = 0; usePlayerStore().replace(session()) })

it('allows selecting accompaniment again while the independent producer is still running', async () => {
  const f = fixture(); await flushPromises()
  f.playback.task.mockResolvedValue({ taskId: 'job', state: 'running', phase: 'inference', revision: 4, generation: 1, artifactKey: 'artifact' })
  await f.hook().actions.enableInstrumental(); await flushPromises()
  await f.hook().actions.setAudioMode('original')
  await new Promise(done => setTimeout(done, 550)); await flushPromises()
  const vm = f.hook().vm.value
  const view = mount(PlayerView, { props: { ...vm, session: vm.session! } })
  expect((view.find('.mode button:nth-child(2)').element as HTMLButtonElement).disabled).toBe(false)
  await f.hook().actions.enableInstrumental(); await flushPromises()
  expect(usePlayerStore().session!.audioMode).toBe('instrumental')
  view.unmount(); f.wrapper.unmount(); await flushPromises()
})

it('submits separation independently without pausing playback and detaches without cancellation', async () => {
  const f = fixture(); await flushPromises()
  const player = doubles.players[0]
  expect(player.play).toHaveBeenCalledOnce()
  await f.hook().actions.enableInstrumental(); await flushPromises()
  expect(f.playback.ensure).toHaveBeenCalledWith(expect.objectContaining({ source: { provider: 'bilibili', videoId: 'one', partId: 'one-part', sourceVersion: '' } }))
  expect(player.pause).not.toHaveBeenCalled()
  expect(player.switchAudio).toHaveBeenCalledOnce()
  expect(usePlayerStore().session!.audioMode).toBe('instrumental')
  f.wrapper.unmount(); await flushPromises()
  expect(f.playback.releaseRequest).toHaveBeenCalledOnce()
  expect(f.playback.command).not.toHaveBeenCalled()
  expect(f.port.release).toHaveBeenCalledOnce()
  expect(f.legacy).not.toHaveBeenCalled()
})

it('releases a late source resource after navigation without loading it into the new player', async () => {
  const f = fixture()
  const late = resource(); let resolve!: (port: any) => void
  f.playback.resolve.mockImplementationOnce(() => new Promise(done => { resolve = done }))
  await flushPromises()
  usePlayerStore().replace(session('two')); await nextTick(); await flushPromises()
  resolve(late); await flushPromises()
  expect(late.release).toHaveBeenCalledOnce()
  expect(doubles.players[0].load).not.toHaveBeenCalled()
  expect(doubles.players.at(-1).load).toHaveBeenCalledOnce()
  f.wrapper.unmount(); await flushPromises()
})

it('does not submit an old-source job when model discovery completes after navigation', async () => {
  const f = fixture(); await flushPromises()
  let resolve!: (config: any) => void
  f.playback.configuration.mockImplementationOnce(() => new Promise(done => { resolve = done }))
  const operation = f.hook().actions.enableInstrumental()
  usePlayerStore().replace(session('two')); await nextTick(); await flushPromises()
  resolve({ modelHash: 'model', processingVersion: 'processing' }); await operation
  expect(f.playback.ensure).not.toHaveBeenCalled()
  expect(f.hook().vm.value.separationStatus).toBe('idle')
  f.wrapper.unmount(); await flushPromises()
})

it('honors pause while original media resolution is still pending', async () => {
  const f = fixture()
  let resolve!: (port: any) => void
  f.playback.resolve.mockImplementationOnce(() => new Promise(done => { resolve = done }))
  await flushPromises()
  f.hook().actions.togglePlayback()
  expect(f.hook().vm.value.desiredPlaying).toBe(false)
  resolve(f.port); await flushPromises()
  expect(doubles.players[0].play).not.toHaveBeenCalled()
  expect(doubles.players[0].pause).toHaveBeenCalled()
  f.wrapper.unmount(); await flushPromises()
})

it('keeps original selected when a pending artifact acquisition completes late', async () => {
  const f = fixture(); await flushPromises()
  let resolve!: (artifact: any) => void
  const artifact = { release: vi.fn(async () => {}) }
  f.playback.artifact.mockImplementationOnce(() => new Promise(done => { resolve = done }))
  await f.hook().actions.enableInstrumental(); await flushPromises()
  await f.hook().actions.setAudioMode('original')
  resolve(artifact); await flushPromises()
  expect(artifact.release).toHaveBeenCalledOnce()
  expect(doubles.players[0].switchAudio).toHaveBeenCalledExactlyOnceWith()
  expect(usePlayerStore().session!.audioMode).toBe('original')
  f.wrapper.unmount(); await flushPromises()
})

it('resumes an existing cancelled job when accompaniment is requested again', async () => {
  const f = fixture(); await flushPromises()
  f.playback.ensure.mockResolvedValueOnce({ taskId: 'job', state: 'cancelled', phase: 'inference', revision: 8, generation: 1, artifactKey: 'artifact' })
  await f.hook().actions.enableInstrumental(); await flushPromises()
  expect(f.playback.command).toHaveBeenCalledWith('resume', expect.objectContaining({ taskId: 'job', expectedRevision: 8 }))
  expect(usePlayerStore().session!.audioMode).toBe('instrumental')
  f.wrapper.unmount(); await flushPromises()
})


it('discards a slower earlier quality resolution after a newer quality selection', async () => {
  const f = fixture(); await flushPromises()
  let resolve!: (port: any) => void
  const late = resource(), latest = resource()
  f.playback.resolve.mockImplementationOnce(() => new Promise(done => { resolve = done }))
  f.playback.resolve.mockResolvedValueOnce(latest)
  const first = f.hook().actions.changeQuality(64)
  await f.hook().actions.changeQuality(80)
  resolve(late); await first
  expect(late.release).toHaveBeenCalledOnce()
  expect(doubles.players[0].switchResource).toHaveBeenCalledExactlyOnceWith(latest)
  expect(usePlayerStore().session!.quality).toBe(80)
  f.wrapper.unmount(); await flushPromises()
})

it('shows persistent disk-budget pause without automatically resuming the producer or pausing original playback', async () => {
  const f = fixture(); await flushPromises()
  f.playback.task.mockResolvedValue(Object.assign({ taskId: 'job', state: 'paused', phase: 'inference', revision: 5, generation: 1, artifactKey: 'artifact' }, { error: 'DISK_BUDGET_EXHAUSTED' }))
  await f.hook().actions.enableInstrumental(); await flushPromises()
  await new Promise(done => setTimeout(done, 550)); await flushPromises()
  expect(f.hook().vm.value.playbackError).toContain('磁盘预算不足')
  expect(f.hook().vm.value.instrumentalPending).toBe(false)
  expect(f.playback.task).toHaveBeenCalledOnce()
  expect(f.playback.command).not.toHaveBeenCalled()
  expect(doubles.players[0].pause).not.toHaveBeenCalled()
  expect(usePlayerStore().session!.audioMode).toBe('original')
  f.wrapper.unmount(); await flushPromises()
})

it('does not label a freshly mounted original resource as accompaniment from a retained session', async () => {
  usePlayerStore().session!.audioMode = 'instrumental'
  const f = fixture(); await flushPromises()
  expect(usePlayerStore().session!.audioMode).toBe('original')
  expect(f.playback.ensure).not.toHaveBeenCalled()
  expect(f.playback.command).not.toHaveBeenCalled()
  await f.hook().actions.enableInstrumental(); await flushPromises()
  expect(usePlayerStore().session!.audioMode).toBe('instrumental')
  f.wrapper.unmount(); await flushPromises()
})

it('explicit retry replaces a failed resource at the retained position without cancelling separation', async () => {
  const f = fixture(); await flushPromises()
  await f.hook().actions.enableInstrumental(); await flushPromises()
  const old = doubles.players[0]; old.state = 'error'; old.position = 32
  old.observe({ ...old.snapshot(), error: 'MEDIA_HTTP_503' })
  expect(f.hook().vm.value.playbackFailed).toBe(true)
  const view = mount(PlayerView, { props: { ...f.hook().vm.value, session: f.hook().vm.value.session! } })
  await view.findAll('button').find(button => button.text() === '重新加载播放')!.trigger('click')
  expect(view.emitted('retry')).toHaveLength(1)
  const replacement = resource(); f.playback.resolve.mockResolvedValueOnce(replacement)
  const retry = f.hook().actions.retryPlayback()
  await f.hook().actions.retryPlayback(); await retry; await flushPromises()
  expect(doubles.players).toHaveLength(2)
  expect(old.dispose).toHaveBeenCalledOnce()
  expect(doubles.players[1].load).toHaveBeenCalledWith(replacement, 32)
  expect(usePlayerStore().session!.audioMode).toBe('original')
  expect(f.hook().vm.value.playbackFailed).toBe(false)
  expect(f.playback.command).not.toHaveBeenCalled()
  view.unmount(); f.wrapper.unmount(); await flushPromises()
})

it('fences reset-generated time updates while a retry resolves its new resource', async () => {
  const f = fixture(); await flushPromises()
  const player = doubles.players[0]; player.position = 32; player.state = 'error'
  player.observe({ ...player.snapshot(), error: 'MEDIA_CLOCK_STALLED' })
  let resolve!: (value: any) => void
  f.playback.resolve.mockImplementationOnce(() => new Promise(done => { resolve = done }))
  const pending = f.hook().actions.retryPlayback(); await flushPromises()
  // HTMLMediaElement.load() emits timeupdate at zero during old pipeline teardown.
  const media = f.wrapper.find('video').element as HTMLVideoElement
  media.currentTime = 0
  f.hook().actions.captureMediaTime()
  expect(usePlayerStore().session?.positionMs).toBe(32000)
  resolve(resource()); await pending; await flushPromises()
  expect(doubles.players[1].load).toHaveBeenCalledWith(expect.anything(), 32)
  doubles.players[1].position = 45
  f.hook().actions.captureMediaTime()
  expect(usePlayerStore().session?.positionMs).toBe(45000)
  f.wrapper.unmount()
})

it('retries the selected accompaniment after a seek supersedes its in-flight switch', async () => {
  const f = fixture(); await flushPromises()
  const player = doubles.players[0]
  let reject!: (error: Error) => void
  player.switchAudio.mockImplementationOnce(() => new Promise((_done, fail) => { reject = fail }))
  await f.hook().actions.enableInstrumental(); await flushPromises()
  await f.hook().actions.seek(12000)
  reject(new DOMException('Switch superseded', 'AbortError')); await flushPromises()
  expect(f.hook().vm.value.playbackError).toBe('')
  expect(f.hook().vm.value.instrumentalPending).toBe(true)
  await new Promise(done => setTimeout(done, 550)); await flushPromises()
  expect(player.switchAudio).toHaveBeenCalledTimes(2)
  expect(usePlayerStore().session!.audioMode).toBe('instrumental')
  expect(f.playback.command).not.toHaveBeenCalled()
  f.wrapper.unmount(); await flushPromises()
})
