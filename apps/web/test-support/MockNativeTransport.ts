import type {
  AudioMode,
  BootstrapSnapshotDto,
  FavoriteNodeDto,
  HybridErrorDto,
  HybridEventDto,
  ModelDto,
  NativeMethod,
  NativeMethodMap,
  PlayerSessionDto,
  RequestOf,
  ResponseOf,
  SearchPageDto,
  SettingsDto,
  TaskDto,
  VideoDetailDto,
  VideoSummaryDto,
} from '@contracts/generated/hybrid'
import type { NativeEventListener, NativeTransport } from '@/hybrid/NativeTransport'

interface MockNativeOptions {
  jobTickMs?: number
  platform?: 'browser' | 'desktop' | 'mobile'
}

const VIDEO_FIXTURES: VideoSummaryDto[] = Array.from({ length: 12 }, (_, index) => ({
  id: `video-${index + 1}`,
  bvid: `BV1MOCK${String(index + 1).padStart(3, '0')}`,
  title: ['晴天 · 现场版', '一路向北 · Live', '夜曲 · 乐队现场', '最长的电影', '花海 · 音乐节版', '搁浅 · 纯享现场'][index % 6],
  creator: ['音乐现场', '城市留声机', '深夜放映室'][index % 3],
  durationMs: 240_000 + index * 3_000,
  playCount: 1_257_000 - index * 61_000,
  coverResourceId: `mock-cover-${index + 1}`,
  tone: ['blue', 'pink', 'yellow', 'cyan', 'violet', 'orange'][index % 6],
}))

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

export class MockNativeTransport implements NativeTransport {
  readonly #listeners = new Set<NativeEventListener>()
  readonly #jobTickMs: number
  #sequence = 0
  #revision = 1
  #folderSequence = 0
  #snapshot: BootstrapSnapshotDto

  constructor(options: MockNativeOptions = {}) {
    this.#jobTickMs = options.jobTickMs ?? 80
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
      models: [
        { id: 'uvr-karaoke-fast', name: 'UVR Karaoke Fast', version: '94440723', sizeBytes: 29_704_436, status: 'available', progressPermille: 0, active: false },
        { id: 'uvr-karaoke-v2', name: 'UVR Karaoke 2', version: '94440723', sizeBytes: 52_786_726, status: 'available', progressPermille: 0, active: false },
        { id: 'uvr-inst-hq3', name: 'UVR Instrumental HQ 3', version: '94440723', sizeBytes: 66_759_214, status: 'available', progressPermille: 0, active: false },
      ],
      settings: { wifiOnly: true, resumePlayback: true, autoProfile: true, followSystem: true },
      tasks: [],
      player: null,
      revision: '1',
      storage: { mediaCacheBytes: 210_000_000, separationBytes: 176_000_000, modelBytes: 0, totalBytes: 386_000_000 },
      inferenceRuntime: { deviceKind: 'gpu', provider: 'WebGPU (Vulkan)', accelerated: true },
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
        return { selectedProtocolVersion: 1, platform: this.#snapshot.platform, capabilities: ['auth', 'search', 'favorites', 'player', 'separation', 'models', 'settings'] } as NativeMethodMap[M]['response']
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
      case 'player.createSession':
        return this.#createPlayer(payload as NativeMethodMap['player.createSession']['request']) as NativeMethodMap[M]['response']
      case 'player.updatePlaybackState':
        return this.#updatePlayer(payload as NativeMethodMap['player.updatePlaybackState']['request']) as NativeMethodMap[M]['response']
      case 'player.changeQuality':
        return this.#updatePlayer({ quality: (payload as NativeMethodMap['player.changeQuality']['request']).quality }) as NativeMethodMap[M]['response']
      case 'player.setAudioMode':
        return this.#updatePlayer({ audioMode: (payload as NativeMethodMap['player.setAudioMode']['request']).audioMode }) as NativeMethodMap[M]['response']
      case 'model.install':
        return this.#startModelJob((payload as NativeMethodMap['model.install']['request']).modelId) as NativeMethodMap[M]['response']
      case 'model.remove':
        return this.#removeModel((payload as NativeMethodMap['model.remove']['request']).modelId) as NativeMethodMap[M]['response']
      case 'separation.start':
        return this.#startSeparationJob((payload as NativeMethodMap['separation.start']['request']).videoId) as NativeMethodMap[M]['response']
      case 'separation.cancel':
        return this.#cancelJob((payload as NativeMethodMap['separation.cancel']['request']).taskId) as NativeMethodMap[M]['response']
      case 'settings.update':
        this.#snapshot.settings = { ...this.#snapshot.settings, ...(payload as Partial<SettingsDto>) }
        this.#bump('settings.changed', this.#snapshot.settings)
        return this.#snapshot.settings as NativeMethodMap[M]['response']
      case 'cache.clear':
        this.#snapshot.storage.mediaCacheBytes = 0
        this.#snapshot.storage.separationBytes = 0
        this.#snapshot.storage.totalBytes = this.#snapshot.storage.modelBytes
        this.#bump('cache.statsChanged', { usedBytes: 0 })
        return { clearedBytes: 386_000_000 } as NativeMethodMap[M]['response']
      default:
        throw hybridError('METHOD_NOT_FOUND', 'validation', false)
    }
  }

  #search(payload: NativeMethodMap['search.videos']['request']): SearchPageDto {
    const query = payload.query.trim()
    if (!query) throw hybridError('QUERY_REQUIRED', 'validation', false)
    if (query.toLowerCase() === 'error') throw hybridError('SOURCE_TEMPORARY', 'source', true)
    if (query.toLowerCase() === 'empty') return { items: [], nextCursor: '', total: 0 }
    const page = payload.cursor === 'page-2' ? 1 : 0
    const items = VIDEO_FIXTURES.slice(page * 6, page * 6 + 6)
    return { items, nextCursor: page === 0 ? 'page-2' : '', total: VIDEO_FIXTURES.length }
  }

  #videoDetail(videoId: string): VideoDetailDto {
    const video = VIDEO_FIXTURES.find((item) => item.id === videoId)
    if (!video) throw hybridError('VIDEO_NOT_FOUND', 'source', false)
    return {
      ...video,
      description: '一段适合跟唱的高质量现场版本。选择分 P 后即可播放，也可以加入本地收藏。',
      parts: Array.from({ length: 4 }, (_, index) => ({ id: `${video.id}-part-${index + 1}`, title: ['完整现场版', '舞台近景机位', '乐队纯享版', '返场特别版'][index], durationMs: video.durationMs + index * 7_000 })),
    }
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

  #createPlayer(payload: NativeMethodMap['player.createSession']['request']): PlayerSessionDto {
    const detail = this.#videoDetail(payload.videoId)
    this.#snapshot.player = {
      id: `player-${detail.id}`,
      videoId: detail.id,
      partId: payload.partId || detail.parts[0].id,
      title: detail.title,
      creator: detail.creator,
      durationMs: detail.durationMs,
      positionMs: 0,
      playing: true,
      quality: 80,
      audioMode: 'original',
      mediaUrl: 'data:audio/wav;base64,UklGRiwAAABXQVZFZm10IBAAAAABAAEAQB8AAEAfAAABAAgAZGF0YQgAAAAAAAAAAAAAAA==',
      videoUrl: 'data:video/mp4;base64,',
      audioUrl: '',
    }
    this.#bump('player.sessionChanged', this.#snapshot.player)
    return this.#snapshot.player
  }

  #updatePlayer(patch: Partial<Pick<PlayerSessionDto, 'positionMs' | 'playing' | 'quality' | 'audioMode'>>): PlayerSessionDto {
    if (!this.#snapshot.player) throw hybridError('PLAYER_NOT_READY', 'media', true)
    this.#snapshot.player = { ...this.#snapshot.player, ...patch }
    if (patch.audioMode) this.#snapshot.player.audioUrl = patch.audioMode === 'original' ? '' : this.#snapshot.player.mediaUrl
    this.#bump('player.sessionChanged', this.#snapshot.player)
    return this.#snapshot.player
  }

  #startModelJob(modelId: string): { taskId: string } {
    const model = this.#snapshot.models.find((item) => item.id === modelId)
    if (!model) throw hybridError('MODEL_NOT_FOUND', 'model', false)
    model.status = 'installing'
    model.progressPermille = 0
    return this.#runJob('model', model)
  }

  #startSeparationJob(videoId: string): { taskId: string } {
    this.#videoDetail(videoId)
    return this.#runJob('separation')
  }

  #runJob(kind: 'model' | 'separation', model?: ModelDto): { taskId: string } {
    const taskId = `${kind}-task-${this.#snapshot.tasks.length + 1}`
    const task: TaskDto = { id: taskId, kind, status: 'running', progressPermille: 0, phase: 'downloading', playable: false }
    this.#snapshot.tasks.push(task)
    const timer = globalThis.setInterval(() => {
      const current = this.#snapshot.tasks.find((item) => item.id === taskId)
      if (!current || current.status !== 'running') {
        globalThis.clearInterval(timer)
        return
      }
      current.progressPermille = Math.min(1000, current.progressPermille + 250)
      current.phase = current.progressPermille < 500 ? 'downloading' : 'separating'
      if (kind === 'separation' && current.progressPermille >= 500) current.playable = true
      if (model) model.progressPermille = current.progressPermille
      this.#bump(`${kind}.progressChanged`, current)
      if (current.progressPermille === 1000) {
        current.status = 'completed'
        current.phase = 'ready'
        current.playable = kind === 'separation'
        if (model) {
          for (const candidate of this.#snapshot.models) {
            candidate.status = candidate.id === model.id ? 'installed' : 'available'
            candidate.progressPermille = candidate.id === model.id ? 1000 : 0
            candidate.active = candidate.id === model.id
          }
          this.#snapshot.storage.modelBytes = model.sizeBytes
          this.#snapshot.storage.totalBytes = this.#snapshot.storage.mediaCacheBytes + this.#snapshot.storage.separationBytes + model.sizeBytes
        }
        globalThis.clearInterval(timer)
      }
    }, this.#jobTickMs)
    return { taskId }
  }

  #cancelJob(taskId: string): { cancelled: boolean } {
    const task = this.#snapshot.tasks.find((item) => item.id === taskId)
    if (!task) throw hybridError('TASK_NOT_FOUND', 'resource', false)
    task.status = 'cancelled'
    task.phase = 'cancelled'
    this.#bump(`${task.kind}.progressChanged`, task)
    return { cancelled: true }
  }

  #removeModel(modelId: string): { removed: boolean } {
    const model = this.#snapshot.models.find((item) => item.id === modelId)
    if (!model) throw hybridError('MODEL_NOT_FOUND', 'model', false)
    model.status = 'available'
    model.progressPermille = 0
    model.active = false
    this.#bump('model.progressChanged', model)
    return { removed: true }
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
export type MockAudioMode = AudioMode
