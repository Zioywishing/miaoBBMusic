/**
 * Read-only projection contracts for the Plugins catalog and Plugin detail domain.
 *
 * Security & architecture invariants:
 * - Zero raw proxy URLs, filesystem paths, cookies, tokens, headers, or credentials.
 * - All 64-bit entity IDs are serialized as strings.
 */

export interface PluginPreviewProjection {
  readonly id: string;
  readonly name: string;
  readonly version: string;
  readonly author: string;
  readonly signed: boolean;
  readonly signerShort: string;
  readonly sizeBytes: number;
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
  readonly physicalValue: number | null;
  readonly unit: string;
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
