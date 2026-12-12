import type { BootstrapSnapshotDto, NativeMethodMap as CoreWireMethods } from './generated/hybrid'
import type { PluginMethodMap } from './plugin-methods'
import type { WebPlayerMethods } from './player'

export type CoreSnapshotDto = Pick<BootstrapSnapshotDto, 'platform' | 'auth' | 'favorites' | 'favoriteVideos' | 'settings' | 'player' | 'revision'>
export interface StorageUsageDto { mediaCacheBytes: number; totalBytes: number }
type CoreMethods = Pick<CoreWireMethods, 'system.handshake' | 'auth.startQrLogin' | 'auth.pollQrLogin' | 'auth.logout' | 'search.videos' | 'video.getDetail' | 'favorite.createFolder' | 'favorite.addVideo' | 'favorite.removeVideo' | 'favorite.renameNode' | 'favorite.deleteNode' | 'settings.update' | 'cache.clear'>
export interface NativeMethodMap extends CoreMethods, PluginMethodMap, WebPlayerMethods {
  'window.fullscreen': { request: { fullscreen: boolean; restore?: boolean }; response: { fullscreen: boolean; locked?: boolean } }
  'media.resolve': { request: { videoId: string; partId: string; quality?: number; audioQuality?: number }; response: { sourceId: string; videoUrl: string; audioUrl: string; durationMs: number; contentIdentity: unknown } }
  'media.release': { request: { sourceId: string }; response: { released: boolean } }
  'app.getBootstrapSnapshot': { request: Record<string, never>; response: CoreSnapshotDto & { storage: StorageUsageDto } }
  'app.getCoreSnapshot': { request: Record<string, never>; response: CoreSnapshotDto }
  'storage.getUsage': { request: Record<string, never>; response: StorageUsageDto }
  'app.getRawSnapshot': { request: Record<string, never>; response: { stored: Record<string, unknown>; environment: Record<string, unknown>; volatile: Record<string, unknown> } }
  'app.getStoredState': { request: { key: string }; response: { key: string; value: unknown } }
  'system.getEnvironment': { request: Record<string, never>; response: { platform: string; dataDirectory: string; pluginSdk: string; conditions: { charging?: boolean; unmetered?: boolean | null; idle?: boolean; connected?: boolean | null; interactive?: boolean; powerSave?: boolean; backgroundAllowed?: boolean; [key: string]: unknown } } }
}
export type NativeMethod = keyof NativeMethodMap
export type RequestOf<M extends NativeMethod> = NativeMethodMap[M]['request']
export type ResponseOf<M extends NativeMethod> = NativeMethodMap[M]['response']
