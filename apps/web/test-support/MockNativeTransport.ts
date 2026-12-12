import type { FavoriteNodeDto, HybridErrorDto, HybridEventDto } from '@contracts/generated/hybrid'
import type {
  CommentItemDto,
  CoreSnapshotDto,
  DanmakuItemDto,
  HotSearchItemDto,
  NativeMethod,
  NativeMethodMap,
  RequestOf,
  ResponseOf,
  SettingsPatchDto,
  SpaceProfileDto,
  StorageUsageDto,
  VideoDetailDto,
  VideoRelationDto,
  VideoStatsDto,
  VideoSummaryDto,
  WatchHistoryItemDto,
} from '@contracts/app-methods'
import type { NativeEventListener, NativeTransport } from '@/hybrid/NativeTransport'
import { DEFAULT_AUDIO_EFFECTS } from '@/playback/AudioEffectsChain'
import { DEFAULT_DANMAKU_SETTINGS } from '@/types/danmaku'

interface MockNativeOptions {
  jobTickMs?: number
  platform?: 'browser' | 'desktop' | 'mobile'
}

const CREATORS = [
  { mid: '10001', name: '音乐现场', avatar: 'mock-avatar-1', sign: '专注高品质现场演出与乐队排练录影。', fans: 482_000, likes: 3_210_000 },
  { mid: '10002', name: '城市留声机', avatar: 'mock-avatar-2', sign: '深夜听歌指南，收录华语与独立音乐现场。', fans: 215_000, likes: 1_580_000 },
  { mid: '10003', name: '深夜放映室', avatar: 'mock-avatar-3', sign: '原声配乐、木吉他翻唱与不插电弹唱。', fans: 129_000, likes: 890_000 },
]

const VIDEO_FIXTURES: VideoSummaryDto[] = Array.from({ length: 12 }, (_, index) => {
  const creator = CREATORS[index % CREATORS.length]!
  return {
    id: `video-${index + 1}`,
    bvid: `BV1MOCK${String(index + 1).padStart(3, '0')}`,
    aid: 100_001 + index,
    title: ['晴天 · 现场版', '一路向北 · Live', '夜曲 · 乐队现场', '最长的电影', '花海 · 音乐节版', '搁浅 · 纯享现场'][index % 6]!,
    creator: creator.name,
    authorId: creator.mid,
    authorAvatar: creator.avatar,
    durationMs: 240_000 + index * 3_000,
    playCount: 1_257_000 - index * 61_000,
    danmakuCount: 4_800 - index * 210,
    pubdate: 1_710_000_000 - index * 86_400,
    rcmdReason: index % 3 === 0 ? '百万播放现场' : index % 3 === 1 ? '音乐区热门' : null,
    coverResourceId: `mock-cover-${index + 1}`,
    tone: ['blue', 'pink', 'yellow', 'cyan', 'violet', 'orange'][index % 6]!,
  }
})

const HOT_SEARCH_FIXTURES: HotSearchItemDto[] = [
  { keyword: '周杰伦 现场', showName: '周杰伦 现场', iconResourceId: null, position: 1 },
  { keyword: '华语乐队 Live', showName: '华语乐队 Live', iconResourceId: null, position: 2 },
  { keyword: '不插电 翻唱', showName: '不插电 翻唱', iconResourceId: null, position: 3 },
  { keyword: '木吉他指弹', showName: '木吉他指弹', iconResourceId: null, position: 4 },
  { keyword: '钢琴独奏', showName: '钢琴独奏', iconResourceId: null, position: 5 },
  { keyword: '经典粤语', showName: '经典粤语', iconResourceId: null, position: 6 },
]

function clone<T>(value: T): T {
  return structuredClone(value)
}

function hybridError(code: string, category: HybridErrorDto['category'], retryable: boolean): HybridErrorDto {
  return { code, category, retryable, traceId: `mock-trace-${code.toLowerCase()}` }
}

function findNode(root: FavoriteNodeDto, nodeId: string): FavoriteNodeDto | undefined {
  if (root.id === nodeId) return root
  for (const child of root.children) {
    const found = findNode(child, nodeId)
    if (found) return found
  }
  return undefined
}

function removeNode(root: FavoriteNodeDto, nodeId: string): boolean {
  const index = root.children.findIndex((node) => node.id === nodeId)
  if (index >= 0) {
    root.children.splice(index, 1)
    return true
  }
  return root.children.some((node) => removeNode(node, nodeId))
}

function defaultCommentsForAid(aid: number): CommentItemDto[] {
  const baseRpid = aid * 100
  const reply1: CommentItemDto = {
    rpid: baseRpid + 11,
    root: baseRpid + 1,
    parent: baseRpid + 1,
    memberMid: '20002',
    memberName: '吉他手阿哲',
    memberAvatar: 'mock-avatar-2',
    memberLevel: 5,
    isUp: false,
    isPinned: false,
    message: '回复 @乐迷小安：01:23 那段前奏真的太稳了！',
    emotes: [],
    pictures: [],
    likeCount: 18,
    liked: false,
    replyCount: 0,
    ctime: 1_710_002_000,
    location: 'IP属地：上海',
    repliesPreview: [],
  }
  return [
    {
      rpid: baseRpid + 1,
      root: 0,
      parent: 0,
      memberMid: '10001',
      memberName: '音乐现场',
      memberAvatar: 'mock-avatar-1',
      memberLevel: 6,
      isUp: true,
      isPinned: true,
      message: '感谢大家收看现场版，空降：01:23 副歌高能 [doge]',
      emotes: [{ text: '[doge]', url: 'data:image/svg+xml,%3Csvg xmlns="http://www.w3.org/2000/svg" width="16" height="16"/%3E' }],
      pictures: [],
      likeCount: 320,
      liked: false,
      replyCount: 1,
      ctime: 1_710_001_000,
      location: 'IP属地：北京',
      repliesPreview: [reply1],
    },
    {
      rpid: baseRpid + 2,
      root: 0,
      parent: 0,
      memberMid: '20001',
      memberName: '乐迷小安',
      memberAvatar: 'mock-avatar-3',
      memberLevel: 4,
      isUp: false,
      isPinned: false,
      message: '02:05 乐队合奏进来的瞬间起鸡皮疙瘩了',
      emotes: [],
      pictures: [],
      likeCount: 128,
      liked: false,
      replyCount: 0,
      ctime: 1_710_003_000,
      location: 'IP属地：广东',
      repliesPreview: [],
    },
    {
      rpid: baseRpid + 3,
      root: 0,
      parent: 0,
      memberMid: '20003',
      memberName: '深夜循环机',
      memberAvatar: 'mock-avatar-1',
      memberLevel: 5,
      isUp: false,
      isPinned: false,
      message: '开了人声分离跟唱体验绝佳，循环了一晚上',
      emotes: [],
      pictures: [],
      likeCount: 64,
      liked: false,
      replyCount: 0,
      ctime: 1_710_004_000,
      location: 'IP属地：浙江',
      repliesPreview: [],
    },
  ]
}

export class MockNativeTransport implements NativeTransport {
  readonly #listeners = new Set<NativeEventListener>()
  #sequence = 0
  #revision = 1
  #folderSequence = 0
  #commentSequence = 9_000_000
  #snapshot: CoreSnapshotDto & { storage: StorageUsageDto }
  readonly #relations = new Map<string, VideoRelationDto>()
  readonly #stats = new Map<string, VideoStatsDto>()
  readonly #followingMids = new Set<string>()
  readonly #comments = new Map<number, CommentItemDto[]>()
  #searchHistory: string[] = ['晴天 现场', '乐队纯享']
  #watchHistory: WatchHistoryItemDto[] = [
    {
      videoId: VIDEO_FIXTURES[0]!.id,
      partId: `${VIDEO_FIXTURES[0]!.id}-part-1`,
      title: VIDEO_FIXTURES[0]!.title,
      authorName: VIDEO_FIXTURES[0]!.creator,
      authorId: VIDEO_FIXTURES[0]!.authorId ?? null,
      coverResourceId: VIDEO_FIXTURES[0]!.coverResourceId,
      durationMs: VIDEO_FIXTURES[0]!.durationMs,
      positionMs: 42_000,
      watchedAt: 1_710_100_000,
    },
  ]

  constructor(options: MockNativeOptions = {}) {
    this.#snapshot = {
      platform: options.platform ?? 'browser',
      auth: {
        status: 'authenticated',
        user: { id: 'user-1', name: '喵春', avatarResourceId: 'mock-avatar-1' },
      },
      favorites: {
        id: 'root',
        name: '本地收藏',
        videoIds: [],
        children: [
          { id: 'folder-ktv', name: 'KTV 必点', videoIds: ['video-1', 'video-3'], children: [] },
          { id: 'folder-live', name: 'Live 现场', videoIds: ['video-2'], children: [] },
        ],
      },
      favoriteVideos: VIDEO_FIXTURES.slice(0, 3).map((video) => ({
        id: video.id,
        bvid: video.bvid,
        title: video.title,
        creator: video.creator,
        durationMs: video.durationMs,
        coverResourceId: video.coverResourceId,
      })),
      settings: {
        resumePlayback: true,
        followSystem: true,
        themeMode: 'system',
        autoNext: true,
        playMode: 'order',
        danmaku: { ...DEFAULT_DANMAKU_SETTINGS },
        audioEffects: { ...DEFAULT_AUDIO_EFFECTS, bands: [...DEFAULT_AUDIO_EFFECTS.bands] },
      },
      player: null,
      revision: '1',
      storage: { mediaCacheBytes: 210_000_000, totalBytes: 210_000_000 },
    }
  }

  subscribe(listener: NativeEventListener): () => void {
    this.#listeners.add(listener)
    return () => this.#listeners.delete(listener)
  }

  async request<M extends NativeMethod>(method: M, payload: RequestOf<M>): Promise<ResponseOf<M>> {
    await Promise.resolve()
    const response = await this.#dispatch(method, payload as never)
    return clone(response) as ResponseOf<M>
  }

  async #dispatch<M extends NativeMethod>(method: M, payload: NativeMethodMap[M]['request']): Promise<NativeMethodMap[M]['response']> {
    switch (method) {
      case 'system.handshake':
        return { selectedProtocolVersion: 1, platform: this.#snapshot.platform, capabilities: ['auth', 'search', 'favorites', 'native-media-pipeline', 'plugins', 'settings'] } as NativeMethodMap[M]['response']
      case 'app.getCoreSnapshot':
        return this.#snapshot as NativeMethodMap[M]['response']
      case 'storage.getUsage':
        return this.#snapshot.storage as NativeMethodMap[M]['response']
      case 'app.getBootstrapSnapshot':
        return this.#snapshot as NativeMethodMap[M]['response']
      case 'auth.startQrLogin':
        this.#snapshot.auth = { status: 'waiting', user: null }
        this.#bump('auth.stateChanged', this.#snapshot.auth)
        return { qrResourceId: 'data:image/svg+xml,%3Csvg xmlns="http://www.w3.org/2000/svg" width="8" height="8"%3E%3Cpath d="M0 0h8v8H0z"/%3E%3C/svg%3E', expiresAtMs: Date.now() + 180_000 } as NativeMethodMap[M]['response']
      case 'auth.pollQrLogin':
        this.#snapshot.auth = { status: 'authenticated', user: { id: 'user-1', name: '喵春', avatarResourceId: 'mock-avatar-1' } }
        this.#bump('auth.stateChanged', this.#snapshot.auth)
        return this.#snapshot.auth as NativeMethodMap[M]['response']
      case 'auth.logout':
        this.#snapshot.auth = { status: 'anonymous', user: null }
        this.#bump('auth.stateChanged', this.#snapshot.auth)
        return this.#snapshot.auth as NativeMethodMap[M]['response']
      case 'search.videos':
        return this.#search(payload as NativeMethodMap['search.videos']['request']) as NativeMethodMap[M]['response']
      case 'video.getDetail':
        return this.#videoDetail((payload as NativeMethodMap['video.getDetail']['request']).videoId) as NativeMethodMap[M]['response']
      case 'favorite.createFolder':
        return this.#createFolder(payload as NativeMethodMap['favorite.createFolder']['request']) as NativeMethodMap[M]['response']
      case 'favorite.addVideo':
        return this.#toggleFavorite(payload as NativeMethodMap['favorite.addVideo']['request'], true) as NativeMethodMap[M]['response']
      case 'favorite.removeVideo':
        return this.#toggleFavorite(payload as NativeMethodMap['favorite.removeVideo']['request'], false) as NativeMethodMap[M]['response']
      case 'favorite.renameNode':
        return this.#renameFolder(payload as NativeMethodMap['favorite.renameNode']['request']) as NativeMethodMap[M]['response']
      case 'favorite.deleteNode':
        return this.#deleteFolder((payload as NativeMethodMap['favorite.deleteNode']['request']).nodeId) as NativeMethodMap[M]['response']
      case 'settings.update':
        return this.#updateSettings(payload as SettingsPatchDto) as NativeMethodMap[M]['response']
      case 'cache.clear':
        this.#snapshot.storage.mediaCacheBytes = 0
        this.#snapshot.storage.totalBytes = 0
        this.#bump('cache.statsChanged', { usedBytes: 0 })
        return { clearedBytes: 210_000_000 } as NativeMethodMap[M]['response']
      case 'feed.recommended':
        return this.#feedRecommended(payload as NativeMethodMap['feed.recommended']['request']) as NativeMethodMap[M]['response']
      case 'video.related':
        return this.#videoRelated(payload as NativeMethodMap['video.related']['request']) as NativeMethodMap[M]['response']
      case 'video.interact':
        return this.#videoInteract(payload as NativeMethodMap['video.interact']['request']) as NativeMethodMap[M]['response']
      case 'comments.list':
        return this.#commentsList(payload as NativeMethodMap['comments.list']['request']) as NativeMethodMap[M]['response']
      case 'comments.replies':
        return this.#commentsReplies(payload as NativeMethodMap['comments.replies']['request']) as NativeMethodMap[M]['response']
      case 'comments.post':
        return this.#commentsPost(payload as NativeMethodMap['comments.post']['request']) as NativeMethodMap[M]['response']
      case 'comments.like':
        return this.#commentsLike(payload as NativeMethodMap['comments.like']['request']) as NativeMethodMap[M]['response']
      case 'space.profile':
        return this.#spaceProfile(payload as NativeMethodMap['space.profile']['request']) as NativeMethodMap[M]['response']
      case 'space.videos':
        return this.#spaceVideos(payload as NativeMethodMap['space.videos']['request']) as NativeMethodMap[M]['response']
      case 'danmaku.list':
        return this.#danmakuList(payload as NativeMethodMap['danmaku.list']['request']) as NativeMethodMap[M]['response']
      case 'search.hot':
        return { items: HOT_SEARCH_FIXTURES } as NativeMethodMap[M]['response']
      case 'search.suggest':
        return this.#searchSuggest(payload as NativeMethodMap['search.suggest']['request']) as NativeMethodMap[M]['response']
      case 'search.history.list':
        return { items: [...this.#searchHistory] } as NativeMethodMap[M]['response']
      case 'search.history.add':
        return this.#searchHistoryAdd(payload as NativeMethodMap['search.history.add']['request']) as NativeMethodMap[M]['response']
      case 'search.history.remove':
        return this.#searchHistoryRemove(payload as NativeMethodMap['search.history.remove']['request']) as NativeMethodMap[M]['response']
      case 'search.history.clear':
        this.#searchHistory = []
        return { items: [] } as NativeMethodMap[M]['response']
      case 'history.list':
        return { items: [...this.#watchHistory] } as NativeMethodMap[M]['response']
      case 'history.upsert':
        return this.#historyUpsert(payload as NativeMethodMap['history.upsert']['request']) as NativeMethodMap[M]['response']
      case 'history.remove':
        return this.#historyRemove(payload as NativeMethodMap['history.remove']['request']) as NativeMethodMap[M]['response']
      case 'history.clear':
        this.#watchHistory = []
        return { items: [] } as NativeMethodMap[M]['response']
      default:
        throw hybridError('METHOD_NOT_FOUND', 'validation', false)
    }
  }

  #updateSettings(patch: SettingsPatchDto): NativeMethodMap['settings.update']['response'] {
    const next = { ...this.#snapshot.settings }
    if (typeof patch.resumePlayback === 'boolean') next.resumePlayback = patch.resumePlayback
    if (typeof patch.followSystem === 'boolean') next.followSystem = patch.followSystem
    if (patch.themeMode !== undefined && patch.themeMode !== null) {
      next.themeMode = patch.themeMode
      next.followSystem = patch.themeMode === 'system'
    } else if (typeof patch.followSystem === 'boolean') {
      next.themeMode = patch.followSystem ? 'system' : 'light'
    }
    if (typeof patch.autoNext === 'boolean') next.autoNext = patch.autoNext
    if (patch.playMode !== undefined && patch.playMode !== null) next.playMode = patch.playMode
    if (patch.danmaku !== undefined && patch.danmaku !== null) next.danmaku = clone(patch.danmaku)
    if (patch.audioEffects !== undefined && patch.audioEffects !== null) next.audioEffects = clone(patch.audioEffects)
    this.#snapshot.settings = next
    this.#bump('settings.changed', this.#snapshot.settings)
    return this.#snapshot.settings
  }

  #search(payload: NativeMethodMap['search.videos']['request']): NativeMethodMap['search.videos']['response'] {
    const query = payload.query.trim()
    if (!query) throw hybridError('QUERY_REQUIRED', 'validation', false)
    if (query.toLowerCase() === 'error') throw hybridError('SOURCE_TEMPORARY', 'source', true)
    if (query.toLowerCase() === 'empty') return { items: [], nextCursor: '', total: 0 }
    const page = payload.cursor === 'page-2' ? 1 : 0
    const items = VIDEO_FIXTURES.slice(page * 6, page * 6 + 6)
    return { items, nextCursor: page === 0 ? 'page-2' : '', total: VIDEO_FIXTURES.length }
  }

  #findVideo(videoId: string): VideoSummaryDto | undefined {
    return VIDEO_FIXTURES.find((item) => item.id === videoId || item.bvid === videoId)
  }

  #getOrCreateStats(video: VideoSummaryDto): VideoStatsDto {
    let stats = this.#stats.get(video.id)
    if (!stats) {
      stats = {
        view: video.playCount,
        like: Math.round(video.playCount * 0.06),
        coin: Math.round(video.playCount * 0.02),
        favorite: Math.round(video.playCount * 0.03),
        reply: 240,
        danmaku: video.danmakuCount ?? 1200,
        share: 380,
      }
      this.#stats.set(video.id, stats)
    }
    return stats
  }

  #getOrCreateRelation(video: VideoSummaryDto): VideoRelationDto {
    let rel = this.#relations.get(video.id)
    if (!rel) {
      rel = { liked: false, coined: 0, favorited: false, following: video.authorId ? this.#followingMids.has(video.authorId) : false }
      this.#relations.set(video.id, rel)
    } else if (video.authorId) {
      rel.following = this.#followingMids.has(video.authorId)
    }
    return rel
  }

  #videoDetail(videoId: string): VideoDetailDto {
    const video = this.#findVideo(videoId)
    if (!video) throw hybridError('VIDEO_NOT_FOUND', 'source', false)
    return {
      ...video,
      description: '一段适合跟唱的高质量现场版本。选择分 P 后即可播放，也可以加入本地收藏。',
      parts: Array.from({ length: 4 }, (_, index) => ({
        id: `${video.id}-part-${index + 1}`,
        title: ['完整现场版', '舞台近景机位', '乐队纯享版', '返场特别版'][index]!,
        durationMs: video.durationMs + index * 7_000,
      })),
      stats: this.#getOrCreateStats(video),
      relation: this.#getOrCreateRelation(video),
    }
  }

  #feedRecommended(payload: NativeMethodMap['feed.recommended']['request']): NativeMethodMap['feed.recommended']['response'] {
    const category = payload.category ?? 'rcmd'
    const page = Math.max(1, payload.page ?? 1)
    const freshIdx = Math.max(1, payload.freshIdx ?? 1)
    const offsets: Record<string, number> = { rcmd: 0, popular: 2, music: 4, cover: 6, performance: 8, live: 10 }
    const shift = ((offsets[category] ?? 0) + (page - 1) * 6 + (freshIdx - 1) * 2) % VIDEO_FIXTURES.length
    const rotated = [...VIDEO_FIXTURES.slice(shift), ...VIDEO_FIXTURES.slice(0, shift)]
    const items = rotated.slice(0, 6)
    return { category, items, page, freshIdx, hasMore: page < 3 }
  }

  #videoRelated(payload: NativeMethodMap['video.related']['request']): NativeMethodMap['video.related']['response'] {
    const items = VIDEO_FIXTURES.filter((item) => item.id !== payload.videoId && item.bvid !== payload.videoId).slice(0, 6)
    return { videoId: payload.videoId, items }
  }

  #videoInteract(payload: NativeMethodMap['video.interact']['request']): NativeMethodMap['video.interact']['response'] {
    const video = payload.videoId ? this.#findVideo(payload.videoId) : undefined
    const targetMid = payload.targetMid ?? video?.authorId ?? undefined

    if (payload.action === 'follow' || payload.action === 'unfollow') {
      if (!targetMid) throw hybridError('INVALID_PAYLOAD', 'validation', false)
      const following = payload.action === 'follow'
      if (following) this.#followingMids.add(targetMid)
      else this.#followingMids.delete(targetMid)
      if (video) this.#getOrCreateRelation(video).following = following
      return { action: payload.action, liked: null, coined: null, favorited: null, following, message: null }
    }

    if (!video) throw hybridError('VIDEO_NOT_FOUND', 'source', false)
    const rel = this.#getOrCreateRelation(video)
    const stats = this.#getOrCreateStats(video)

    if (payload.action === 'like') {
      if (!rel.liked) stats.like += 1
      rel.liked = true
      return { action: 'like', liked: true, coined: rel.coined, favorited: rel.favorited, following: rel.following, message: null }
    }
    if (payload.action === 'unlike') {
      if (rel.liked) stats.like = Math.max(0, stats.like - 1)
      rel.liked = false
      return { action: 'unlike', liked: false, coined: rel.coined, favorited: rel.favorited, following: rel.following, message: null }
    }
    if (payload.action === 'coin') {
      const count = Math.min(2, Math.max(1, payload.multiply ?? 1))
      const added = Math.max(0, Math.min(2 - rel.coined, count))
      rel.coined += added
      stats.coin += added
      if (payload.selectLike && !rel.liked) {
        rel.liked = true
        stats.like += 1
      }
      return { action: 'coin', liked: rel.liked, coined: rel.coined, favorited: rel.favorited, following: rel.following, message: null }
    }
    if (payload.action === 'triple') {
      if (!rel.liked) { rel.liked = true; stats.like += 1 }
      if (rel.coined < 2) { stats.coin += 2 - rel.coined; rel.coined = 2 }
      if (!rel.favorited) { rel.favorited = true; stats.favorite += 1 }
      return { action: 'triple', liked: true, coined: rel.coined, favorited: true, following: rel.following, message: null }
    }
    throw hybridError('INVALID_ACTION', 'validation', false)
  }

  #resolveAid(payload: { videoId?: string; aid?: number }): number {
    if (typeof payload.aid === 'number' && payload.aid > 0) return payload.aid
    if (payload.videoId) {
      const video = this.#findVideo(payload.videoId)
      if (video?.aid) return video.aid
    }
    return 100_001
  }

  #ensureComments(aid: number): CommentItemDto[] {
    let list = this.#comments.get(aid)
    if (!list) {
      list = defaultCommentsForAid(aid)
      this.#comments.set(aid, list)
    }
    return list
  }

  #commentsList(payload: NativeMethodMap['comments.list']['request']): NativeMethodMap['comments.list']['response'] {
    const aid = this.#resolveAid(payload)
    const all = this.#ensureComments(aid)
    const pinned = all.find((item) => item.isPinned) ?? null
    const normal = all.filter((item) => !item.isPinned)
    const sorted = [...normal].sort((a, b) => (payload.sort === 'time' ? b.ctime - a.ctime : b.likeCount - a.likeCount))
    const offset = Math.max(0, payload.next ?? 0)
    const pageSize = 2
    const slice = sorted.slice(offset, offset + pageSize)
    const next = offset + slice.length
    const isEnd = next >= sorted.length
    return {
      aid,
      total: all.length,
      next,
      nextOffset: isEnd ? null : String(next),
      isEnd,
      pinned: offset === 0 ? pinned : null,
      items: slice,
    }
  }

  #commentsReplies(payload: NativeMethodMap['comments.replies']['request']): NativeMethodMap['comments.replies']['response'] {
    const aid = this.#resolveAid(payload)
    const all = this.#ensureComments(aid)
    const root = all.find((item) => item.rpid === payload.root) ?? null
    const page = Math.max(1, payload.page ?? 1)
    const pageSize = Math.max(1, payload.pageSize ?? 10)
    const replies = root?.repliesPreview ?? []
    const start = (page - 1) * pageSize
    const items = replies.slice(start, start + pageSize)
    return {
      aid,
      root,
      items,
      page,
      pageSize,
      total: replies.length,
      hasMore: start + items.length < replies.length,
    }
  }

  #commentsPost(payload: NativeMethodMap['comments.post']['request']): NativeMethodMap['comments.post']['response'] {
    const message = payload.message.trim()
    if (!message) throw hybridError('COMMENT_EMPTY', 'validation', false)
    const aid = this.#resolveAid(payload)
    const all = this.#ensureComments(aid)
    const root = payload.root ?? 0
    const parent = payload.parent ?? root
    const user = this.#snapshot.auth.user
    const comment: CommentItemDto = {
      rpid: ++this.#commentSequence,
      root,
      parent,
      memberMid: user?.id ?? 'user-1',
      memberName: user?.name ?? '喵春',
      memberAvatar: user?.avatarResourceId ?? 'mock-avatar-1',
      memberLevel: 5,
      isUp: false,
      isPinned: false,
      message,
      emotes: [],
      pictures: [],
      likeCount: 0,
      liked: false,
      replyCount: 0,
      ctime: Math.floor(Date.now() / 1000),
      location: 'IP属地：本地',
      repliesPreview: [],
    }
    if (root > 0) {
      const target = all.find((item) => item.rpid === root)
      if (target) {
        target.repliesPreview.push(comment)
        target.replyCount += 1
      }
    } else {
      all.unshift(comment)
    }
    return { comment }
  }

  #commentsLike(payload: NativeMethodMap['comments.like']['request']): NativeMethodMap['comments.like']['response'] {
    const aid = this.#resolveAid(payload)
    const all = this.#ensureComments(aid)
    const update = (item: CommentItemDto): boolean => {
      if (item.rpid === payload.rpid) {
        if (item.liked !== payload.liked) {
          item.liked = payload.liked
          item.likeCount = Math.max(0, item.likeCount + (payload.liked ? 1 : -1))
        }
        return true
      }
      return item.repliesPreview.some(update)
    }
    all.some(update)
    return { rpid: payload.rpid, liked: payload.liked }
  }

  #spaceProfile(payload: NativeMethodMap['space.profile']['request']): SpaceProfileDto {
    const creator = CREATORS.find((item) => item.mid === payload.mid)
    if (!creator) throw hybridError('SPACE_NOT_FOUND', 'source', false)
    const archiveCount = VIDEO_FIXTURES.filter((video) => video.authorId === creator.mid).length
    return {
      mid: creator.mid,
      name: creator.name,
      avatarResourceId: creator.avatar,
      sign: creator.sign,
      level: 6,
      fans: creator.fans + (this.#followingMids.has(creator.mid) ? 1 : 0),
      followingCount: 42,
      archiveCount,
      likeNum: creator.likes,
      topPhotoResourceId: 'mock-cover-1',
      following: this.#followingMids.has(creator.mid),
    }
  }

  #spaceVideos(payload: NativeMethodMap['space.videos']['request']): NativeMethodMap['space.videos']['response'] {
    const page = Math.max(1, payload.page ?? 1)
    const pageSize = Math.max(1, payload.pageSize ?? 20)
    const keyword = payload.keyword?.trim().toLowerCase() ?? ''
    let list = VIDEO_FIXTURES.filter((video) => video.authorId === payload.mid)
    if (keyword) list = list.filter((video) => video.title.toLowerCase().includes(keyword))
    list = [...list].sort((a, b) => {
      if (payload.order === 'click') return b.playCount - a.playCount
      if (payload.order === 'stow') return (b.danmakuCount ?? 0) - (a.danmakuCount ?? 0)
      return (b.pubdate ?? 0) - (a.pubdate ?? 0)
    })
    const start = (page - 1) * pageSize
    const items = list.slice(start, start + pageSize)
    return {
      mid: payload.mid,
      items,
      page,
      pageSize,
      total: list.length,
      hasMore: start + items.length < list.length,
    }
  }

  #danmakuList(payload: NativeMethodMap['danmaku.list']['request']): NativeMethodMap['danmaku.list']['response'] {
    const raw = payload.cid ?? payload.partId ?? 1001
    const numeric = typeof raw === 'number' ? raw : Number.parseInt(String(raw).replace(/\D+/g, ''), 10) || 1001
    const items: DanmakuItemDto[] = [
      { id: `${numeric}-1`, timeMs: 1_500, mode: 1, fontSize: 25, color: '#ffffff', timestamp: 1_710_000_100, text: '前排听歌打卡' },
      { id: `${numeric}-2`, timeMs: 4_200, mode: 5, fontSize: 25, color: '#ffd966', timestamp: 1_710_000_200, text: '高能预警！' },
      { id: `${numeric}-3`, timeMs: 8_800, mode: 1, fontSize: 25, color: '#ffffff', timestamp: 1_710_000_300, text: '这个现场音质太通透了' },
      { id: `${numeric}-4`, timeMs: 14_000, mode: 4, fontSize: 22, color: '#e6e6e6', timestamp: 1_710_000_400, text: '吉他 solo 封神' },
    ]
    return { cid: numeric, items }
  }

  #searchSuggest(payload: NativeMethodMap['search.suggest']['request']): NativeMethodMap['search.suggest']['response'] {
    const term = payload.term.trim()
    if (!term) return { term: '', items: [] }
    const candidates = [`${term} 现场版`, `${term} Live`, `${term} 翻唱`, `${term} 伴奏`]
    return { term, items: candidates }
  }

  #searchHistoryAdd(payload: NativeMethodMap['search.history.add']['request']): NativeMethodMap['search.history.add']['response'] {
    const keyword = payload.keyword.trim()
    if (keyword) {
      this.#searchHistory = [keyword, ...this.#searchHistory.filter((item) => item !== keyword)].slice(0, 20)
    }
    return { items: [...this.#searchHistory] }
  }

  #searchHistoryRemove(payload: NativeMethodMap['search.history.remove']['request']): NativeMethodMap['search.history.remove']['response'] {
    this.#searchHistory = this.#searchHistory.filter((item) => item !== payload.keyword)
    return { items: [...this.#searchHistory] }
  }

  #historyUpsert(payload: NativeMethodMap['history.upsert']['request']): NativeMethodMap['history.upsert']['response'] {
    const videoId = payload.videoId.trim()
    if (!videoId) throw hybridError('INVALID_PAYLOAD', 'validation', false)
    const fixture = this.#findVideo(videoId)
    const existing = this.#watchHistory.find((entry) => entry.videoId === videoId)
    const item: WatchHistoryItemDto = {
      videoId,
      partId: payload.partId !== undefined ? payload.partId : (existing?.partId ?? null),
      title: payload.title ?? existing?.title ?? fixture?.title ?? videoId,
      authorName: payload.authorName ?? existing?.authorName ?? fixture?.creator ?? '',
      authorId: payload.authorId !== undefined ? payload.authorId : (existing?.authorId ?? fixture?.authorId ?? null),
      coverResourceId: payload.coverResourceId ?? payload.coverUrl ?? existing?.coverResourceId ?? fixture?.coverResourceId ?? '',
      durationMs: payload.durationMs ?? existing?.durationMs ?? fixture?.durationMs ?? 0,
      positionMs: payload.positionMs ?? existing?.positionMs ?? 0,
      watchedAt: payload.watchedAt ?? Math.floor(Date.now() / 1000),
    }
    this.#watchHistory = [item, ...this.#watchHistory.filter((entry) => entry.videoId !== videoId)].slice(0, 100)
    return { item, items: [...this.#watchHistory] }
  }

  #historyRemove(payload: NativeMethodMap['history.remove']['request']): NativeMethodMap['history.remove']['response'] {
    this.#watchHistory = this.#watchHistory.filter((entry) => entry.videoId !== payload.videoId)
    return { items: [...this.#watchHistory] }
  }

  #createFolder(payload: NativeMethodMap['favorite.createFolder']['request']): NativeMethodMap['favorite.createFolder']['response'] {
    const parent = findNode(this.#snapshot.favorites, payload.parentId)
    if (!parent) throw hybridError('FOLDER_NOT_FOUND', 'storage', false)
    const name = payload.name.trim()
    if (!name) throw hybridError('FOLDER_NAME_REQUIRED', 'validation', false)
    const nodeId = `folder-created-${++this.#folderSequence}`
    parent.children.push({ id: nodeId, name, children: [], videoIds: [] })
    return { nodeId, revision: this.#bump('favorite.treeChanged', this.#snapshot.favorites) }
  }

  #toggleFavorite(payload: { folderId: string; videoId: string }, add: boolean): { revision: string } {
    const folder = findNode(this.#snapshot.favorites, payload.folderId)
    if (!folder) throw hybridError('FOLDER_NOT_FOUND', 'storage', false)
    folder.videoIds = add
      ? Array.from(new Set([...folder.videoIds, payload.videoId]))
      : folder.videoIds.filter((id) => id !== payload.videoId)
    if (add && !this.#snapshot.favoriteVideos.some((video) => video.id === payload.videoId)) {
      const source = VIDEO_FIXTURES.find((video) => video.id === payload.videoId)
      if (source) this.#snapshot.favoriteVideos.push({ id: source.id, bvid: source.bvid, title: source.title, creator: source.creator, durationMs: source.durationMs, coverResourceId: source.coverResourceId })
    }
    return { revision: this.#bump('favorite.treeChanged', this.#snapshot.favorites) }
  }

  #renameFolder(payload: NativeMethodMap['favorite.renameNode']['request']): { revision: string } {
    const folder = findNode(this.#snapshot.favorites, payload.nodeId)
    if (!folder) throw hybridError('FOLDER_NOT_FOUND', 'storage', false)
    folder.name = payload.name.trim()
    return { revision: this.#bump('favorite.treeChanged', this.#snapshot.favorites) }
  }

  #deleteFolder(nodeId: string): { revision: string } {
    if (!removeNode(this.#snapshot.favorites, nodeId)) throw hybridError('FOLDER_NOT_FOUND', 'storage', false)
    return { revision: this.#bump('favorite.treeChanged', this.#snapshot.favorites) }
  }

  #bump(topic: string, payload: unknown): string {
    this.#revision += 1
    this.#snapshot.revision = String(this.#revision)
    const event: HybridEventDto = {
      eventId: `mock-event-${this.#revision}`,
      sequence: String(++this.#sequence),
      topic,
      payloadJson: JSON.stringify(clone(payload)),
    }
    for (const listener of this.#listeners) listener(event)
    return this.#snapshot.revision
  }
}

export const mockVideoFixtures = VIDEO_FIXTURES
