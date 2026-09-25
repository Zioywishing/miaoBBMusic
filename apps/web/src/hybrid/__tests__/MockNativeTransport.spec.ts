import { afterEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'

describe('MockNativeTransport', () => {
  afterEach(() => vi.useRealTimers())

  it('returns a complete bootstrap snapshot', async () => {
    const transport = new MockNativeTransport()
    const snapshot = await transport.request('app.getBootstrapSnapshot', {})

    expect(snapshot.auth.status).toBe('authenticated')
    expect(snapshot.favorites.children.length).toBeGreaterThan(0)
    expect(snapshot.models.length).toBeGreaterThan(0)
  })

  it('searches, paginates and exposes deterministic empty and error cases', async () => {
    const transport = new MockNativeTransport()

    const first = await transport.request('search.videos', { query: '周杰伦', cursor: '' })
    const second = await transport.request('search.videos', { query: '周杰伦', cursor: first.nextCursor })
    const empty = await transport.request('search.videos', { query: 'empty', cursor: '' })

    expect(first.items).toHaveLength(6)
    expect(second.items[0].id).not.toBe(first.items[0].id)
    expect(empty.items).toEqual([])
    await expect(transport.request('search.videos', { query: 'error', cursor: '' })).rejects.toMatchObject({ code: 'SOURCE_TEMPORARY' })
  })

  it('mutates a nested favorite tree and persists the in-memory native snapshot', async () => {
    const transport = new MockNativeTransport()
    const created = await transport.request('favorite.createFolder', { name: '练习', parentId: 'folder-ktv' })
    await transport.request('favorite.addVideo', { folderId: created.nodeId, videoId: 'video-1' })
    const snapshot = await transport.request('app.getBootstrapSnapshot', {})

    const parent = snapshot.favorites.children.find((node) => node.id === 'folder-ktv')
    const child = parent?.children.find((node) => node.id === created.nodeId)
    expect(child?.name).toBe('练习')
    expect(child?.videoIds).toContain('video-1')
  })

  it('advances and cancels model and separation jobs through events', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const events: string[] = []
    const unsubscribe = transport.subscribe((event) => events.push(event.topic))

    const modelJob = await transport.request('model.install', { modelId: 'uvr-karaoke-v2' })
    const separationJob = await transport.request('separation.start', { videoId: 'video-1' })
    await transport.request('separation.cancel', { taskId: separationJob.taskId })
    await new Promise((resolve) => window.setTimeout(resolve, 30))
    unsubscribe()

    expect(modelJob.taskId).toBeTruthy()
    expect(events).toContain('model.progressChanged')
    expect(events).toContain('separation.progressChanged')
  })

  it('covers handshake, authentication, settings and cache contracts', async () => {
    const transport = new MockNativeTransport({ platform: 'mobile' })
    const topics: string[] = []
    transport.subscribe((event) => topics.push(event.topic))

    await expect(transport.request('system.handshake', { webBuildVersion: 'test', protocolMinVersion: 1, protocolMaxVersion: 1 })).resolves.toMatchObject({ platform: 'mobile', selectedProtocolVersion: 1 })
    await expect(transport.request('auth.startQrLogin', {})).resolves.toMatchObject({ qrResourceId: expect.stringContaining('data:image/svg+xml') })
    await expect(transport.request('auth.pollQrLogin', {})).resolves.toMatchObject({ status: 'authenticated' })
    await expect(transport.request('auth.logout', {})).resolves.toEqual({ status: 'anonymous', user: null })
    await expect(transport.request('settings.update', { wifiOnly: false })).resolves.toMatchObject({ wifiOnly: false })
    await expect(transport.request('cache.clear', {})).resolves.toEqual({ clearedBytes: 386_000_000 })

    expect(topics).toEqual(expect.arrayContaining(['auth.stateChanged', 'settings.changed', 'cache.statsChanged']))
  })

  it('covers favorite rename, remove, delete and validation failures', async () => {
    const transport = new MockNativeTransport()
    const created = await transport.request('favorite.createFolder', { name: '  练习  ', parentId: 'folder-ktv' })

    await transport.request('favorite.renameNode', { nodeId: created.nodeId, name: '改名' })
    await transport.request('favorite.addVideo', { folderId: created.nodeId, videoId: 'video-1' })
    await transport.request('favorite.addVideo', { folderId: created.nodeId, videoId: 'video-1' })
    await transport.request('favorite.removeVideo', { folderId: created.nodeId, videoId: 'video-1' })
    await transport.request('favorite.deleteNode', { nodeId: created.nodeId })

    await expect(transport.request('favorite.createFolder', { name: '', parentId: 'root' })).rejects.toMatchObject({ code: 'FOLDER_NAME_REQUIRED' })
    await expect(transport.request('favorite.createFolder', { name: 'x', parentId: 'missing' })).rejects.toMatchObject({ code: 'FOLDER_NOT_FOUND' })
    await expect(transport.request('favorite.addVideo', { folderId: 'missing', videoId: 'x' })).rejects.toMatchObject({ code: 'FOLDER_NOT_FOUND' })
    await expect(transport.request('favorite.renameNode', { nodeId: 'missing', name: 'x' })).rejects.toMatchObject({ code: 'FOLDER_NOT_FOUND' })
    await expect(transport.request('favorite.deleteNode', { nodeId: 'missing' })).rejects.toMatchObject({ code: 'FOLDER_NOT_FOUND' })
  })

  it('covers video, player, model and task failure contracts', async () => {
    const transport = new MockNativeTransport()

    await expect(transport.request('search.videos', { query: '  ', cursor: '' })).rejects.toMatchObject({ code: 'QUERY_REQUIRED' })
    await expect(transport.request('video.getDetail', { videoId: 'missing' })).rejects.toMatchObject({ code: 'VIDEO_NOT_FOUND' })
    await expect(transport.request('player.updatePlaybackState', { positionMs: 0, playing: true })).rejects.toMatchObject({ code: 'PLAYER_NOT_READY' })
    const player = await transport.request('player.createSession', { videoId: 'video-1', partId: '' })
    await expect(transport.request('player.updatePlaybackState', { positionMs: 123, playing: false })).resolves.toMatchObject({ positionMs: 123, playing: false })
    await expect(transport.request('player.changeQuality', { quality: 64 })).resolves.toMatchObject({ quality: 64 })
    await expect(transport.request('player.setAudioMode', { audioMode: 'vocal' })).resolves.toMatchObject({ audioMode: 'vocal' })
    expect(player.partId).toBe('video-1-part-1')

    await expect(transport.request('model.install', { modelId: 'missing' })).rejects.toMatchObject({ code: 'MODEL_NOT_FOUND' })
    await expect(transport.request('model.remove', { modelId: 'missing' })).rejects.toMatchObject({ code: 'MODEL_NOT_FOUND' })
    await expect(transport.request('separation.cancel', { taskId: 'missing' })).rejects.toMatchObject({ code: 'TASK_NOT_FOUND' })
  })

  it('completes a separation job and removes an installed model', async () => {
    vi.useFakeTimers()
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const separation = await transport.request('separation.start', { videoId: 'video-1' })
    await vi.advanceTimersByTimeAsync(5)
    const model = await transport.request('model.install', { modelId: 'uvr-karaoke-v2' })
    await vi.advanceTimersByTimeAsync(5)
    await expect(transport.request('model.remove', { modelId: 'uvr-karaoke-v2' })).resolves.toEqual({ removed: true })
    const snapshot = await transport.request('app.getBootstrapSnapshot', {})

    expect(snapshot.tasks.find((item) => item.id === separation.taskId)?.status).toBe('completed')
    expect(snapshot.tasks.find((item) => item.id === model.taskId)?.status).toBe('completed')
    expect(snapshot.models[0].status).toBe('available')
  })

  it('rejects an unknown method at the protocol boundary', async () => {
    const transport = new MockNativeTransport()
    await expect(transport.request('missing.method' as never, {} as never)).rejects.toMatchObject({ code: 'METHOD_NOT_FOUND' })
  })
})
