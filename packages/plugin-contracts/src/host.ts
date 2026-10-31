/** Public control-plane contract. No application implementation imports. */
import type { NativeMethodMap } from '../../contracts/src/app-methods'
export type StorageArea = 'data' | 'cache' | 'models' | 'temp'
export interface StorageFile { area?: StorageArea; path?: string }
export interface PluginJob { pluginId: string; jobId: string; kind: string; state: 'queued' | 'running' | 'cancelling' | 'cancelled' | 'completed' | 'failed'; progress: unknown; result: unknown; error?: string | null }
export interface SourceLease { sourceId: string; videoUrl: string; audioUrl: string; durationMs: number; contentIdentity: Record<string, unknown>; selection: { videoQuality: number; audioQuality: number; videoQualities: number[]; audioQualities: number[] } }
export interface HostMethods extends NativeMethodMap {
  'plugin.events.wait': { request: { after?: number; topics?: string[]; waitMs?: number }; response: { cursor: number; resnapshot: boolean; items: { topic: string; revision: number }[] } }
  'plugin.events.publish': { request: { topic: string }; response: { published: boolean } }
  'plugin.storage.paths': { request: Record<string, never>; response: { assetsDirectory: string; dataDirectory: string; cacheDirectory: string; modelsDirectory: string; tempDirectory: string; settings: unknown } }
  'plugin.storage.read': { request: StorageFile; response: { text: string } }
  'plugin.storage.write': { request: StorageFile & { text: string }; response: { written: boolean } }
  'plugin.storage.list': { request: StorageFile; response: { items: { name: string; directory: boolean; size: number }[] } }
  'plugin.storage.remove': { request: StorageFile; response: { removed: boolean } }
  'plugin.storage.import': { request: StorageFile & { source: string; copy?: boolean }; response: { imported: boolean } }
  'plugin.exportFile': { request: StorageFile & { suggestedName?: string }; response: { exported: boolean; path?: string; uri?: string } }
  'plugin.network.request': { request: { url: string; method?: string; headers?: Record<string, string>; body?: string; maxBytes?: number }; response: { status: number; headers: [string, string][]; body: string } }
  'plugin.tasks.start': { request: { kind: string; jobId?: string; parameters?: Record<string, unknown> }; response: PluginJob }
  'plugin.tasks.list': { request: Record<string, never>; response: { items: PluginJob[] } }
  'plugin.tasks.cancel': { request: { jobId: string }; response: { cancelled: boolean } }
  'plugin.tasks.forget': { request: { jobId: string }; response: { removed: boolean } }
  'media.prepareNative': { request: { videoId: string; partId: string; quality?: number; audioQuality?: number }; response: SourceLease }
  'media.releaseNative': { request: { sourceId: string }; response: { released: boolean } }
  'media.getSourceIdentity': { request: { sourceId: string }; response: { resources: { url: string; identity: { etag?: string | null; verified?: boolean; kind?: string } | null }[] } }
  'media.registerFile': { request: { path: string; contentType?: string }; response: { sourceId: string; url: string } }
  'media.registerRemote': { request: { url: string; contentType?: string; headers?: Record<string, string> }; response: { sourceId: string; url: string } }
}
export type HostMethod = keyof HostMethods
export type HostRequest<M extends HostMethod> = HostMethods[M]['request']
export type HostResponse<M extends HostMethod> = HostMethods[M]['response']
