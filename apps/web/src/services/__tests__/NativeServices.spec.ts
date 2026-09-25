import { beforeEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { NativeServices } from '@/services/NativeServices'
import type { NativeTransport } from '@/hybrid/NativeTransport'

describe('NativeServices', () => {
  let services: NativeServices

  beforeEach(() => {
    services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }))
  })

  it('maps the native bootstrap DTO to app-owned models', async () => {
    const snapshot = await services.app.getBootstrapSnapshot()

    expect(snapshot.user?.displayName).toBe('喵春')
    expect(snapshot.favoriteTree.nodes[0].label).toBe('KTV 必点')
    expect(snapshot.settings.wifiOnly).toBe(true)
  })

  it('maps search and detail data without leaking DTO field names', async () => {
    const result = await services.catalog.search({ keyword: '周杰伦', cursor: '' })
    const detail = await services.catalog.getVideo(result.videos[0].videoId)

    expect(result.videos[0]).toMatchObject({ videoId: 'video-1', authorName: '音乐现场' })
    expect(detail.parts[0]).toMatchObject({ partId: 'video-1-part-1', label: '完整现场版' })
  })

  it('normalizes native errors', async () => {
    await expect(services.catalog.search({ keyword: 'error', cursor: '' })).rejects.toMatchObject({
      name: 'AppError',
      code: 'SOURCE_TEMPORARY',
      canRetry: true,
    })
  })

  it('maps authentication, playback and every mutation service', async () => {
    const events: Array<{ topic: string; sequence: string }> = []
    const stop = services.events.subscribe((event) => {
      events.push(event)
    })

    await services.auth.startQrLogin()
    await expect(services.auth.pollQrLogin()).resolves.toMatchObject({ status: 'authenticated' })
    await expect(services.auth.logout()).resolves.toEqual({ status: 'anonymous', user: null })
    const player = await services.playback.create({ videoId: 'video-1', partId: 'video-1-part-1' })
    const folder = await services.favorites.createFolder({ label: '服务测试', parentNodeId: 'root' })
    await services.favorites.addVideo({ nodeId: folder.nodeId, videoId: player.videoId })
    await services.favorites.removeVideo({ nodeId: folder.nodeId, videoId: player.videoId })
    await services.favorites.renameNode({ nodeId: folder.nodeId, label: '重命名' })
    await services.favorites.deleteNode(folder.nodeId)
    const modelTask = await services.models.install('uvr-karaoke-v2')
    await services.models.remove('uvr-karaoke-v2')
    await expect(services.settings.update({ autoProfile: false })).resolves.toMatchObject({ autoProfile: false })
    await expect(services.cache.clear()).resolves.toMatchObject({ clearedBytes: 386_000_000 })
    stop()

    expect(modelTask.taskId).toBeTruthy()
    expect(events.map((event) => event.topic)).toEqual(expect.arrayContaining(['auth.changed', 'favorites.changed', 'settings.changed']))
    expect(events.map((event) => event.sequence)).toEqual(events.map((_, index) => String(index + 1)))
  })

  it('waits for async subscribers and allows unsubscribing', async () => {
    const listener = vi.fn(async () => Promise.resolve())
    const stop = services.events.subscribe(listener)
    await services.settings.update({ followSystem: false })
    expect(listener).toHaveBeenCalled()
    const calls = listener.mock.calls.length
    stop()
    await services.settings.update({ followSystem: true })
    expect(listener).toHaveBeenCalledTimes(calls)
  })

  it('normalizes non-protocol failures', async () => {
    const transport: NativeTransport = {
      request: vi.fn().mockRejectedValue(new Error('socket closed')) as NativeTransport['request'],
      subscribe: () => () => undefined,
    }
    const failingServices = new NativeServices(transport)

    await expect(failingServices.cache.clear()).rejects.toMatchObject({ name: 'AppError', code: 'UNEXPECTED_ERROR', canRetry: false })
  })

  it('rejects an incompatible native protocol before bootstrap', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const request = vi.spyOn(transport, 'request').mockResolvedValueOnce({ selectedProtocolVersion: 2, platform: 'desktop', capabilities: [] } as never)
    const incompatibleServices = new NativeServices(transport)

    await expect(incompatibleServices.app.getBootstrapSnapshot()).rejects.toMatchObject({
      name: 'AppError',
      code: 'PROTOCOL_VERSION_MISMATCH',
      canRetry: false,
    })
    expect(request).toHaveBeenCalledOnce()
  })
})
