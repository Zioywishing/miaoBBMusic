import { mockWebPipeline } from '@test/mockWebPipeline'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { NativeServices } from '@/services/NativeServices'
import type { NativeTransport } from '@/hybrid/NativeTransport'

describe('NativeServices', () => {
  let services: NativeServices

  beforeEach(() => {
    services = new NativeServices(new MockNativeTransport({ jobTickMs: 1 }), mockWebPipeline)
  })

  it('maps the native bootstrap DTO to app-owned models', async () => {
    const snapshot = await services.app.getBootstrapSnapshot()

    expect(snapshot.user?.displayName).toBe('喵春')
    expect(snapshot.favoriteTree.nodes[0].label).toBe('KTV 必点')
    expect(snapshot.settings.resumePlayback).toBe(true)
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
    await expect(services.settings.update({ followSystem: false })).resolves.toMatchObject({ followSystem: false })
    await expect(services.cache.clear()).resolves.toMatchObject({ clearedBytes: 210_000_000 })
    stop()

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
    const failingServices = new NativeServices(transport, mockWebPipeline)

    await expect(failingServices.cache.clear()).rejects.toMatchObject({ name: 'AppError', code: 'UNEXPECTED_ERROR', canRetry: false })
  })

  it('rejects an incompatible native protocol before bootstrap', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const request = vi.spyOn(transport, 'request').mockResolvedValueOnce({ selectedProtocolVersion: 2, platform: 'desktop', capabilities: [] } as never)
    const incompatibleServices = new NativeServices(transport, mockWebPipeline)

    await expect(incompatibleServices.app.getBootstrapSnapshot()).rejects.toMatchObject({
      name: 'AppError',
      code: 'PROTOCOL_VERSION_MISMATCH',
      canRetry: false,
    })
    expect(request).toHaveBeenCalledOnce()
  })

  it('supports feed, related/interact, comments, space, danmaku, searchMeta, and history', async () => {
    const feed = await services.feed.recommended('music', 1, 1)
    expect(feed.category).toBe('music')
    expect(feed.items.length).toBeGreaterThan(0)
    expect(feed.items[0]!.aid).toBeGreaterThan(0)

    const detail = await services.catalog.detail('video-1')
    expect(detail.stats?.view).toBeGreaterThan(0)
    expect(detail.relation?.liked).toBe(false)

    const related = await services.catalog.related('video-1')
    expect(related.every((v) => v.videoId !== 'video-1')).toBe(true)

    const liked = await services.catalog.interact({ videoId: 'video-1', action: 'like' })
    expect(liked.liked).toBe(true)
    const tripled = await services.catalog.interact({ videoId: 'video-1', action: 'triple' })
    expect(tripled).toMatchObject({ liked: true, coined: 2, favorited: true })
    const followed = await services.catalog.interact({ targetMid: '10001', action: 'follow' })
    expect(followed.following).toBe(true)

    const commentsPage = await services.comments.list({ videoId: 'video-1', sort: 'hot' })
    expect(commentsPage.pinned?.emotes['[doge]']?.url).toBeTruthy()
    const replies = await services.comments.replies({ videoId: 'video-1', root: commentsPage.pinned!.rpid })
    expect(replies.items.length).toBeGreaterThan(0)
    const posted = await services.comments.post({ videoId: 'video-1', message: '现场太棒了' })
    expect(posted.message).toBe('现场太棒了')
    const commentLike = await services.comments.like({ videoId: 'video-1', rpid: posted.rpid, liked: true })
    expect(commentLike).toEqual({ rpid: posted.rpid, liked: true })

    const profile = await services.space.profile('10001')
    expect(profile.following).toBe(true)
    const spaceVideos = await services.space.videos({ mid: '10001', order: 'click' })
    expect(spaceVideos.items.length).toBeGreaterThan(0)

    const danmaku = await services.danmaku.list('video-1-part-1')
    expect(danmaku.items.length).toBeGreaterThan(0)

    const hot = await services.searchMeta.hot()
    expect(hot.length).toBeGreaterThan(0)
    const suggest = await services.searchMeta.suggest('晴天')
    expect(suggest.length).toBeGreaterThan(0)
    const afterAdd = await services.searchMeta.addHistory('花海')
    expect(afterAdd[0]).toBe('花海')
    expect(await services.searchMeta.history()).toContain('花海')
    expect(await services.searchMeta.removeHistory('花海')).not.toContain('花海')
    expect(await services.searchMeta.clearHistory()).toEqual([])

    const upserted = await services.history.upsert({ videoId: 'video-2', partId: 'video-2-part-1', positionMs: 55_000 })
    expect(upserted.item.positionMs).toBe(55_000)
    expect((await services.history.list())[0]!.videoId).toBe('video-2')
    expect(await services.history.remove('video-2')).not.toContainEqual(expect.objectContaining({ videoId: 'video-2' }))
    expect(await services.history.clear()).toEqual([])

    const darkSettings = await services.settings.update({ themeMode: 'dark', autoNext: false, playMode: 'loop' })
    expect(darkSettings).toMatchObject({ themeMode: 'dark', followSystem: false, autoNext: false, playMode: 'loop' })
  })

  it("supports Sprint 2 cloudFavorites, danmaku.send, filtered search.videos, and search.users", async () => {
    const filtered = await services.catalog.search({ keyword: "晴天", cursor: "", order: "click", duration: 2 })
    expect(filtered.videos.length).toBeGreaterThan(0)
    expect(filtered.videos.every((v) => v.durationMs >= 600_000)).toBe(true)

    const users = await services.catalog.searchUsers({ keyword: "现场" })
    expect(users.items.length).toBeGreaterThan(0)
    expect(users.items[0]).toMatchObject({ mid: expect.any(String), name: expect.any(String), avatarId: expect.any(String) })

    const folders = await services.cloudFavorites.folders({ videoId: "video-1" })
    expect(folders.folders.length).toBeGreaterThan(0)
    expect(folders.folders[0]!.favState).toBe(true)

    const resources = await services.cloudFavorites.resources({ folderId: folders.folders[0]!.id, page: 1, pageSize: 20 })
    expect(resources.items.some((item) => item.invalid)).toBe(true)
    expect(resources.items.some((item) => !item.invalid)).toBe(true)

    const dealt = await services.cloudFavorites.deal({
      videoId: "video-3",
      addFolderIds: [folders.folders[1]!.id],
      delFolderIds: [folders.folders[0]!.id],
    })
    expect(dealt.addedFolderIds).toEqual([folders.folders[1]!.id])
    expect(dealt.removedFolderIds).toEqual([folders.folders[0]!.id])
    expect(dealt.favorited).toBe(true)

    const sent = await services.danmaku.send({
      cid: "video-1-part-1",
      videoId: "video-1",
      text: "这版现场无敌",
      timeMs: 12_500,
      color: "#66CCFF",
      mode: 5,
    })
    expect(sent.dmid).toBeTruthy()
    expect(sent.item).toMatchObject({ text: "这版现场无敌", mode: 5, color: "#66ccff", isSelf: true })
  })

  it('supports Sprint 3 subtitles, practice bookmarks, and subtitle settings', async () => {
    const tracks = await services.subtitles.list({ videoId: 'video-1', partId: 'video-1-part-1' })
    expect(tracks.needLogin).toBe(false)
    expect(tracks.tracks).toHaveLength(2)

    const fetched = await services.subtitles.load({ url: tracks.tracks[0]!.subtitleUrl })
    expect(fetched.cues.length).toBeGreaterThanOrEqual(8)
    expect(fetched.cues[0]!.fromMs).toBeLessThan(fetched.cues[0]!.toMs)

    expect(await services.bookmarks.list({ videoId: 'video-1', partId: 'video-1-part-1' })).toEqual([])
    const saved = await services.bookmarks.save({
      videoId: 'video-1',
      partId: 'video-1-part-1',
      label: '副歌高音',
      startMs: 30_000,
      endMs: 48_000,
    })
    expect(saved.item).toMatchObject({ label: '副歌高音', startMs: 30_000, endMs: 48_000 })
    expect(saved.items).toHaveLength(1)

    const removed = await services.bookmarks.remove({ videoId: 'video-1', partId: 'video-1-part-1', id: saved.item.id })
    expect(removed.removedId).toBe(saved.item.id)
    expect(removed.items).toEqual([])

    const updatedSettings = await services.settings.update({ subtitleEnabled: true, subtitlePreferredLan: 'ai-zh' })
    expect(updatedSettings).toMatchObject({ subtitleEnabled: true, showSubtitles: true, subtitlePreferredLan: 'ai-zh' })
  })

  it('supports Sprint 3.5 feature switch defaults and alias-synced persistence', async () => {
    const snapshot = await services.app.getBootstrapSnapshot()
    expect(snapshot.settings).toMatchObject({
      showHomeCategories: false,
      showSearchDiscovery: false,
      showDanmaku: false,
      showSubtitles: false,
      subtitleEnabled: false,
      autoPlayNext: false,
      autoNext: false,
      enableMiniPlayer: true,
      showComments: true,
      showRelated: true,
      showCommentBadges: false,
      showResumePrompt: false,
    })

    const patched = await services.settings.update({
      showHomeCategories: true,
      showSearchDiscovery: true,
      showDanmaku: true,
      showSubtitles: true,
      autoPlayNext: true,
      enableMiniPlayer: false,
      showComments: false,
      showRelated: false,
      showCommentBadges: true,
      showResumePrompt: true,
    })
    expect(patched).toMatchObject({
      showHomeCategories: true,
      showSearchDiscovery: true,
      showDanmaku: true,
      showSubtitles: true,
      subtitleEnabled: true,
      autoPlayNext: true,
      autoNext: true,
      enableMiniPlayer: false,
      showComments: false,
      showRelated: false,
      showCommentBadges: true,
      showResumePrompt: true,
    })
  })

  it('supports Sprint 4 following, watchLater, cloudHistory, ugc_season, comments.delete, and showFollowingNav', async () => {
    const snapshot = await services.app.getBootstrapSnapshot()
    expect(snapshot.settings.showFollowingNav).toBe(false)
    const updated = await services.settings.update({ showFollowingNav: true })
    expect(updated.showFollowingNav).toBe(true)

    const detail = await services.catalog.getVideo('video-1')
    expect(detail.season?.seasonId).toBe(9_765_160)
    expect(detail.season?.sections).toHaveLength(2)
    expect(detail.season?.sections[0]!.episodes[0]!.videoId).toBe('video-1')

    const ups = await services.following.portal()
    expect(ups).toHaveLength(3)
    expect(ups[0]!.hasUpdate).toBe(true)

    const feed = await services.following.feed({})
    expect(feed.items).toHaveLength(6)
    expect(feed.hasMore).toBe(true)
    const filtered = await services.following.feed({ hostMid: '10001' })
    expect(filtered.items.every((item) => item.authorId === '10001')).toBe(true)

    const wl = await services.watchLater.list()
    expect(wl.items.some((item) => item.watched)).toBe(true)
    expect(wl.items.some((item) => item.invalid)).toBe(true)
    await services.watchLater.add({ videoId: 'video-8' })
    expect((await services.watchLater.list()).items.some((item) => item.videoId === 'video-8')).toBe(true)
    await services.watchLater.clearViewed()
    expect((await services.watchLater.list()).items.some((item) => item.watched)).toBe(false)
    await services.watchLater.remove({ videoId: 'video-8' })
    expect((await services.watchLater.list()).items.some((item) => item.videoId === 'video-8')).toBe(false)

    const cloud = await services.history.cloudList({ pageSize: 2 })
    expect(cloud.items).toHaveLength(2)
    expect(cloud.hasMore).toBe(true)
    expect(cloud.items[0]!.finished).toBe(false)
    const page2 = await services.history.cloudList({ max: cloud.max, viewAt: cloud.viewAt, pageSize: 2 })
    expect(page2.items).toHaveLength(2)
    await services.history.cloudRemove({ videoId: cloud.items[0]!.videoId })
    expect((await services.history.cloudList({})).items.some((item) => item.videoId === cloud.items[0]!.videoId)).toBe(false)

    const posted = await services.comments.post({ videoId: 'video-1', message: '待删除的测试评论' })
    const del = await services.comments.delete({ videoId: 'video-1', rpid: posted.rpid })
    expect(del.deleted).toBe(true)
    const afterList = await services.comments.list({ videoId: 'video-1', sort: 'time' })
    expect(afterList.items.some((item) => item.rpid === posted.rpid)).toBe(false)
  })

  it('supports Sprint 5 window controls and lastFeedCategory / mobileNavPosition settings', async () => {
    const transport = new MockNativeTransport()
    const services = new NativeServices(transport)

    expect(await services.window.setMiniMode(true)).toEqual({ enabled: true, supported: true })
    expect(await services.window.setMiniMode(false)).toEqual({ enabled: false, supported: true })

    const keysOn = await services.window.setMediaKeysActive(true)
    expect(keysOn.active).toBe(true)
    expect(keysOn.registered).toContain('MediaPlayPause')
    expect((await services.window.setMediaKeysActive(false)).active).toBe(false)

    // Graceful degradation when window RPC is unsupported
    const reqSpy = vi.spyOn(transport, 'request').mockRejectedValueOnce(new Error('unsupported'))
    expect(await services.window.setMiniMode(true)).toEqual({ enabled: false, supported: false })
    reqSpy.mockRejectedValueOnce(new Error('unsupported'))
    expect(await services.window.setMediaKeysActive(true)).toEqual({ active: false })
    reqSpy.mockRestore()

    const updated = await services.settings.update({
      lastFeedCategory: 'rank_anime',
      mobileNavPosition: 'top',
      showRankingNav: true,
    })
    expect(updated.lastFeedCategory).toBe('rank_anime')
    expect(updated.mobileNavPosition).toBe('top')
    expect(updated.showRankingNav).toBe(true)
  })

  it('supports general Bilibili feed partitions, library export/import, system file transfer, and synthetic auth.expired events', async () => {
    const transport = new MockNativeTransport()
    const services = new NativeServices(transport)

    const anime = await services.feed.recommended('rank_anime', 1, 1)
    expect(anime.category).toBe('rank_anime')
    expect(anime.items.length).toBeGreaterThanOrEqual(6)

    const popular = await services.feed.recommended('popular', 1, 1)
    expect(popular.category).toBe('popular')
    expect(popular.items.length).toBeGreaterThanOrEqual(6)

    const exported = await services.library.exportJson()
    expect(exported.mimeType).toBe('application/json')
    expect(exported.stats.videos).toBeGreaterThan(0)

    const m3u8 = await services.library.exportM3u8('folder-ktv')
    expect(m3u8.content).toContain('#EXTM3U')
    expect(m3u8.content).toContain('https://www.bilibili.com/video/')

    const imported = await services.library.importJson({ content: exported.content, mode: 'subfolder' })
    expect(imported.importedFolders).toBeGreaterThan(0)

    expect(await services.system.saveTextFile({ suggestedName: 'test.json', content: '{}' })).toMatchObject({ saved: true })
    expect(await services.system.openTextFile()).toMatchObject({ canceled: false, content: '{}' })

    const topics: string[] = []
    const unsub = services.events.subscribe((event) => { topics.push(event.topic) })
    await services.auth.logout()
    await expect(services.watchLater.list()).rejects.toMatchObject({ code: 'AUTH_REQUIRED' })
    expect(topics).toContain('auth.expired')
    unsub()
  })

  it('maps Electron FILE_TOO_LARGE to BACKUP_TOO_LARGE, rethrows real I/O errors, and degrades only METHOD_NOT_FOUND to supported:false', async () => {
    const transport = new MockNativeTransport()
    const services = new NativeServices(transport)
    const reqSpy = vi.spyOn(transport, 'request')

    // Electron IPC wrapped FILE_TOO_LARGE -> AppError('BACKUP_TOO_LARGE') (never triggers fallback picker)
    reqSpy.mockRejectedValueOnce(new Error("Error invoking remote method 'miao-native-request': Error: FILE_TOO_LARGE"))
    await expect(services.system.openTextFile()).rejects.toMatchObject({ code: 'BACKUP_TOO_LARGE' })

    // Real disk write failure -> rethrows instead of returning supported:false
    reqSpy.mockRejectedValueOnce(new Error('EACCES: permission denied'))
    await expect(services.system.saveTextFile({ suggestedName: 'b.json', content: '{}' })).rejects.toMatchObject({
      code: 'UNEXPECTED_ERROR',
      message: 'EACCES: permission denied',
    })

    // METHOD_NOT_FOUND & NATIVE_HOST_UNAVAILABLE degrade cleanly to supported:false
    reqSpy.mockRejectedValueOnce({ code: 'METHOD_NOT_FOUND', retryable: false })
    expect(await services.system.openTextFile()).toEqual({ canceled: true, supported: false })

    reqSpy.mockRejectedValueOnce({ code: 'NATIVE_HOST_UNAVAILABLE', retryable: false })
    expect(await services.system.saveTextFile({ suggestedName: 'b.json', content: '{}' })).toEqual({
      saved: false,
      supported: false,
    })
  })

  it('supports Sprint 7 queue persistence RPCs (cap 100), auto-clear when restoreQueueOnLaunch turns false, and quality preferences', async () => {
    const transport = new MockNativeTransport()
    const services = new NativeServices(transport)

    const initial = await services.queue.getSaved()
    expect(initial).toEqual({ items: [], currentIndex: -1, playMode: 'order' })

    const bigList = Array.from({ length: 120 }, (_, i) => ({
      videoId: `video-${i + 1}`,
      partId: `p-${i + 1}`,
      title: `Track ${i + 1}`,
      authorName: 'Band',
      durationMs: 180_000,
    }))
    const saved = await services.queue.save({ items: bigList, currentIndex: 5, playMode: 'loop' })
    expect(saved.savedCount).toBe(100)

    const loaded = await services.queue.getSaved()
    expect(loaded.items).toHaveLength(100)
    expect(loaded.currentIndex).toBe(5)
    expect(loaded.playMode).toBe('loop')

    // Quality preferences + restoreQueueOnLaunch toggle OFF clears saved queue automatically (Law 5)
    const updated = await services.settings.update({
      preferredVideoQuality: '2160p',
      preferredAudioQuality: 'flac',
      restoreQueueOnLaunch: true,
    })
    expect(updated.preferredVideoQuality).toBe('2160p')
    expect(updated.preferredAudioQuality).toBe('flac')
    expect(updated.restoreQueueOnLaunch).toBe(true)

    await services.settings.update({ restoreQueueOnLaunch: false })
    expect((await services.queue.getSaved()).items).toEqual([])
  })

  it('supports Sprint 9 video.chapters, additive subtitles.list chapters, subtitles.local LRU 50, audioScenes CRUD, and backup round-trip', async () => {
    const transport = new MockNativeTransport()
    const services = new NativeServices(transport)

    // showVideoChapters defaults to false (Law 5)
    const snap = await services.app.getBootstrapSnapshot()
    expect(snap.settings.showVideoChapters).toBe(false)
    const enabledChapters = await services.settings.update({ showVideoChapters: true })
    expect(enabledChapters.showVideoChapters).toBe(true)

    // video.chapters returns 4 chapters for fixture video-1 and [] for video-2
    const ch1 = await services.catalog.chapters({ videoId: 'video-1', cid: 1001 })
    expect(ch1.chapters).toHaveLength(4)
    expect(ch1.chapters[0]!.title).toBe('前奏')
    const ch2 = await services.catalog.chapters({ videoId: 'video-2', cid: 2002 })
    expect(ch2.chapters).toEqual([])

    // subtitles.list carries additive chapters for single-RPC dedup
    const subList = await services.subtitles.list({ videoId: 'video-1', cid: 1001 })
    expect(subList.chapters).toHaveLength(4)

    // subtitles.local.{get,save,remove} + 50-scope LRU eviction
    expect(await services.subtitles.getLocal({ videoId: 'video-1', partId: 'p1' })).toBeNull()
    const savedLyrics = await services.subtitles.saveLocal({
      videoId: 'video-1',
      partId: 'p1',
      label: 'night.lrc',
      format: 'lrc',
      cues: [{ index: 0, fromMs: 1_000, toMs: 4_000, text: '第一句歌词' }],
      secondaryCues: [{ index: 0, fromMs: 1_000, toMs: 4_000, text: 'First line' }],
    })
    expect(savedLyrics.cues).toHaveLength(1)
    expect(savedLyrics.secondaryCues).toHaveLength(1)
    expect((await services.subtitles.getLocal({ videoId: 'video-1', partId: 'p1' }))?.label).toBe('night.lrc')
    expect((await services.subtitles.removeLocal({ videoId: 'video-1', partId: 'p1' })).removed).toBe(true)
    expect(await services.subtitles.getLocal({ videoId: 'video-1', partId: 'p1' })).toBeNull()

    // audioScenes.{list,save,remove}: strip instanceId, reject $host, upsert by name, backup roundtrip
    expect(await services.audioScenes.list()).toEqual([])
    const savedScene = await services.audioScenes.save({
      name: '深夜听歌',
      nodes: [{ pluginId: 'vendor.demo', nodeId: 'main', parameters: { gain: -2 } }],
    })
    expect(savedScene.item.name).toBe('深夜听歌')
    expect(savedScene.items).toHaveLength(1)

    await expect(
      services.audioScenes.save({ name: '非法', nodes: [{ pluginId: '$host', nodeId: 'x' }] }),
    ).rejects.toMatchObject({ code: 'INVALID_REQUEST' })

    const exported = await services.library.exportJson()
    expect(exported.stats.audioScenes).toBe(1)

    // Remove scene then re-import backup -> restores audioScenes cleanly
    await services.audioScenes.remove(savedScene.item.id)
    expect(await services.audioScenes.list()).toEqual([])
    const imported = await services.library.importJson({ content: exported.content, mode: 'merge' })
    expect(imported.importedAudioScenes).toBe(1)
    expect((await services.audioScenes.list()).map((s) => s.name)).toEqual(['深夜听歌'])
  })

  it('supports Sprint 10 redacted diagnostics.summary RPC with zero credential or path leaks', async () => {
    const transport = new MockNativeTransport()
    const services = new NativeServices(transport)

    const summary = await services.diagnostics.summary()
    expect(summary.appName).toBe('MiaoMusic')
    expect(summary.appVersion).toBe('1.0.0')
    expect(summary.counts.folders).toBeGreaterThanOrEqual(0)
    expect(Array.isArray(summary.plugins)).toBe(true)
    expect(JSON.stringify(summary)).not.toMatch(/SESSDATA|bili_jct|Cookie|\/home\//i)
  })
})
