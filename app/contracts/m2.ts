/**
 * Shared read-only projection contracts for M2 pure TS Signals pages:
 * `Settings`, `Login`, `Messages`, `Downloads`, `Plugins`, and `Plugin`.
 *
 * Security & architecture invariants:
 * - Zero raw proxy URLs, filesystem paths, cookies, tokens, headers, or credentials.
 * - Zero Rust-formatted Chinese UI copy, unit/time formatting, or duplicated preference maps.
 * - All images/avatars/covers/QRs pass through `MediaImageStore` as opaque `"m:N"` keys.
 * - All 64-bit entity IDs are serialized as strings.
 */

export interface M2PageFrame {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly top: number;
  readonly bottom: number;
}

// ---------------------------------------------------------------------------
// 1. Settings (preference values live solely in `Settings.projected`)
// ---------------------------------------------------------------------------

export interface SettingsBlockKeyword {
  readonly id: string;
  readonly pattern: string;
  readonly isRegex: boolean;
}

export interface SettingsBlockUp {
  readonly mid: string;
  readonly name: string;
}

export interface SettingsBlocklistProjection {
  readonly ready: boolean;
  readonly keywords: readonly SettingsBlockKeyword[];
  readonly ups: readonly SettingsBlockUp[];
}

export interface SettingsDiagnosticsPlugin {
  readonly name: string;
  readonly version: string;
  readonly enabled: boolean;
}

export interface SettingsDiagnosticsProjection {
  readonly ready: boolean;
  readonly checking: boolean;
  readonly hasSummary: boolean;
  readonly appName: string;
  readonly fallbackName: string;
  readonly appVersion: string;
  readonly platform: string;
  readonly arch: string;
  readonly buildVersion: string;
  readonly buildCommit: string;
  readonly buildChannel: string;
  readonly isAndroid: boolean;
  readonly plugins: readonly SettingsDiagnosticsPlugin[];
  readonly pluginCount: number;
  readonly counts: readonly [number, number, number, number, number, number];
  readonly storageBytes: number;
}

export interface SettingsProjection {
  readonly section: string;
  readonly signed: boolean;
  readonly name: string;
  readonly uid: string;
  readonly avatarAsset: string;
  readonly pending: boolean;
  readonly coarse: boolean;
  readonly forceDark: boolean;
  readonly mediaCacheBytes: number | null;
  readonly rulesCount: number | null;
  readonly diagnostics: SettingsDiagnosticsProjection | null;
  readonly blocklist: SettingsBlocklistProjection | null;
}

// ---------------------------------------------------------------------------
// 2. Login
// ---------------------------------------------------------------------------

export interface LoginUserProjection {
  readonly name: string;
  readonly uid: string;
  readonly mid: string;
  readonly avatarAsset: string;
}

export interface LoginProjection {
  readonly status: string;
  readonly sessionExpired: boolean;
  readonly pending: boolean;
  readonly loading: boolean;
  readonly authenticated: boolean;
  readonly hasQr: boolean;
  readonly qrAsset: string;
  readonly error: string;
  readonly user: LoginUserProjection;
}

// ---------------------------------------------------------------------------
// 3. Messages
// ---------------------------------------------------------------------------

export type MessageChannelId = 'reply' | 'at' | 'like' | 'system';

export type MessageBodyAction = 'open' | 'unsupported' | 'none';

export interface MessageUnreadCounts {
  readonly reply: number;
  readonly at: number;
  readonly like: number;
  readonly system: number;
}

export interface MessageControlProjection {
  readonly controlIndex: number;
  readonly kind: 'like' | 'reply';
  readonly active: boolean;
}

export interface MessageItemProjection {
  readonly index: number;
  readonly id: string;
  readonly system: boolean;
  readonly title: string;
  readonly summary: string;
  readonly avatarAsset: string;
  readonly avatarFallback: string;
  readonly thumbAsset: string;
  readonly timeMs: number;
  readonly content: string;
  readonly quote: string;
  readonly canOpenActor: boolean;
  readonly bodyAction: MessageBodyAction;
  readonly canOpenCover: boolean;
  readonly controls: readonly MessageControlProjection[];
}

export interface MessagesProjection {
  readonly authenticated: boolean;
  readonly tab: MessageChannelId;
  readonly counts: MessageUnreadCounts;
  readonly loading: boolean;
  readonly pending: boolean;
  readonly appending: boolean;
  readonly hasMore: boolean;
  readonly coarse: boolean;
  readonly items: readonly MessageItemProjection[];
}

// ---------------------------------------------------------------------------
// 4. Downloads
// ---------------------------------------------------------------------------

export type DownloadTabId = 'all' | 'completed' | 'active';
export type DownloadStatus = 'completed' | 'downloading' | 'paused' | 'queued' | 'failed';
export type DownloadMode = 'audio' | 'video';
export type DownloadErrorKind = 'auth' | 'rateLimit' | 'notFound' | 'message' | 'interrupted';

export interface DownloadItemProjection {
  readonly id: string;
  readonly videoId: string;
  readonly partId: string;
  readonly title: string;
  readonly partTitle: string;
  readonly coverAsset: string;
  readonly status: DownloadStatus;
  readonly mode: DownloadMode;
  readonly quality: number;
  readonly qualityLabel: string;
  readonly totalBytes: number;
  readonly downloadedBytes: number;
  readonly speedBytesPerSec: number;
  readonly errorKind?: DownloadErrorKind | null | undefined;
  readonly safeErrorMessage?: string | null | undefined;
}

export interface DownloadsProjection {
  readonly known: boolean;
  readonly loading: boolean;
  readonly tab: DownloadTabId;
  readonly totalBytes: number;
  readonly quotaBytes: number;
  readonly coarse: boolean;
  readonly items: readonly DownloadItemProjection[];
}

// ---------------------------------------------------------------------------
// 5. Plugins & Plugin
// ---------------------------------------------------------------------------

export interface PluginPreviewProjection {
  readonly id: string;
  readonly name: string;
  readonly version: string;
  readonly author: string;
  readonly signed: boolean;
  readonly signerShort: string;
  readonly sizeLabel: string;
  readonly warning: string;
  readonly replacing: boolean;
  readonly deferred: boolean;
  readonly canDefer: boolean;
}

export interface PluginCatalogItemProjection {
  readonly id: string;
  readonly name: string;
  readonly version: string;
  readonly kindLabel: string;
  readonly originLabel: string;
  readonly statusLabel: string;
  readonly openable: boolean;
}

export interface PluginsCatalogProjection {
  readonly mbx: boolean;
  readonly busy: boolean;
  readonly scanning: boolean;
  readonly error: string;
  readonly attached: boolean;
  readonly preview: PluginPreviewProjection | null;
  readonly items: readonly PluginCatalogItemProjection[];
}

export interface PluginModelItemProjection {
  readonly id: string;
  readonly name: string;
  readonly sizeBytes: number;
  readonly local: boolean;
  readonly selected: boolean;
}

export interface PluginModelsProjection {
  readonly selectedId: string;
  readonly selectedName: string;
  readonly selectedFilename: string;
  readonly progress: number | null;
  readonly importing: boolean;
  readonly canRemoveModel: boolean;
  readonly items: readonly PluginModelItemProjection[];
}

export interface PluginControllerJobProjection {
  readonly message: string;
  readonly progress: number;
  readonly running: boolean;
  readonly cancelled: boolean;
  readonly failed: boolean;
  readonly hasArtifact: boolean;
}

export interface PluginControllerCommandProjection {
  readonly key: string;
  readonly label: string;
}

export interface PluginControllerProjection {
  readonly error: string | null;
  readonly job: PluginControllerJobProjection | null;
  readonly commands: readonly PluginControllerCommandProjection[];
}

export type PluginPanelErrorCode = 'invalidPanelSize' | 'panelLoadFailed' | 'panelRenderFailed';

export interface PluginPanelHitProjection {
  readonly hitIndex: number;
  readonly rect: readonly [x: number, y: number, width: number, height: number];
  readonly kind: 'click' | 'slider';
  readonly paramIndex?: number | undefined;
}

export interface PluginPanelProjection {
  readonly state: 'loading' | 'ready' | 'error';
  readonly error: string;
  readonly errorCode?: PluginPanelErrorCode | null | undefined;
  readonly height: number;
  readonly mount: string;
  readonly revision: number;
  readonly hits: readonly PluginPanelHitProjection[];
}

export interface PluginPresetProjection {
  readonly index: number;
  readonly label: string;
  readonly active: boolean;
}

export interface PluginParamProjection {
  readonly index: number;
  readonly id: string;
  readonly label: string;
  readonly value: number;
  readonly displayText: string;
  readonly isBoolean: boolean;
  readonly min: number;
  readonly max: number;
  readonly step: number;
}

export interface PluginTaskProjection {
  readonly id: string;
  readonly label: string;
}

export interface PluginRoutingPresetProjection {
  readonly id: string;
  readonly label: string;
}

export interface PluginRoutingProjection {
  readonly ready: boolean;
  readonly active: string;
  readonly presets: readonly PluginRoutingPresetProjection[];
  readonly saved: readonly string[];
}

export interface PluginOrderProjection {
  readonly index: number;
  readonly count: number;
  readonly canUp: boolean;
  readonly canDown: boolean;
}

export type PluginDetailStatusKind =
  | 'custom'
  | 'running'
  | 'window'
  | 'model'
  | 'video'
  | 'service'
  | 'effectPlaying'
  | 'effectWaiting'
  | 'controller'
  | 'task'
  | 'audioPlaying'
  | 'audioWaiting';

export interface PluginFrameStatsProjection {
  readonly detail: string;
  readonly effectiveFps: number;
  readonly inserted: number;
  readonly late: number;
}

export interface PluginDetailItemProjection {
  readonly id: string;
  readonly name: string;
  readonly author: string;
  readonly version: string;
  readonly description: string;
  readonly enabled: boolean;
  readonly connected: boolean;
  readonly ready: boolean;
  readonly running: boolean;
  readonly error: string;
  readonly buttonLabel: string;
  readonly toggleKind: 'enable' | 'disable' | 'modelCancel' | 'none';
  readonly signed: boolean;
  readonly bundled: boolean;
  readonly signerShort: string;
  readonly canRemove: boolean;
  readonly removeLabel: string;
  readonly canRollback: boolean;
  readonly models: PluginModelsProjection | null;
  readonly statusKind: PluginDetailStatusKind;
  readonly statusDetail: string;
  readonly frameStats: PluginFrameStatsProjection | null;
  readonly controller: PluginControllerProjection | null;
  readonly hasPanel: boolean;
  readonly panel: PluginPanelProjection | null;
  readonly presets: readonly PluginPresetProjection[];
  readonly parameters: readonly PluginParamProjection[];
  readonly tasks: readonly PluginTaskProjection[];
  readonly taskResultText: string;
  readonly routing: PluginRoutingProjection | null;
  readonly order: PluginOrderProjection | null;
}

export interface PluginDetailProjection {
  readonly pluginId: string;
  readonly present: boolean;
  readonly loading: boolean;
  readonly mbx: boolean;
  readonly item: PluginDetailItemProjection | null;
}
