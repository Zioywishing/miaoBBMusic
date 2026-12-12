import { WebPipeline } from '@/playback/WebPipeline'
import type { CoreSnapshotDto } from '@contracts/app-methods'
import type { WebPlayerMethods, WebPlayerOpen, ProcessingNodeSelection } from '@contracts/player'
import type {
  BootstrapSnapshotDto,
  FavoriteNodeDto,
  FavoriteVideoDto,
  HybridErrorDto,
  PlayerSessionDto,
  SearchPageDto,
  VideoDetailDto,
  VideoSummaryDto,
} from '@contracts/generated/hybrid'
import type { NativeTransport } from '@/hybrid/NativeTransport'
import {
  AppError,
  type AppEvent,
  type AppSnapshot,
  type AppSettings,
  type AuthState,
  type FavoriteTreeNode,
  type FavoriteVideoModel,
  type PlayerSession,
  type SearchResultModel,
  type VideoCardModel,
  type VideoDetailModel,
} from '@/types/app'

function mapVideo(dto: VideoSummaryDto): VideoCardModel {
  return {
    videoId: dto.id,
    bvid: dto.bvid,
    title: dto.title,
    authorName: dto.creator,
    durationMs: dto.durationMs,
    plays: dto.playCount,
    coverId: dto.coverResourceId,
    tone: dto.tone,
  }
}

function mapDetail(dto: VideoDetailDto): VideoDetailModel {
  return {
    ...mapVideo(dto),
    description: dto.description,
    parts: dto.parts.map((part) => ({ partId: part.id, label: part.title, durationMs: part.durationMs })),
  }
}

function mapSearch(dto: SearchPageDto): SearchResultModel {
  return { videos: dto.items.map(mapVideo), nextCursor: dto.nextCursor, total: dto.total }
}

function mapFavorite(dto: FavoriteNodeDto): FavoriteTreeNode {
  return { nodeId: dto.id, label: dto.name, videoIds: [...dto.videoIds], nodes: dto.children.map(mapFavorite) }
}

function mapFavoriteVideo(dto: FavoriteVideoDto): FavoriteVideoModel {
  return { videoId: dto.id, bvid: dto.bvid, title: dto.title, authorName: dto.creator, durationMs: dto.durationMs, coverId: dto.coverResourceId }
}

function mapPlayer(dto: PlayerSessionDto | null): PlayerSession | null {
  if (!dto) return null
  return {
    sessionId: dto.id,
    videoId: dto.videoId,
    partId: dto.partId,
    title: dto.title,
    authorName: dto.creator,
    durationMs: dto.durationMs,
    positionMs: dto.positionMs,
    playing: dto.playing,
    quality: dto.quality,
  }
}

function mapCore(dto: CoreSnapshotDto) {
  return {
    platform: dto.platform,
    authStatus: dto.auth.status,
    user: mapAuth(dto.auth).user,
    favoriteTree: mapFavorite(dto.favorites),
    favoriteVideos: dto.favoriteVideos.map(mapFavoriteVideo),
    settings: { ...dto.settings },
    player: mapPlayer(dto.player),
    revision: dto.revision,
  }
}
function mapAuth(dto: BootstrapSnapshotDto['auth']): AuthState {
  return {
    status: dto.status,
    user: dto.user ? { userId: dto.user.id, displayName: dto.user.name, avatarId: dto.user.avatarResourceId } : null,
  }
}

async function call<T>(operation: () => Promise<T>): Promise<T> {
  try {
    return await operation()
  } catch (error) {
    const nativeError = error as Partial<HybridErrorDto>
    if (typeof nativeError.code === 'string') throw new AppError(nativeError.code, nativeError.retryable === true, nativeError.message)
    throw new AppError('UNEXPECTED_ERROR', false)
  }
}

export class NativeServices {
  readonly #pipelineFactory: (transport: NativeTransport) => WebPipeline
  #web: WebPipeline | undefined
  get webPipeline() { return this.#web ??= this.#pipelineFactory(this.#transport) }
  #videoReady: Promise<unknown> | undefined
  readonly player = {
    reportOutputFailure: (error: string) => this.webPipeline.request('player.reportOutputFailure', { error }),
    fullscreen: (fullscreen: boolean, restore = false) => this.webPipeline.request('player.fullscreen', { fullscreen, restore }),
    attachVideo: () => this.#videoReady ??= this.webPipeline.request('player.attachVideo', {}).catch(error => { this.#videoReady = undefined; throw error }),
    detachVideo: async () => { this.#videoReady = undefined; return this.webPipeline.request('player.detachVideo', {}) },
    layout: (rect: { x: number; y: number; width: number; height: number; visible: boolean }) => this.webPipeline.request('player.videoLayout', rect),
    open: (request: WebPlayerOpen) => this.webPipeline.request('player.open', request),
    snapshot: () => this.webPipeline.request('player.snapshot', {}),
    play: () => this.webPipeline.request('player.play', {}),
    pause: () => this.webPipeline.request('player.pause', {}),
    stop: () => this.webPipeline.request('player.stop', {}),
    seek: (positionMs: number) => this.webPipeline.request('player.seek', { positionMs }),
    volume: (volume: number) => this.webPipeline.request('player.volume', { volume }),
    rate: (rate: number) => this.webPipeline.request('player.rate', { rate }),
    setGraph: (nodes: ProcessingNodeSelection[], edges: import('@contracts/player').ProcessingGraphEdge[], expectedRevision?: number) => this.webPipeline.request('player.setGraph', { nodes, edges, expectedRevision }),
    setNodes: (nodes: ProcessingNodeSelection[], expectedRevision?: number) => this.webPipeline.request('player.setNodes', { nodes, expectedRevision }),
    graph: (): Promise<WebPlayerMethods['player.getGraph']['response']> => this.webPipeline.request('player.getGraph', {}),
  }
  readonly #transport: NativeTransport
  readonly #listeners = new Set<(event: AppEvent) => void | Promise<void>>()
  #eventSequence = 0

  constructor(transport: NativeTransport, pipelineFactory: (transport: NativeTransport) => WebPipeline = transport => new WebPipeline(transport)) {
    this.#transport = transport
    this.#pipelineFactory = pipelineFactory
    this.#transport.subscribe((event) => {
      void this.#emit({ topic: event.topic, sequence: this.#nextSequence() })
    })
  }

  readonly events = {
    subscribe: (listener: (event: AppEvent) => void | Promise<void>): (() => void) => {
      this.#listeners.add(listener)
      return () => this.#listeners.delete(listener)
    },
  }

  #handshake: Promise<void> | undefined
  private handshake(): Promise<void> {
    return this.#handshake ??= this.#transport.request('system.handshake', {
      webBuildVersion: '0.2.0', protocolMinVersion: 1, protocolMaxVersion: 1,
    }).then(result => {
      if (result.selectedProtocolVersion !== 1) throw { code: 'PROTOCOL_VERSION_MISMATCH', retryable: false }
    }).catch(error => { this.#handshake = undefined; throw error })
  }

  readonly app = {
    getBootstrapSnapshot: (): Promise<AppSnapshot> => call(async () => {
      await this.handshake()
      const dto = await this.#transport.request('app.getBootstrapSnapshot', {}); void this.webPipeline.activate('startup'); return { ...mapCore(dto), storage: dto.storage }
    }),
    getCoreSnapshot: () => call(async () => {
      await this.handshake()
      return mapCore(await this.#transport.request('app.getCoreSnapshot', {}))
    }),
  }
  readonly plugins = {
    call: (id: string, method: string, payload: Record<string, unknown> = {}) => this.webPipeline.pluginCall(id, method, payload),
    addRepository: (owner: string, repository: string) => this.#transport.request('plugins.addRepository', { source: { owner, repository, includePrerelease: false } }),
    checkUpdate: (id: string, force = false) => this.#transport.request('plugins.checkUpdate', { id, force }),
    pinVersion: (plugin: import('@contracts/plugin-methods').InstalledPlugin, version: string | null) => this.#transport.request('plugins.subscribe', { id: plugin.manifest.id, source: { ...plugin.source!, pinnedVersion: version } }),
    downloadUpdate: (id: string) => this.#transport.request('plugins.downloadUpdate', { id }),
    list: () => this.#transport.request('plugins.list', {}),
    importLocal: async () => {
      const { path } = await this.#transport.request('plugins.pickImport', {})
      return path ? this.#transport.request('plugins.import', { path }) : null
    },
    setEnabled: (id: string, enabled: boolean) => this.webPipeline.mutatePlugin('plugins.setEnabled', { id, enabled }),
    activatePending: (id: string) => this.webPipeline.mutatePlugin('plugins.activatePending', { id }),
    panel: (id: string) => this.#transport.request('plugins.panel', { id }),
    uninstall: (id: string, deleteData = false) => this.webPipeline.mutatePlugin('plugins.uninstall', { id, deleteData }),
  }
  readonly storage = { usage: () => call(() => this.#transport.request('storage.getUsage', {})) }

  readonly auth = {
    startQrLogin: () => this.#mutate('auth.changed', () => this.#transport.request('auth.startQrLogin', {})),
    pollQrLogin: (): Promise<AuthState> => this.#mutate('auth.changed', async () => mapAuth(await this.#transport.request('auth.pollQrLogin', {}))),
    logout: (): Promise<AuthState> => this.#mutate('auth.changed', async () => mapAuth(await this.#transport.request('auth.logout', {}))),
  }

  readonly catalog = {
    search: (input: { keyword: string; cursor: string }): Promise<SearchResultModel> => call(async () => mapSearch(await this.#transport.request('search.videos', { query: input.keyword, cursor: input.cursor }))),
    getVideo: (videoId: string): Promise<VideoDetailModel> => call(async () => mapDetail(await this.#transport.request('video.getDetail', { videoId }))),
  }

  readonly favorites = {
    createFolder: (input: { label: string; parentNodeId: string }) => this.#mutate('favorites.changed', () => this.#transport.request('favorite.createFolder', { name: input.label, parentId: input.parentNodeId })),
    addVideo: (input: { nodeId: string; videoId: string }) => this.#mutate('favorites.changed', () => this.#transport.request('favorite.addVideo', { folderId: input.nodeId, videoId: input.videoId })),
    removeVideo: (input: { nodeId: string; videoId: string }) => this.#mutate('favorites.changed', () => this.#transport.request('favorite.removeVideo', { folderId: input.nodeId, videoId: input.videoId })),
    renameNode: (input: { nodeId: string; label: string }) => this.#mutate('favorites.changed', () => this.#transport.request('favorite.renameNode', { nodeId: input.nodeId, name: input.label })),
    deleteNode: (nodeId: string) => this.#mutate('favorites.changed', () => this.#transport.request('favorite.deleteNode', { nodeId })),
  }

  readonly playback = {
    create: async (input: { videoId: string; partId: string }, prepared?: VideoDetailModel): Promise<PlayerSession> => {
      const video = prepared?.videoId === input.videoId ? prepared : await this.catalog.getVideo(input.videoId)
      const part = video.parts.find(part => part.partId === input.partId)
      if (!part) throw new AppError('VIDEO_PART_NOT_FOUND', false)
      return { sessionId: 'resource:' + crypto.randomUUID(), videoId: input.videoId, partId: input.partId,
        title: video.title, authorName: video.authorName, durationMs: part.durationMs,
        positionMs: 0, playing: false, quality: 80 }
    },
  }

  readonly settings = {
    update: (patch: Partial<AppSettings>): Promise<AppSettings> => this.#mutate('settings.changed', () => this.#transport.request('settings.update', patch)),
  }

  readonly cache = {
    clear: () => call(() => this.#transport.request('cache.clear', {})),
  }

  async #emit(event: AppEvent): Promise<void> {
    if(this.#web)void this.#web.activate(event.topic)
    await Promise.all(Array.from(this.#listeners, (listener) => listener(event)))
  }

  #nextSequence(): string {
    this.#eventSequence += 1
    return String(this.#eventSequence)
  }

  async #mutate<T>(topic: string, operation: () => Promise<T>): Promise<T> {
    const result = await call(operation)
    await this.#emit({ topic, sequence: this.#nextSequence() })
    return result
  }
}
