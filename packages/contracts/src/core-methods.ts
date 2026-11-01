// Application method names are maintained here; DTO fields come from the proto.
import type { HandshakeRequest, HandshakeResponse, BootstrapSnapshotDto, QrLoginResponse, AuthSnapshotDto, SearchVideosRequest, SearchPageDto, VideoByIdRequest, VideoDetailDto, CreateFolderRequest, RevisionResponse, FolderVideoRequest, RenameNodeRequest, NodeIdRequest, SettingsPatchDto, SettingsDto, ClearCacheResponse } from './generated/hybrid'
export interface NativeMethodMap {
  'window.fullscreen': { request: { fullscreen: boolean }; response: { fullscreen: boolean } }
  'media.resolve': { request: { videoId: string; partId: string; quality?: number; audioQuality?: number }; response: { sourceId: string; videoUrl: string; audioUrl: string; durationMs: number; contentIdentity: unknown } }
  'media.release': { request: { sourceId: string }; response: { released: boolean } }
  'system.handshake': { request: HandshakeRequest; response: HandshakeResponse }
  'app.getBootstrapSnapshot': { request: Record<string, never>; response: BootstrapSnapshotDto }
  'auth.startQrLogin': { request: Record<string, never>; response: QrLoginResponse }
  'auth.pollQrLogin': { request: Record<string, never>; response: AuthSnapshotDto }
  'auth.logout': { request: Record<string, never>; response: AuthSnapshotDto }
  'search.videos': { request: SearchVideosRequest; response: SearchPageDto }
  'video.getDetail': { request: VideoByIdRequest; response: VideoDetailDto }
  'favorite.createFolder': { request: CreateFolderRequest; response: RevisionResponse & { nodeId: string } }
  'favorite.addVideo': { request: FolderVideoRequest; response: RevisionResponse }
  'favorite.removeVideo': { request: FolderVideoRequest; response: RevisionResponse }
  'favorite.renameNode': { request: RenameNodeRequest; response: RevisionResponse }
  'favorite.deleteNode': { request: NodeIdRequest; response: RevisionResponse }
  'settings.update': { request: SettingsPatchDto; response: SettingsDto }
  'cache.clear': { request: Record<string, never>; response: ClearCacheResponse }
}
export type NativeMethod = keyof NativeMethodMap
export type RequestOf<M extends NativeMethod> = NativeMethodMap[M]['request']
export type ResponseOf<M extends NativeMethod> = NativeMethodMap[M]['response']
