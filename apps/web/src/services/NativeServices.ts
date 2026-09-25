import { NativePlaybackResources } from '@/hybrid/playback/NativePlaybackResources'
import { NativeArtifactResources } from '@/hybrid/playback/NativeArtifactResources'
import type { SeparationEnsureRequest, SeparationCommand } from '@contracts/generated/miaobb/v2/playback'
import type {
  BootstrapSnapshotDto,
  FavoriteNodeDto,
  FavoriteVideoDto,
  HybridErrorDto,
  ModelDto,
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
  type ModelItem,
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

function mapModel(dto: ModelDto): ModelItem {
  return { modelId: dto.id, label: dto.name, version: dto.version, sizeBytes: dto.sizeBytes, status: dto.status, progress: dto.progressPermille / 10, active: dto.active }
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
    audioMode: dto.audioMode,
    mediaUrl: dto.mediaUrl,
    videoUrl: dto.videoUrl,
    audioUrl: dto.audioUrl,
  }
}

function mapSnapshot(dto: BootstrapSnapshotDto): AppSnapshot {
  return {
    platform: dto.platform,
    authStatus: dto.auth.status,
    user: dto.auth.user ? { userId: dto.auth.user.id, displayName: dto.auth.user.name, avatarId: dto.auth.user.avatarResourceId } : null,
    favoriteTree: mapFavorite(dto.favorites),
    favoriteVideos: dto.favoriteVideos.map(mapFavoriteVideo),
    models: dto.models.map(mapModel),
    settings: { ...dto.settings },
    tasks: dto.tasks.map((task) => ({ taskId: task.id, kind: task.kind, status: task.status, progress: task.progressPermille / 10, phase: task.phase, playable: task.playable, errorCode: task.errorCode })),
    player: mapPlayer(dto.player),
    revision: dto.revision,
    storage: { ...dto.storage },
    inferenceRuntime: { ...dto.inferenceRuntime },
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
    if (typeof nativeError.code === 'string') throw new AppError(nativeError.code, nativeError.retryable === true)
    throw new AppError('UNEXPECTED_ERROR', false)
  }
}

export class NativeServices {
  readonly #transport: NativeTransport
  readonly #listeners = new Set<(event: AppEvent) => void | Promise<void>>()
  #eventSequence = 0

  constructor(transport: NativeTransport) {
    this.#transport = transport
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

  readonly app = {
    getBootstrapSnapshot: (): Promise<AppSnapshot> => call(async () => {
      const handshake = await this.#transport.request('system.handshake', {
        webBuildVersion: '0.1.0',
        protocolMinVersion: 1,
        protocolMaxVersion: 1,
      })
      if (handshake.selectedProtocolVersion !== 1) {
        throw { code: 'PROTOCOL_VERSION_MISMATCH', retryable: false }
      }
      return mapSnapshot(await this.#transport.request('app.getBootstrapSnapshot', {}))
    }),
  }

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
    create: async (input: { videoId: string; partId: string }): Promise<PlayerSession> => {
      const video = await this.catalog.getVideo(input.videoId)
      const part = video.parts.find(part => part.partId === input.partId)
      if (!part) throw new AppError('VIDEO_PART_NOT_FOUND', false)
      return { sessionId: 'resource:' + crypto.randomUUID(), videoId: input.videoId, partId: input.partId,
        title: video.title, authorName: video.authorName, durationMs: part.durationMs,
        positionMs: 0, playing: false, quality: 80, audioMode: 'original', mediaUrl: '', videoUrl: '', audioUrl: '' }
    },
    resolve: (videoId: string, partId: string, quality: number) => NativePlaybackResources.resolve(this.#transport,
      { source: { provider: 'bilibili', videoId, partId, sourceVersion: '' }, quality }),
    artifact: (key: string) => NativeArtifactResources.acquire(this.#transport, key),
    configuration: () => this.#transport.requestPlayback!('separation.configuration', {}),
    ensure: (request: SeparationEnsureRequest) => this.#transport.requestPlayback!('separation.ensure', request),
    task: (taskId: string) => this.#transport.requestPlayback!('separation.get', { taskId }),
    command: (operation: 'pause' | 'cancel' | 'resume', request: SeparationCommand) => this.#transport.requestPlayback!(`separation.${operation}`, request),
    releaseRequest: (requestId: string) => this.#transport.requestPlayback!('separation.releaseRequest', { requestId }),
  }

  readonly models = {
    install: (modelId: string) => call(() => this.#transport.request('model.install', { modelId })),
    remove: (modelId: string) => call(() => this.#transport.request('model.remove', { modelId })),
  }

  readonly settings = {
    update: (patch: Partial<AppSettings>): Promise<AppSettings> => this.#mutate('settings.changed', () => this.#transport.request('settings.update', patch)),
  }

  readonly cache = {
    clear: () => call(() => this.#transport.request('cache.clear', {})),
  }

  async #emit(event: AppEvent): Promise<void> {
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
