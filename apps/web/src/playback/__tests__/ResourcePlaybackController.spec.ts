import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { MediaResourceSnapshot, TrackSnapshot } from '@contracts/generated/miaobb/v2/playback'
import { ResourcePlaybackController, type PlaybackEngine } from '@/playback/ResourcePlaybackController'
import type { PlaybackResourcePort } from '@/playback/ports'

const bytes = new ArrayBuffer(1)
function track(end = 60): TrackSnapshot {
  return { leaseId: 'lease', generation: 'one', revision: 1, timelineReady: true, mime: 'test', timescale: 1000, timestampOffsetTicks: 0, initUrl: 'init', initSha256: 'hash', finalized: false, coverage: [{ startTicks: 0, endTicks: end * 1000 }], fragments: Array.from({ length: end / 2 }, (_, sequence) => ({ sequence, startTicks: sequence * 2000, durationTicks: 2000, byteLength: 1, sha256: 'hash', url: String(sequence) })) }
}
function snapshot(end = 60): MediaResourceSnapshot { return { resourceId: 'resource', timeline: { originMicros: 0, videoStartMicros: 0, audioStartMicros: 0, durationMicros: 60e6 }, video: track(end), original: track(end) } }
function resource(value = snapshot()): PlaybackResourcePort { return { get: vi.fn(async () => value), read: vi.fn(async () => bytes), release: vi.fn(async () => {}) } }
function fixture() {
  const media = document.createElement('video')
  Object.defineProperty(media, 'paused', { value: true, writable: true })
  Object.defineProperty(media, 'readyState', { value: 4, writable: true })
  Object.defineProperty(media, 'buffered', { value: { length: 1, start: () => 0, end: () => 60 } })
  const engine: PlaybackEngine = { open: vi.fn(async () => 1), append: vi.fn(async () => {}), trimBehind: vi.fn(async () => {}), seek: vi.fn(async (time) => { media.currentTime = time }), play: vi.fn(async () => { Object.assign(media, { paused: false }) }), pause: vi.fn(() => { Object.assign(media, { paused: true }) }), finish: vi.fn(async () => {}), dispose: vi.fn() }
  const controller = new ResourcePlaybackController(media, () => {}, engine)
  return { media, engine, controller }
}
beforeEach(() => vi.useFakeTimers())
afterEach(() => vi.useRealTimers())

it('bounds the forward window and waits for shared six-second coverage', async () => {
  const { engine, controller } = fixture()
  const value = snapshot(4), port = resource(value)
  await controller.load(port)
  controller.play()
  await vi.advanceTimersByTimeAsync(250)
  expect(engine.play).not.toHaveBeenCalled()
  expect(controller.snapshot().state).toBe('buffering')
  value.video = track(); value.original = track()
  await vi.advanceTimersByTimeAsync(250)
  expect(engine.play).toHaveBeenCalledOnce()
  expect(engine.append).toHaveBeenCalledTimes(30) // 15 two-second fragments per track.
  await controller.dispose()
  expect(port.release).toHaveBeenCalledOnce()
})

it('discards a late source response after replacement and releases its lease', async () => {
  const { engine, controller } = fixture()
  const old = resource()
  let resolve!: (value: MediaResourceSnapshot) => void
  old.get = vi.fn(() => new Promise<MediaResourceSnapshot>(done => { resolve = done }))
  const pending = controller.load(old)
  const next = resource()
  await controller.load(next)
  resolve(snapshot())
  await pending
  expect(engine.open).toHaveBeenCalledOnce()
  expect(old.release).toHaveBeenCalledOnce()
  await controller.dispose()
  await vi.advanceTimersByTimeAsync(1000)
  expect(next.get).toHaveBeenCalledOnce()
})

it('keeps a later pause when an outstanding play rejects', async () => {
  const { engine, controller } = fixture()
  await controller.load(resource())
  let reject!: (reason: Error) => void
  engine.play = vi.fn(() => new Promise<void>((_, fail) => { reject = fail }))
  controller.play()
  await vi.advanceTimersByTimeAsync(250)
  controller.pause()
  reject(new Error('interrupted by pause'))
  await vi.advanceTimersByTimeAsync(0)
  expect(controller.snapshot()).toMatchObject({ desired: 'paused', state: 'paused', error: undefined })
  await controller.dispose()
})

it('seeks by rebuilding a bounded window and preserves paused intent', async () => {
  const { engine, controller } = fixture()
  await controller.load(resource())
  await controller.seek(40)
  expect(engine.open).toHaveBeenCalledTimes(2)
  expect(engine.seek).toHaveBeenLastCalledWith(40)
  expect(engine.play).not.toHaveBeenCalled()
  expect(engine.append).toHaveBeenCalledTimes(50)
  await controller.dispose()
})

it('surfaces resource and generation failures without starting playback', async () => {
  const { engine, controller } = fixture()
  const value = snapshot(), port = resource(value)
  await controller.load(port)
  value.original!.generation = 'replaced'
  await vi.advanceTimersByTimeAsync(250)
  expect(controller.snapshot()).toMatchObject({ state: 'error', desired: 'paused', error: 'MEDIA_GENERATION_CHANGED' })
  expect(engine.play).not.toHaveBeenCalled()
  await controller.dispose()
})

it('waits for a real producer to publish its init and first timeline mapping', async () => {
  const { engine, controller } = fixture()
  const value = snapshot()
  for (const track of [value.video!, value.original!]) {
    track.initUrl = null; track.initSha256 = null; track.timescale = 0
    track.timelineReady = false; track.fragments = []; track.coverage = []
  }
  await controller.load(resource(value))
  controller.play()
  await vi.advanceTimersByTimeAsync(250)
  expect(engine.open).not.toHaveBeenCalled()
  expect(controller.snapshot().state).not.toBe('error')
  value.video = track(); value.original = track()
  await vi.advanceTimersByTimeAsync(250)
  expect(engine.open).toHaveBeenCalledOnce()
  expect(engine.play).toHaveBeenCalledOnce()
  await controller.dispose()
})

it('rejects an unready audio track without interrupting the current resource', async () => {
  const { engine, controller } = fixture()
  const base = resource()
  await controller.load(base)
  const candidate = { get: vi.fn(async () => track(4)), read: vi.fn(async () => bytes), release: vi.fn(async () => {}) }
  const calls = vi.mocked(engine.pause).mock.calls.length
  await expect(controller.switchAudio(candidate)).rejects.toThrow('AUDIO_TARGET_NOT_READY')
  expect(engine.pause).toHaveBeenCalledTimes(calls)
  expect(candidate.release).toHaveBeenCalledOnce()
  expect(base.release).not.toHaveBeenCalled()
  await controller.dispose()
})

it('switches at the current position using only the artifact read port and returns to original', async () => {
  const { media, engine, controller } = fixture()
  const base = resource()
  await controller.load(base)
  media.currentTime = 12
  const candidate = { get: vi.fn(async () => ({ ...track(), mime: 'flac' })), read: vi.fn(async () => bytes), release: vi.fn(async () => {}) }
  await controller.switchAudio(candidate)
  expect(engine.seek).toHaveBeenLastCalledWith(12)
  expect(candidate.read).toHaveBeenCalled()
  expect(candidate.release).not.toHaveBeenCalled()
  expect(base.release).not.toHaveBeenCalled()
  await controller.switchAudio()
  expect(engine.seek).toHaveBeenLastCalledWith(12)
  expect(candidate.release).toHaveBeenCalledOnce()
  await controller.dispose()
})

it('restores the previous track paused when candidate initialization fails', async () => {
  const { engine, controller } = fixture()
  await controller.load(resource())
  controller.play()
  const candidate = { get: vi.fn(async () => track()), read: vi.fn(async () => { throw new Error('BAD_HASH') }), release: vi.fn(async () => {}) }
  await expect(controller.switchAudio(candidate)).rejects.toThrow('BAD_HASH')
  expect(controller.snapshot().state).toBe('paused')
  expect(controller.snapshot().desired).toBe('paused')
  expect(engine.open).toHaveBeenCalledTimes(2)
  expect(candidate.release).toHaveBeenCalledOnce()
  await controller.dispose()
})

it('releases a late preflight candidate when a source replacement supersedes it', async () => {
  const { controller } = fixture()
  await controller.load(resource())
  let resolve!: (value: TrackSnapshot) => void
  const candidate = { get: vi.fn(() => new Promise<TrackSnapshot>(done => { resolve = done })), read: vi.fn(async () => bytes), release: vi.fn(async () => {}) }
  const pending = controller.switchAudio(candidate)
  await Promise.resolve()
  await controller.load(resource())
  resolve(track())
  await expect(pending).rejects.toThrow('Playback superseded')
  expect(candidate.release).toHaveBeenCalledOnce()
  await controller.dispose()
})

it('a new original selection cancels an outstanding accompaniment preflight', async () => {
  const { controller, engine } = fixture()
  await controller.load(resource())
  let resolve!: (value: TrackSnapshot) => void
  const candidate = { get: vi.fn(() => new Promise<TrackSnapshot>(done => { resolve = done })), read: vi.fn(async () => bytes), release: vi.fn(async () => {}) }
  const pending = controller.switchAudio(candidate)
  await Promise.resolve()
  await controller.switchAudio()
  resolve(track())
  await expect(pending).rejects.toThrow('Switch superseded')
  expect(engine.open).toHaveBeenCalledOnce()
  expect(candidate.release).toHaveBeenCalledOnce()
  await controller.dispose()
})

it('keeps the current media while a quality candidate prepares and commits at the live position', async () => {
  const { controller, engine, media } = fixture()
  const old = resource(); await controller.load(old)
  controller.play(); await vi.advanceTimersByTimeAsync(250)
  const value = snapshot(4), next = resource(value)
  media.currentTime = 10
  const operation = controller.switchResource(next)
  await vi.advanceTimersByTimeAsync(200)
  expect(engine.open).toHaveBeenCalledOnce()
  expect(old.release).not.toHaveBeenCalled()
  media.currentTime = 11; value.video = track(); value.original = track()
  await vi.advanceTimersByTimeAsync(200); await operation
  expect(engine.seek).toHaveBeenLastCalledWith(11)
  expect(controller.snapshot().desired).toBe('playing')
  expect(old.release).toHaveBeenCalledOnce()
  await controller.dispose()
})

it('restores the old quality paused when candidate bytes fail verification', async () => {
  const { controller, engine } = fixture()
  const old = resource(); await controller.load(old)
  const next = resource(); next.read = vi.fn(async () => { throw new Error('BAD_HASH') })
  await expect(controller.switchResource(next)).rejects.toThrow('BAD_HASH')
  expect(old.release).not.toHaveBeenCalled()
  expect(next.release).toHaveBeenCalledOnce()
  expect(controller.snapshot()).toMatchObject({ state: 'paused', desired: 'paused' })
  expect(engine.open).toHaveBeenCalledTimes(2)
  await controller.dispose()
})


it('drains a finalized sub-quarter-second tail instead of pausing forever', async () => {
  const { media, engine, controller } = fixture()
  const value = snapshot()
  value.video!.finalized = true; value.original!.finalized = true
  await controller.load(resource(value), 59.8)
  expect(engine.finish).toHaveBeenCalledOnce()
  controller.play()
  await vi.advanceTimersByTimeAsync(500)
  expect(engine.play).toHaveBeenCalled()
  expect(controller.snapshot().state).toBe('playing')
  controller.pause()
  vi.mocked(engine.play).mockClear()
  await vi.advanceTimersByTimeAsync(500)
  expect(engine.play).not.toHaveBeenCalled()
  await controller.dispose()
})

it('still pauses on a short unfinished tail while waiting for its producer', async () => {
  const { engine, controller } = fixture()
  await controller.load(resource(), 59.8)
  controller.play()
  await vi.advanceTimersByTimeAsync(500)
  expect(engine.finish).not.toHaveBeenCalled()
  expect(engine.play).not.toHaveBeenCalled()
  expect(controller.snapshot().state).toBe('buffering')
  await controller.dispose()
})


it('rebuilds trimmed media from the beginning when replaying after ended', async () => {
  const { media, engine, controller } = fixture()
  await controller.load(resource(), 40)
  media.currentTime = 60
  media.dispatchEvent(new Event('ended'))
  expect(controller.snapshot().state).toBe('ended')
  controller.play()
  await vi.advanceTimersByTimeAsync(0)
  expect(engine.seek).toHaveBeenLastCalledWith(0)
  expect(engine.open).toHaveBeenCalledTimes(2)
  expect(controller.snapshot().desired).toBe('playing')
  await controller.dispose()
})


it('keeps publishing future fragments and EOS while the browser play promise is pending', async () => {
  const { engine, media, controller } = fixture()
  const value = snapshot(), port = resource(value)
  let finishPlay!: () => void
  engine.play = vi.fn(() => new Promise<void>(resolve => { finishPlay = resolve }))
  engine.finish = vi.fn(async () => { Object.assign(media, { paused: false, readyState: 4 }); finishPlay() })
  await controller.load(port)
  controller.play()
  await vi.advanceTimersByTimeAsync(250)
  const appended = vi.mocked(engine.append).mock.calls.length
  expect(controller.snapshot().state).toBe('buffering')
  media.currentTime = 40
  value.video!.finalized = true; value.original!.finalized = true
  await vi.advanceTimersByTimeAsync(500)
  expect(vi.mocked(engine.append).mock.calls.length).toBeGreaterThan(appended)
  expect(engine.finish).toHaveBeenCalledOnce()
  expect(engine.play).toHaveBeenCalledOnce()
  expect(controller.snapshot().state).toBe('playing')
  await controller.dispose()
})

it('does not project playing while the browser reports decoder underflow', async () => {
  const { engine, media, controller } = fixture()
  Object.assign(media, { readyState: 2 })
  await controller.load(resource())
  controller.play()
  await vi.advanceTimersByTimeAsync(500)
  expect(engine.play).toHaveBeenCalledOnce()
  expect(controller.snapshot().state).toBe('buffering')
  await controller.dispose()
})


it('detects a buffered frozen clock, rebuilds once, then exposes a retryable error', async () => {
  const { media, engine, controller } = fixture()
  const base = resource()
  await controller.load(base, 12)
  controller.play()
  await vi.advanceTimersByTimeAsync(1500)
  expect(controller.snapshot().state).toBe('buffering')
  await vi.advanceTimersByTimeAsync(4000)
  expect(engine.open).toHaveBeenCalledTimes(2)
  expect(engine.seek).toHaveBeenLastCalledWith(12)
  expect(base.release).not.toHaveBeenCalled()
  await vi.advanceTimersByTimeAsync(5500)
  expect(controller.snapshot()).toMatchObject({ state: 'error', desired: 'paused', error: 'MEDIA_CLOCK_STALLED', position: 12 })
  expect(media.paused).toBe(true)
  expect(engine.open).toHaveBeenCalledTimes(2)
  await controller.dispose()
})

it('does not classify paused or advancing playback as a frozen clock', async () => {
  const { media, engine, controller } = fixture()
  await controller.load(resource())
  await vi.advanceTimersByTimeAsync(10000)
  expect(engine.open).toHaveBeenCalledOnce()
  controller.play()
  for (let i = 0; i < 30; i++) {
    media.currentTime += 0.25
    await vi.advanceTimersByTimeAsync(250)
  }
  expect(controller.snapshot().state).toBe('playing')
  expect(engine.open).toHaveBeenCalledOnce()
  controller.pause()
  await vi.advanceTimersByTimeAsync(10000)
  expect(controller.snapshot().state).toBe('paused')
  expect(engine.open).toHaveBeenCalledOnce()
  await controller.dispose()
})

it('prepares a selected track for replay after ended without seeking beyond coverage or autoplaying', async () => {
  const { media, engine, controller } = fixture()
  const value = snapshot(); value.video!.finalized = true; value.original!.finalized = true
  await controller.load(resource(value))
  media.currentTime = 60; media.dispatchEvent(new Event('ended'))
  const alternate = { get: vi.fn(async () => ({ ...track(), finalized: true })), read: vi.fn(async () => bytes), release: vi.fn(async () => {}) }
  await controller.switchAudio(alternate)
  expect(controller.snapshot()).toMatchObject({ position: 0, desired: 'paused', state: 'paused', error: undefined })
  expect(engine.play).not.toHaveBeenCalled()
  controller.play(); await vi.advanceTimersByTimeAsync(250)
  expect(engine.play).toHaveBeenCalledOnce()
  expect(alternate.read).toHaveBeenCalled()
  await controller.dispose()
})

it('prepares a new quality after ended at zero while keeping playback paused', async () => {
  const { media, engine, controller } = fixture()
  const value = snapshot(); value.video!.finalized = true; value.original!.finalized = true
  await controller.load(resource(value))
  media.currentTime = 60; media.dispatchEvent(new Event('ended'))
  const pending = controller.switchResource(resource(value))
  const outcome = pending.then(() => 'ready', error => String(error))
  await vi.advanceTimersByTimeAsync(31000)
  expect(await outcome).toBe('ready')
  expect(controller.snapshot()).toMatchObject({ position: 0, desired: 'paused', state: 'paused' })
  expect(engine.play).not.toHaveBeenCalled()
  await controller.dispose()
})
