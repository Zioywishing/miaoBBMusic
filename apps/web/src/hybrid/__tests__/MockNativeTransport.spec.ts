import { afterEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'

describe('MockNativeTransport', () => {
  afterEach(() => vi.useRealTimers())

  it('returns a complete bootstrap snapshot', async () => {
    const transport = new MockNativeTransport()
    const snapshot = await transport.request('app.getBootstrapSnapshot', {})

    expect(snapshot.auth.status).toBe('authenticated')
    expect(snapshot.favorites.children.length).toBeGreaterThan(0)
    expect(snapshot.favoriteVideos.length).toBeGreaterThan(0)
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

  it('covers handshake, authentication, settings and cache contracts', async () => {
    const transport = new MockNativeTransport({ platform: 'mobile' })
    const topics: string[] = []
    transport.subscribe((event) => topics.push(event.topic))

    await expect(transport.request('system.handshake', { webBuildVersion: 'test', protocolMinVersion: 1, protocolMaxVersion: 1 })).resolves.toMatchObject({ platform: 'mobile', selectedProtocolVersion: 1 })
    await expect(transport.request('auth.startQrLogin', {})).resolves.toMatchObject({ qrResourceId: expect.stringContaining('data:image/svg+xml') })
    await expect(transport.request('auth.pollQrLogin', {})).resolves.toMatchObject({ status: 'authenticated' })
    await expect(transport.request('auth.logout', {})).resolves.toEqual({ status: 'anonymous', user: null })
    await expect(transport.request('settings.update', { resumePlayback: false })).resolves.toMatchObject({ resumePlayback: false })
    await expect(transport.request('cache.clear', {})).resolves.toEqual({ clearedBytes: 210_000_000 })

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

  it('rejects an unknown method at the protocol boundary', async () => {
    const transport = new MockNativeTransport()
    await expect(transport.request('missing.method' as never, {} as never)).rejects.toMatchObject({ code: 'METHOD_NOT_FOUND' })
  })

  it('supports Wave 1/2B feed, comments, interact, space, danmaku, search meta, and watch history RPCs', async () => {
    const transport = new MockNativeTransport()

    const feed = await transport.request('feed.recommended', { category: 'live', page: 1, freshIdx: 1 })
    expect(feed.items).toHaveLength(6)
    expect(feed.hasMore).toBe(true)

    const related = await transport.request('video.related', { videoId: 'video-1' })
    expect(related.items.every((item) => item.id !== 'video-1')).toBe(true)

    await expect(transport.request('video.interact', { videoId: 'video-1', action: 'coin', multiply: 2, selectLike: true }))
      .resolves.toMatchObject({ liked: true, coined: 2 })
    await expect(transport.request('video.interact', { videoId: 'video-1', action: 'unlike' }))
      .resolves.toMatchObject({ liked: false })
    await expect(transport.request('video.interact', { targetMid: '10002', action: 'follow' }))
      .resolves.toMatchObject({ following: true })
    await expect(transport.request('video.interact', { targetMid: '10002', action: 'unfollow' }))
      .resolves.toMatchObject({ following: false })

    const comments = await transport.request('comments.list', { videoId: 'video-1', sort: 'time' })
    expect(comments.items.length).toBeGreaterThan(0)
    const posted = await transport.request('comments.post', { videoId: 'video-1', message: '顶一个', root: comments.pinned!.rpid })
    expect(posted.comment.root).toBe(comments.pinned!.rpid)

    const profile = await transport.request('space.profile', { mid: '10001' })
    expect(profile.name).toBe('音乐现场')
    await expect(transport.request('space.profile', { mid: 'missing' })).rejects.toMatchObject({ code: 'SPACE_NOT_FOUND' })

    const videos = await transport.request('space.videos', { mid: '10001', order: 'stow', keyword: '晴天' })
    expect(videos.items.every((item) => item.title.includes('晴天'))).toBe(true)

    const dm = await transport.request('danmaku.list', { cid: 2048 })
    expect(dm.cid).toBe(2048)
    expect(dm.items.length).toBeGreaterThan(0)

    expect((await transport.request('search.hot', {})).items.length).toBeGreaterThan(0)
    expect((await transport.request('search.suggest', { term: '' })).items).toEqual([])
    expect((await transport.request('search.suggest', { term: '夜曲' })).items.length).toBeGreaterThan(0)

    const updated = await transport.request('history.upsert', { videoId: 'video-3', positionMs: 12_345 })
    expect(updated.item.positionMs).toBe(12_345)
    await expect(transport.request('history.remove', { videoId: 'video-3' })).resolves.toBeTruthy()
    await expect(transport.request('history.clear', {})).resolves.toEqual({ items: [] })
  })
})
