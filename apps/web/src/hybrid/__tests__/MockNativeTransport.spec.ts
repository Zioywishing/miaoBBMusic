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

  it("supports Sprint 2 cloudFavorites, danmaku.send, filtered search.videos, and search.users RPCs", async () => {
    const transport = new MockNativeTransport()

    const byDuration = await transport.request("search.videos", { query: "现场", cursor: "", order: "pubdate", duration: 3 })
    expect(byDuration.items.length).toBeGreaterThan(0)
    expect(byDuration.items.every((item) => item.durationMs >= 1_800_000)).toBe(true)

    const users = await transport.request("search.users", { query: "城市留声机" })
    expect(users.items).toHaveLength(1)
    expect(users.items[0]!.mid).toBe("10002")
    expect((await transport.request("search.users", { query: "empty" })).items).toEqual([])

    const folders = await transport.request("cloudFavorites.folders", { videoId: "video-1" })
    expect(folders.folders).toHaveLength(3)
    expect(folders.folders.find((f) => f.isPrivate)).toBeTruthy()

    const res = await transport.request("cloudFavorites.resources", { folderId: folders.folders[0]!.id, page: 1, pageSize: 2 })
    expect(res.items).toHaveLength(2)
    expect(res.hasMore).toBe(true)

    const deal = await transport.request("cloudFavorites.deal", { videoId: "video-8", addFolderIds: [folders.folders[2]!.id] })
    expect(deal.favorited).toBe(true)
    const afterFolders = await transport.request("cloudFavorites.folders", { videoId: "video-8" })
    expect(afterFolders.folders.find((f) => f.id === folders.folders[2]!.id)?.favState).toBe(true)

    const dmSent = await transport.request("danmaku.send", { cid: 2048, text: "太好听了", timeMs: 3_000, color: 0xff7204, mode: 1 })
    expect(dmSent.item.color).toBe("#ff7204")
    const dmList = await transport.request("danmaku.list", { cid: 2048 })
    expect(dmList.items.some((item) => item.id === dmSent.dmid)).toBe(true)

    await transport.request("auth.logout", {})
    await expect(transport.request("cloudFavorites.folders", {})).rejects.toMatchObject({ code: "AUTH_REQUIRED" })
    await expect(transport.request("cloudFavorites.deal", { videoId: "video-1", addFolderIds: [folders.folders[0]!.id] })).rejects.toMatchObject({ code: "AUTH_REQUIRED" })
    await expect(transport.request("danmaku.send", { cid: 2048, text: "未登录", timeMs: 1000 })).rejects.toMatchObject({ code: "AUTH_REQUIRED" })
  })

  it('supports Sprint 3 subtitles, practice bookmarks, and subtitle settings RPCs', async () => {
    const transport = new MockNativeTransport()

    const list = await transport.request('subtitles.list', { cid: 2048 })
    expect(list.needLogin).toBe(false)
    expect(list.tracks.map((t) => t.lan)).toEqual(['zh-CN', 'ai-zh'])

    const fetched = await transport.request('subtitles.fetch', { url: list.tracks[0]!.subtitleUrl })
    expect(fetched.cues).toHaveLength(8)

    const bm1 = await transport.request('bookmarks.save', { videoId: 'video-1', partId: 'p1', startMs: 40_000, endMs: 55_000 })
    expect(bm1.item.label).toBe('片段 00:40–00:55')
    const bm2 = await transport.request('bookmarks.save', { videoId: 'video-1', partId: 'p1', label: '前奏', startMs: 5_000, endMs: 15_000 })
    expect(bm2.items.map((i) => i.label)).toEqual(['前奏', '片段 00:40–00:55'])
    await expect(transport.request('bookmarks.save', { videoId: 'video-1', startMs: 10_000, endMs: 10_050 }))
      .rejects.toMatchObject({ code: 'INVALID_PAYLOAD' })

    const afterRemove = await transport.request('bookmarks.remove', { videoId: 'video-1', partId: 'p1', id: bm2.item.id })
    expect(afterRemove.items).toHaveLength(1)

    await transport.request('auth.logout', {})
    const guestSubs = await transport.request('subtitles.list', { cid: 2048 })
    expect(guestSubs).toEqual({ cid: 2048, needLogin: true, tracks: [] })
  })

  it('mirrors Sprint 3.5 feature-switch defaults, bidirectional alias sync, and null reset', async () => {
    const transport = new MockNativeTransport()
    const snap = await transport.request('app.getCoreSnapshot', {})
    expect(snap.settings).toMatchObject({
      showHomeCategories: false,
      showSearchDiscovery: false,
      showDanmaku: false,
      showSubtitles: false,
      autoPlayNext: false,
      enableMiniPlayer: true,
      showComments: true,
      showRelated: true,
      showCommentBadges: false,
      showResumePrompt: false,
    })

    const enabled = await transport.request('settings.update', { autoPlayNext: true, showSubtitles: true, showDanmaku: true })
    expect(enabled).toMatchObject({ autoPlayNext: true, autoNext: true, showSubtitles: true, subtitleEnabled: true, showDanmaku: true })

    const reset = await transport.request('settings.update', { autoPlayNext: null, showSubtitles: null, enableMiniPlayer: null })
    expect(reset).toMatchObject({ autoPlayNext: false, autoNext: false, showSubtitles: false, subtitleEnabled: false, enableMiniPlayer: true })
  })

  it('supports Sprint 4 RPCs and auth guards across following, watchLater, cloudHistory, season, and comments.delete', async () => {
    const transport = new MockNativeTransport()
    const snap = await transport.request('app.getCoreSnapshot', {})
    expect(snap.settings.showFollowingNav).toBe(false)

    const detail = await transport.request('video.getDetail', { videoId: 'video-1' })
    expect(detail.season?.sections).toHaveLength(2)
    expect((await transport.request('video.getDetail', { videoId: 'video-10' })).season).toBeNull()

    expect((await transport.request('following.portal', {})).items).toHaveLength(3)
    const feedPage1 = await transport.request('following.feed', {})
    expect(feedPage1.items).toHaveLength(6)
    expect(feedPage1.hasMore).toBe(true)

    const wl = await transport.request('watchLater.list', {})
    expect(wl.total).toBe(4)
    expect(wl.items.filter((item) => item.watched)).toHaveLength(1)
    await transport.request('watchLater.clearViewed', {})
    expect((await transport.request('watchLater.list', {})).items.some((item) => item.watched)).toBe(false)

    const ch = await transport.request('history.cloudList', { pageSize: 2 })
    expect(ch.items).toHaveLength(2)
    expect(ch.hasMore).toBe(true)
    await transport.request('history.cloudRemove', { videoId: ch.items[0]!.videoId })
    expect((await transport.request('history.cloudList', {})).items).toHaveLength(3)

    const posted = await transport.request('comments.post', { videoId: 'video-1', message: '删除测试' })
    expect(await transport.request('comments.delete', { videoId: 'video-1', rpid: posted.comment.rpid })).toMatchObject({ deleted: true })

    await transport.request('auth.logout', {})
    await expect(transport.request('following.portal', {})).rejects.toMatchObject({ code: 'AUTH_REQUIRED' })
    await expect(transport.request('following.feed', {})).rejects.toMatchObject({ code: 'AUTH_REQUIRED' })
    await expect(transport.request('watchLater.list', {})).rejects.toMatchObject({ code: 'AUTH_REQUIRED' })
    await expect(transport.request('watchLater.add', { videoId: 'video-1' })).rejects.toMatchObject({ code: 'AUTH_REQUIRED' })
    await expect(transport.request('history.cloudList', {})).rejects.toMatchObject({ code: 'AUTH_REQUIRED' })
    await expect(transport.request('comments.delete', { videoId: 'video-1', rpid: 1 })).rejects.toMatchObject({ code: 'AUTH_REQUIRED' })
  })

  it('handles Sprint 5 window.miniMode, window.mediaKeysActive, and settings extensions', async () => {
    const transport = new MockNativeTransport()
    const snap = await transport.request('app.getBootstrapSnapshot', {})
    expect(snap.settings.lastFeedCategory).toBe('rcmd')
    expect(snap.settings.mobileNavPosition).toBe('auto')

    expect(await transport.request('window.miniMode', { enabled: true })).toEqual({ enabled: true, supported: true })
    expect(await transport.request('window.mediaKeysActive', { active: true })).toMatchObject({ active: true })

    const updated = await transport.request('settings.update', {
      lastFeedCategory: 'live',
      mobileNavPosition: 'bottom',
    })
    expect(updated.lastFeedCategory).toBe('live')
    expect(updated.mobileNavPosition).toBe('bottom')

    const reset = await transport.request('settings.update', {
      lastFeedCategory: null,
      mobileNavPosition: null,
    })
    expect(reset.lastFeedCategory).toBe('rcmd')
    expect(reset.mobileNavPosition).toBe('auto')
  })

  it('handles Sprint 6 charts, av170001 resolution, library backup validation/merge, and system text file RPCs', async () => {
    const transport = new MockNativeTransport()

    const weekly = await transport.request('feed.recommended', { category: 'weekly', page: 1 })
    expect(weekly.chartLabel).toContain('期')
    expect(weekly.hasMore).toBe(false)

    const avDetail = await transport.request('video.getDetail', { videoId: 'av170001' })
    expect(avDetail.bvid).toMatch(/^BV/)

    const exported = await transport.request('library.exportJson', {})
    expect(JSON.parse(exported.content)).toMatchObject({ schemaVersion: 1, app: 'MiaoMusic' })

    const m3u8 = await transport.request('library.exportM3u8', { nodeId: 'folder-ktv' })
    expect(m3u8.content).toContain('#EXTM3U')
    expect(m3u8.count).toBeGreaterThan(0)

    await expect(transport.request('library.importJson', { content: 'not-json' })).rejects.toMatchObject({ code: 'INVALID_BACKUP_FORMAT' })
    await expect(transport.request('library.importJson', { content: JSON.stringify({ schemaVersion: 99 }) })).rejects.toMatchObject({ code: 'INVALID_BACKUP_FORMAT' })

    const merged = await transport.request('library.importJson', { content: exported.content, mode: 'merge' })
    expect(merged.skippedDuplicates).toBeGreaterThan(0)

    expect(await transport.request('system.saveTextFile', { suggestedName: 'b.json', content: exported.content })).toMatchObject({ saved: true, supported: true })
    const opened = await transport.request('system.openTextFile', {})
    expect(opened.canceled).toBe(false)
    expect(opened.content).toBe(exported.content)
  })
})
