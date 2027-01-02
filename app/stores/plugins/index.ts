import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { MenuItemSpec } from '../../components/Menu';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  PluginCatalogItemProjection,
  PluginControllerCommandProjection,
  PluginControllerJobProjection,
  PluginControllerProjection,
  PluginDetailItemProjection,
  PluginDetailProjection,
  PluginDetailStatusKind,
  PluginFrameStatsProjection,
  PluginModelItemProjection,
  PluginModelsProjection,
  PluginOrderProjection,
  PluginPanelErrorCode,
  PluginPanelHitProjection,
  PluginPanelProjection,
  PluginParamProjection,
  PluginPresetProjection,
  PluginPreviewProjection,
  PluginRoutingPresetProjection,
  PluginRoutingProjection,
  PluginTaskProjection,
  PluginsCatalogProjection,
} from '../../contracts/plugins';
import {
  UI_INTENT_LIMITS,
  countUnicodeChars,
  emitUiIntent,
  type AnchorBoxTuple,
  type ExtensionGraphOpKind,
  type UiIntentEmitter,
} from '../../native/uiIntents';
import { clamp01, sameArrayBy, sameStringList, sanitizeCount } from '../../utils/collections';
import { formatDecimalBytes } from '../../utils/format';
import type { TsOverlayStore } from '../overlay';

export type {
  AnchorBoxTuple,
  ExtensionGraphOpKind,
  PluginCatalogItemProjection,
  PluginControllerCommandProjection,
  PluginControllerJobProjection,
  PluginControllerProjection,
  PluginDetailItemProjection,
  PluginDetailProjection,
  PluginDetailStatusKind,
  PluginFrameStatsProjection,
  PluginModelItemProjection,
  PluginModelsProjection,
  PluginOrderProjection,
  PluginPanelErrorCode,
  PluginPanelHitProjection,
  PluginPanelProjection,
  PluginParamProjection,
  PluginPresetProjection,
  PluginPreviewProjection,
  PluginRoutingPresetProjection,
  PluginRoutingProjection,
  PluginTaskProjection,
  PluginsCatalogProjection,
};

export interface DerivedPluginControllerJob {
  readonly text: string;
  readonly failed: boolean;
  readonly running: boolean;
  readonly buttonLabel: string | null;
  readonly cancel: boolean;
}

export interface DerivedPluginRoutingPreset {
  readonly id: string;
  readonly label: string;
  readonly active: boolean;
}

export interface DerivedPluginRouting {
  readonly ready: boolean;
  readonly active: string;
  readonly activeLabel: string;
  readonly presets: readonly DerivedPluginRoutingPreset[];
  readonly saved: readonly string[];
}

export const DEFAULT_DRY_ROUTING_PRESET_ID = 'dry';
export const DEFAULT_DRY_ROUTING_LABEL = '原始分轨';

const EMPTY_CATALOG_ITEMS: readonly PluginCatalogItemProjection[] = Object.freeze([]);
const EMPTY_PANEL_HITS: readonly PluginPanelHitProjection[] = Object.freeze([]);
const DEFAULT_MENU_ANCHOR: AnchorBoxTuple = Object.freeze([0, 0, 0, 0]);

export const EMPTY_PLUGINS_CATALOG: PluginsCatalogProjection = Object.freeze({
  mbx: false,
  busy: false,
  scanning: false,
  error: '',
  attached: false,
  preview: null,
  items: EMPTY_CATALOG_ITEMS,
});

export const EMPTY_PLUGIN_DETAIL: PluginDetailProjection = Object.freeze({
  pluginId: '',
  present: false,
  loading: true,
  mbx: false,
  item: null,
});

export function clampUnit(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return clamp01(value);
}

/**
 * Quantizes a normalized `[0, 1]` slider position using physical `min`, `max`, and `step`,
 * matching `src/extensions.rs::default_controls` 1:1.
 */
export function quantizeParamValue(
  normalized: number,
  min: number,
  max: number,
  step: number,
): number {
  const clamped = clampUnit(normalized);
  if (
    Number.isFinite(min) &&
    Number.isFinite(max) &&
    Number.isFinite(step) &&
    max > min &&
    step > 0
  ) {
    const span = max - min;
    const quantized = (Math.round((clamped * span) / step) * step) / span;
    return clampUnit(quantized);
  }
  return clamped;
}

export function formatSignatureText(
  item: Pick<PluginDetailItemProjection, 'signed' | 'bundled' | 'signerShort'>,
): string {
  if (item.signed) {
    return `作者签名  ${item.signerShort}…`;
  }
  if (item.bundled) {
    return '随应用安装';
  }
  return '本地导入 · 未签名';
}

/** Formats offline model byte size using decimal storage units (`KB` / `MB` / `GB`). */
export function formatModelSize(sizeBytes: number): string {
  return formatDecimalBytes(sizeBytes);
}

/** Maps typed `PluginDetailStatusKind` + `statusDetail` to user-facing Chinese status copy. */
export function formatPluginStatusText(
  item: Pick<PluginDetailItemProjection, 'statusKind' | 'statusDetail'>,
): string {
  switch (item.statusKind) {
    case 'running':
      return '后台任务运行中';
    case 'service':
      return '插件服务已启用';
    case 'effectPlaying':
      return '正在处理播放音频';
    case 'effectWaiting':
      return '音效已启用，等待播放';
    case 'controller':
      return '控制器已启用';
    case 'task':
      return '可运行后台任务';
    case 'audioPlaying':
      return '正在处理播放音频';
    case 'audioWaiting':
      return '已连接，等待播放';
    case 'custom':
    case 'window':
    case 'model':
    case 'video':
    default:
      return item.statusDetail.trim();
  }
}

/** Formats frame interpolation statistics into single-line Chinese status copy. */
export function formatPluginFrameInfo(
  stats: PluginFrameStatsProjection | null | undefined,
): string | null {
  if (stats === null || stats === undefined) return null;
  const fps = Number.isFinite(stats.effectiveFps) ? Math.max(0, Math.round(stats.effectiveFps)) : 0;
  const inserted = sanitizeCount(stats.inserted);
  const late = sanitizeCount(stats.late);
  const detail = stats.detail.trim();
  const tail = `目标 ${fps} fps · 已插入 ${inserted} 帧 · 迟到 ${late} 帧`;
  return detail.length > 0 ? `${detail} · ${tail}` : tail;
}

/** Maps typed panel `errorCode` + raw detail message to localized panel error copy. */
export function formatPluginPanelError(
  panel: Pick<PluginPanelProjection, 'error' | 'errorCode'> | null | undefined,
): string {
  if (panel === null || panel === undefined) return '';
  const detail = panel.error.trim();
  switch (panel.errorCode) {
    case 'invalidPanelSize':
      return '面板文件大小不正确';
    case 'panelLoadFailed':
      return detail.length > 0 ? `面板加载失败 · ${detail}` : '面板加载失败';
    case 'panelRenderFailed':
      return detail.length > 0 ? `面板显示失败 · ${detail}` : '面板显示失败';
    default:
      return detail;
  }
}

/** Derives controller job display text and action button metadata from typed projection fields. */
export function derivePluginControllerJob(
  job: PluginControllerJobProjection,
): DerivedPluginControllerJob {
  const msg = job.message.trim();
  const pct = Math.round(clampUnit(job.progress) * 100);
  let text: string;
  if (job.running) {
    text = msg.length > 0 ? `${msg} · ${pct}%` : `任务运行中 · ${pct}%`;
  } else if (msg.length > 0) {
    text = msg;
  } else if (job.cancelled) {
    text = '任务已取消';
  } else if (job.failed) {
    text = '任务未完成';
  } else {
    text = '任务已完成';
  }
  const buttonLabel = job.running ? '取消任务' : job.hasArtifact ? '导出结果' : null;
  return {
    text,
    failed: job.failed,
    running: job.running,
    buttonLabel,
    cancel: job.running,
  };
}

/** Derives active routing label and preset selection flags (prepending `'dry'` if omitted). */
export function derivePluginRouting(routing: PluginRoutingProjection): DerivedPluginRouting {
  const active = routing.active.trim();
  const activeLabel = active.length > 0 ? active : DEFAULT_DRY_ROUTING_LABEL;
  const hasDry = routing.presets.some((p) => p.id === DEFAULT_DRY_ROUTING_PRESET_ID);
  const basePresets: readonly PluginRoutingPresetProjection[] = hasDry
    ? routing.presets
    : [{ id: DEFAULT_DRY_ROUTING_PRESET_ID, label: DEFAULT_DRY_ROUTING_LABEL }, ...routing.presets];
  const presets: DerivedPluginRoutingPreset[] = basePresets.map((preset, idx) => {
    const label =
      preset.label.trim().length > 0
        ? preset.label.trim()
        : preset.id === DEFAULT_DRY_ROUTING_PRESET_ID
          ? DEFAULT_DRY_ROUTING_LABEL
          : preset.id;
    const isActive =
      active.length > 0
        ? label === active || preset.id === active
        : preset.id === DEFAULT_DRY_ROUTING_PRESET_ID || idx === 0;
    return {
      id: preset.id,
      label,
      active: isActive,
    };
  });
  return {
    ready: routing.ready,
    active,
    activeLabel,
    presets,
    saved: routing.saved,
  };
}

/** Resolves the primary toggle button label with typed fallback from `toggleKind`. */
export function resolveToggleButtonLabel(
  item: Pick<PluginDetailItemProjection, 'buttonLabel' | 'toggleKind' | 'enabled'>,
): string {
  const explicit = item.buttonLabel.trim();
  if (explicit.length > 0) return explicit;
  switch (item.toggleKind) {
    case 'modelCancel':
      return '取消';
    case 'disable':
      return '停用';
    case 'enable':
      return '启用';
    case 'none':
    default:
      return item.enabled ? '停用' : '启用';
  }
}

/** Resolves the remove/restore button label with fallback from `bundled`. */
export function resolveRemoveButtonLabel(
  item: Pick<PluginDetailItemProjection, 'removeLabel' | 'bundled'>,
): string {
  const explicit = item.removeLabel.trim();
  if (explicit.length > 0) return explicit;
  return item.bundled ? '恢复内置版' : '移除插件';
}

function sanitizeAnchorTuple(anchor: AnchorBoxTuple): AnchorBoxTuple {
  return [
    Number.isFinite(anchor[0]) ? anchor[0] : 0,
    Number.isFinite(anchor[1]) ? anchor[1] : 0,
    Number.isFinite(anchor[2]) ? Math.max(0, anchor[2]) : 0,
    Number.isFinite(anchor[3]) ? Math.max(0, anchor[3]) : 0,
  ];
}

// ---------------------------------------------------------------------------
// Structural equality helpers (prevent redundant reactive updates on tick sync)
// ---------------------------------------------------------------------------

function samePreview(
  a: PluginPreviewProjection | null,
  b: PluginPreviewProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.id === b.id &&
    a.name === b.name &&
    a.version === b.version &&
    a.author === b.author &&
    a.signed === b.signed &&
    a.signerShort === b.signerShort &&
    a.sizeBytes === b.sizeBytes &&
    a.warning === b.warning &&
    a.replacing === b.replacing &&
    a.deferred === b.deferred &&
    a.canDefer === b.canDefer
  );
}

function sameCatalogItem(a: PluginCatalogItemProjection, b: PluginCatalogItemProjection): boolean {
  return (
    a.id === b.id &&
    a.name === b.name &&
    a.version === b.version &&
    a.kindLabel === b.kindLabel &&
    a.originLabel === b.originLabel &&
    a.statusLabel === b.statusLabel &&
    a.openable === b.openable
  );
}

function sameModelItem(a: PluginModelItemProjection, b: PluginModelItemProjection): boolean {
  return (
    a.id === b.id &&
    a.name === b.name &&
    a.sizeBytes === b.sizeBytes &&
    a.local === b.local &&
    a.selected === b.selected
  );
}

function sameModels(a: PluginModelsProjection | null, b: PluginModelsProjection | null): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.selectedId === b.selectedId &&
    a.selectedName === b.selectedName &&
    a.selectedFilename === b.selectedFilename &&
    a.progress === b.progress &&
    a.importing === b.importing &&
    a.canRemoveModel === b.canRemoveModel &&
    sameArrayBy(a.items, b.items, sameModelItem)
  );
}

function sameControllerJob(
  a: PluginControllerJobProjection | null,
  b: PluginControllerJobProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.message === b.message &&
    a.progress === b.progress &&
    a.running === b.running &&
    a.cancelled === b.cancelled &&
    a.failed === b.failed &&
    a.hasArtifact === b.hasArtifact
  );
}

function sameControllerCommand(
  a: PluginControllerCommandProjection,
  b: PluginControllerCommandProjection,
): boolean {
  return a.key === b.key && a.label === b.label;
}

function sameController(
  a: PluginControllerProjection | null,
  b: PluginControllerProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.error === b.error &&
    sameControllerJob(a.job, b.job) &&
    sameArrayBy(a.commands, b.commands, sameControllerCommand)
  );
}

function samePanelHit(a: PluginPanelHitProjection, b: PluginPanelHitProjection): boolean {
  return (
    a.hitIndex === b.hitIndex &&
    a.kind === b.kind &&
    a.paramIndex === b.paramIndex &&
    a.rect[0] === b.rect[0] &&
    a.rect[1] === b.rect[1] &&
    a.rect[2] === b.rect[2] &&
    a.rect[3] === b.rect[3]
  );
}

function readPanelMount(panel: PluginPanelProjection | null): string | undefined {
  if (panel === null) return undefined;
  return panel.mount.length > 0 ? panel.mount : undefined;
}

function samePanel(a: PluginPanelProjection | null, b: PluginPanelProjection | null): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.state === b.state &&
    a.error === b.error &&
    (a.errorCode ?? null) === (b.errorCode ?? null) &&
    a.height === b.height &&
    readPanelMount(a) === readPanelMount(b) &&
    a.revision === b.revision &&
    sameArrayBy(a.hits, b.hits, samePanelHit)
  );
}

function samePreset(a: PluginPresetProjection, b: PluginPresetProjection): boolean {
  return a.index === b.index && a.label === b.label && a.active === b.active;
}

function sameParam(a: PluginParamProjection, b: PluginParamProjection): boolean {
  return (
    a.index === b.index &&
    a.id === b.id &&
    a.label === b.label &&
    a.value === b.value &&
    a.physicalValue === b.physicalValue &&
    a.unit === b.unit &&
    a.isBoolean === b.isBoolean &&
    a.min === b.min &&
    a.max === b.max &&
    a.step === b.step
  );
}

function sameTask(a: PluginTaskProjection, b: PluginTaskProjection): boolean {
  return a.id === b.id && a.label === b.label;
}

function sameRoutingPreset(
  a: PluginRoutingPresetProjection,
  b: PluginRoutingPresetProjection,
): boolean {
  return a.id === b.id && a.label === b.label;
}

function sameRouting(
  a: PluginRoutingProjection | null,
  b: PluginRoutingProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.ready === b.ready &&
    a.active === b.active &&
    sameArrayBy(a.presets, b.presets, sameRoutingPreset) &&
    sameStringList(a.saved, b.saved)
  );
}

function sameOrder(a: PluginOrderProjection | null, b: PluginOrderProjection | null): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.index === b.index && a.count === b.count && a.canUp === b.canUp && a.canDown === b.canDown
  );
}

function sameFrameStats(
  a: PluginFrameStatsProjection | null,
  b: PluginFrameStatsProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.detail === b.detail &&
    a.effectiveFps === b.effectiveFps &&
    a.inserted === b.inserted &&
    a.late === b.late
  );
}

function sameDetailItem(
  a: PluginDetailItemProjection | null,
  b: PluginDetailItemProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.id === b.id &&
    a.name === b.name &&
    a.author === b.author &&
    a.version === b.version &&
    a.description === b.description &&
    a.enabled === b.enabled &&
    a.connected === b.connected &&
    a.ready === b.ready &&
    a.running === b.running &&
    a.error === b.error &&
    a.buttonLabel === b.buttonLabel &&
    a.toggleKind === b.toggleKind &&
    a.signed === b.signed &&
    a.bundled === b.bundled &&
    a.signerShort === b.signerShort &&
    a.canRemove === b.canRemove &&
    a.removeLabel === b.removeLabel &&
    a.canRollback === b.canRollback &&
    a.statusKind === b.statusKind &&
    a.statusDetail === b.statusDetail &&
    a.hasPanel === b.hasPanel &&
    a.taskResultText === b.taskResultText &&
    sameFrameStats(a.frameStats, b.frameStats) &&
    sameModels(a.models, b.models) &&
    sameController(a.controller, b.controller) &&
    samePanel(a.panel, b.panel) &&
    sameArrayBy(a.presets, b.presets, samePreset) &&
    sameArrayBy(a.parameters, b.parameters, sameParam) &&
    sameArrayBy(a.tasks, b.tasks, sameTask) &&
    sameRouting(a.routing, b.routing) &&
    sameOrder(a.order, b.order)
  );
}

// ---------------------------------------------------------------------------
// 1. Plugins Catalog Store
// ---------------------------------------------------------------------------

export interface PluginsCatalogStoreDeps {
  readonly emitIntent?: UiIntentEmitter | undefined;
}

export type PluginsCatalogStoreInput = PluginsCatalogProjection & {
  readonly loadFailure?: LoadFailure | null | undefined;
};

export interface PluginsCatalogStore {
  readonly mbx: Accessor<boolean>;
  readonly busy: Accessor<boolean>;
  readonly scanning: Accessor<boolean>;
  readonly error: Accessor<string>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly attached: Accessor<boolean>;
  readonly preview: Accessor<PluginPreviewProjection | null>;
  readonly items: Accessor<readonly PluginCatalogItemProjection[]>;
  readonly showCatalogSection: Accessor<boolean>;
  readonly emptyMessage: Accessor<string>;
  sync(
    input: PluginsCatalogStoreInput | null | undefined,
    hostLoadFailure?: LoadFailure | null,
  ): void;
  reset(): void;
  retry(phase?: LoadFailurePhase): void;
  importPackage(): void;
  refresh(): void;
  installPreview(): void;
  deferPreview(): void;
  discardPreview(): void;
  openPlugin(item: PluginCatalogItemProjection): void;
}

export function createPluginsCatalogStore(
  deps?: PluginsCatalogStoreDeps | UiIntentEmitter | undefined,
  initial?: PluginsCatalogStoreInput | null | undefined,
  initialHostLoadFailure?: LoadFailure | null | undefined,
): PluginsCatalogStore {
  const emitIntent: UiIntentEmitter =
    typeof deps === 'function' ? deps : (deps?.emitIntent ?? emitUiIntent);

  const mbx = signal(false);
  const busy = signal(false);
  const scanning = signal(false);
  const error = signal('');
  const hostLoadFailureSig = signal<LoadFailure | null>(null);
  const attached = signal(false);
  const preview = signal<PluginPreviewProjection | null>(null);
  const items = signal<readonly PluginCatalogItemProjection[]>(EMPTY_CATALOG_ITEMS);

  const loadFailure = computed<LoadFailure | null>((prev) => {
    const host = hostLoadFailureSig();
    if (host !== null) {
      return prev !== undefined && sameLoadFailure(prev, host) ? prev : host;
    }
    const errMsg = error().trim();
    if (errMsg.length > 0) {
      const derived: LoadFailure = {
        phase: items().length === 0 ? 'initial' : 'refresh',
        message: errMsg,
        retryable: true,
      };
      return prev !== undefined && sameLoadFailure(prev, derived) ? prev : derived;
    }
    return null;
  });

  // Aligns with `app/features/plugins/Catalog.ts`: when mbx preview is active and
  // there are no installed items yet, stop after the preview block.
  const showCatalogSection = computed<boolean>(
    () => !(mbx() && preview() !== null && items().length === 0),
  );

  const emptyMessage = computed<string>(() =>
    mbx()
      ? '还没有安装插件。可从本机导入音效、视频处理或控制器。'
      : '当前设备尚未提供插件运行环境。',
  );

  function sync(
    input: PluginsCatalogStoreInput | null | undefined,
    explicitHostFailure?: LoadFailure | null,
  ): void {
    const next = input ?? EMPTY_PLUGINS_CATALOG;
    const nextHostFailure = normalizeLoadFailure(
      explicitHostFailure !== undefined ? explicitHostFailure : input?.loadFailure,
    );
    batch(() => {
      if (untrack(mbx) !== next.mbx) mbx(next.mbx);
      if (untrack(busy) !== next.busy) busy(next.busy);
      if (untrack(scanning) !== next.scanning) scanning(next.scanning);
      if (untrack(error) !== next.error) error(next.error);
      if (!sameLoadFailure(untrack(hostLoadFailureSig), nextHostFailure)) {
        hostLoadFailureSig(nextHostFailure);
      }
      if (untrack(attached) !== next.attached) attached(next.attached);
      if (!samePreview(untrack(preview), next.preview)) {
        preview(next.preview === null ? null : { ...next.preview });
      }
      if (!sameArrayBy(untrack(items), next.items, sameCatalogItem)) {
        items(next.items.length === 0 ? EMPTY_CATALOG_ITEMS : next.items.slice());
      }
    });
  }

  function reset(): void {
    sync(EMPTY_PLUGINS_CATALOG, null);
  }

  function retry(phase?: LoadFailurePhase): void {
    const resolvedPhase = phase ?? untrack(loadFailure)?.phase;
    if (resolvedPhase !== undefined) {
      emitIntent({ kind: 'retry', phase: resolvedPhase });
    } else {
      emitIntent({ kind: 'retry' });
    }
  }

  function importPackage(): void {
    if (untrack(busy)) return;
    emitIntent({ kind: 'extensionAction', op: 'import' });
  }

  function refresh(): void {
    emitIntent({ kind: 'extensionAction', op: 'refresh' });
  }

  function installPreview(): void {
    if (untrack(preview) === null) return;
    emitIntent({ kind: 'extensionAction', op: 'install' });
  }

  function deferPreview(): void {
    const cur = untrack(preview);
    if (cur === null || cur.deferred || !cur.canDefer) return;
    emitIntent({ kind: 'extensionAction', op: 'defer' });
  }

  function discardPreview(): void {
    if (untrack(preview) === null) return;
    emitIntent({ kind: 'extensionAction', op: 'discard' });
  }

  function openPlugin(item: PluginCatalogItemProjection): void {
    if (!item.openable) return;
    emitIntent({
      kind: 'go',
      route: 'plugin',
      params: { id: item.id, extension: true },
    });
  }

  if (initial !== undefined) {
    sync(initial, initialHostLoadFailure);
  } else if (initialHostLoadFailure !== undefined) {
    const normalized = normalizeLoadFailure(initialHostLoadFailure);
    if (normalized !== null) {
      hostLoadFailureSig(normalized);
    }
  }

  return {
    mbx,
    busy,
    scanning,
    error,
    loadFailure,
    attached,
    preview,
    items,
    showCatalogSection,
    emptyMessage,
    sync,
    reset,
    retry,
    importPackage,
    refresh,
    installPreview,
    deferPreview,
    discardPreview,
    openPlugin,
  };
}

// ---------------------------------------------------------------------------
// 2. Plugin Detail Store
// ---------------------------------------------------------------------------

export interface PluginDetailStoreDeps {
  readonly emitIntent?: UiIntentEmitter | undefined;
  readonly overlay?: TsOverlayStore | undefined;
}

export type PluginDetailStoreInput = PluginDetailProjection & {
  readonly loadFailure?: LoadFailure | null | undefined;
};

export interface PluginDetailStore {
  readonly pluginId: Accessor<string>;
  readonly present: Accessor<boolean>;
  readonly loading: Accessor<boolean>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly mbx: Accessor<boolean>;
  readonly item: Accessor<PluginDetailItemProjection | null>;
  readonly activeItem: Accessor<PluginDetailItemProjection | null>;
  readonly controlsReady: Accessor<boolean>;
  readonly panelHits: Accessor<readonly PluginPanelHitProjection[]>;
  readonly statusText: Accessor<string>;
  readonly frameInfo: Accessor<string | null>;
  readonly panelErrorText: Accessor<string>;
  readonly controllerJob: Accessor<DerivedPluginControllerJob | null>;
  readonly routingView: Accessor<DerivedPluginRouting | null>;
  readonly toggleButtonLabel: Accessor<string>;
  readonly removeButtonLabel: Accessor<string>;
  sync(
    input: PluginDetailStoreInput | null | undefined,
    hostLoadFailure?: LoadFailure | null,
  ): void;
  reset(): void;
  retryLoad(phase?: LoadFailurePhase): void;
  refresh(): void;
  toggleEnabled(): void;
  removePlugin(): void;
  rollbackPlugin(): void;
  selectModel(modelId: string): void;
  removeSelectedModel(): void;
  importSelectedModel(): void;
  reloadPlugin(): void;
  triggerControllerJob(): void;
  runControllerCommand(actionKey: string): void;
  panelHit(hitIndex: number, mount: string, revision: number): void;
  panelSlider(
    hitIndex: number,
    value: number,
    mount?: string,
    paramIndex?: number,
    revision?: number,
    dragContinue?: boolean,
  ): void;
  setPreset(presetIndex: number, presetLabel?: string): void;
  setParam(index: number, normalizedValue: number, paramId?: string): void;
  runTask(taskId: string): void;
  selectGraphPreset(preset: string): void;
  graphOp(op: ExtensionGraphOpKind, value: string): void;
  openGraphMenu(anchor?: AnchorBoxTuple): void;
  moveOrder(delta: -1 | 1): void;
  cancelTask(): void;
}

export function createPluginDetailStore(
  deps?: PluginDetailStoreDeps | UiIntentEmitter | undefined,
  initial?: PluginDetailStoreInput | null | undefined,
  initialHostLoadFailure?: LoadFailure | null | undefined,
): PluginDetailStore {
  const emitIntent: UiIntentEmitter =
    typeof deps === 'function' ? deps : (deps?.emitIntent ?? emitUiIntent);
  const overlay: TsOverlayStore | undefined =
    typeof deps === 'function' ? undefined : deps?.overlay;

  const pluginId = signal('');
  const present = signal(false);
  const loading = signal(true);
  const loadFailureSig = signal<LoadFailure | null>(null);
  const mbx = signal(false);
  const item = signal<PluginDetailItemProjection | null>(null);

  const activeItem = computed<PluginDetailItemProjection | null>(() => (present() ? item() : null));

  const controlsReady = computed<boolean>(() => {
    const cur = activeItem();
    return cur !== null && cur.connected && cur.ready;
  });

  const panelHits = computed<readonly PluginPanelHitProjection[]>(() => {
    const cur = activeItem();
    return cur?.panel?.hits ?? EMPTY_PANEL_HITS;
  });

  const statusText = computed<string>(() => {
    const cur = activeItem();
    return cur === null ? '' : formatPluginStatusText(cur);
  });

  const frameInfo = computed<string | null>(() => {
    const cur = activeItem();
    return cur === null ? null : formatPluginFrameInfo(cur.frameStats);
  });

  const panelErrorText = computed<string>(() => {
    const cur = activeItem();
    return cur === null ? '' : formatPluginPanelError(cur.panel);
  });

  const controllerJob = computed<DerivedPluginControllerJob | null>(() => {
    const job = activeItem()?.controller?.job;
    return job !== null && job !== undefined ? derivePluginControllerJob(job) : null;
  });

  const routingView = computed<DerivedPluginRouting | null>(() => {
    const routing = activeItem()?.routing;
    return routing !== null && routing !== undefined ? derivePluginRouting(routing) : null;
  });

  const toggleButtonLabel = computed<string>(() => {
    const cur = activeItem();
    return cur === null ? '' : resolveToggleButtonLabel(cur);
  });

  const removeButtonLabel = computed<string>(() => {
    const cur = activeItem();
    return cur === null ? '' : resolveRemoveButtonLabel(cur);
  });

  function sync(
    input: PluginDetailStoreInput | null | undefined,
    explicitHostFailure?: LoadFailure | null,
  ): void {
    const next = input ?? EMPTY_PLUGIN_DETAIL;
    const nextLoadFailure = normalizeLoadFailure(
      explicitHostFailure !== undefined ? explicitHostFailure : input?.loadFailure,
    );
    batch(() => {
      if (untrack(pluginId) !== next.pluginId) pluginId(next.pluginId);
      if (untrack(present) !== next.present) present(next.present);
      if (untrack(loading) !== next.loading) loading(next.loading);
      if (!sameLoadFailure(untrack(loadFailureSig), nextLoadFailure)) {
        loadFailureSig(nextLoadFailure);
      }
      if (untrack(mbx) !== next.mbx) mbx(next.mbx);
      if (!sameDetailItem(untrack(item), next.item)) {
        item(next.item);
      }
    });
  }

  function reset(): void {
    sync(EMPTY_PLUGIN_DETAIL, null);
  }

  function retryLoad(phase?: LoadFailurePhase): void {
    const resolvedPhase = phase ?? untrack(loadFailureSig)?.phase;
    if (resolvedPhase !== undefined) {
      emitIntent({ kind: 'retry', phase: resolvedPhase });
    } else {
      emitIntent({ kind: 'retry' });
    }
  }

  function refresh(): void {
    emitIntent({ kind: 'extensionAction', op: 'refresh' });
  }

  function toggleEnabled(): void {
    const cur = untrack(activeItem);
    if (cur === null) return;
    switch (cur.toggleKind) {
      case 'enable':
        emitIntent({ kind: 'extensionAction', op: 'enable', id: cur.id });
        return;
      case 'disable':
        emitIntent({ kind: 'extensionAction', op: 'disable', id: cur.id });
        return;
      case 'modelCancel':
        emitIntent({ kind: 'extensionAction', op: 'modelCancel', id: cur.id });
        return;
      case 'none':
        return;
    }
  }

  function removePlugin(): void {
    const cur = untrack(activeItem);
    if (cur === null || !cur.canRemove) return;
    const actionLabel = resolveRemoveButtonLabel(cur);
    const id = cur.id;
    const emitRemove = (): void => {
      emitIntent({ kind: 'extensionAction', op: 'remove', id });
    };
    if (overlay === undefined) {
      emitRemove();
      return;
    }
    overlay.openConfirm({
      title: actionLabel,
      message: `${actionLabel}「${cur.name}」并清理已安装的外部版本及其配置？`,
      confirmLabel: actionLabel,
      danger: true,
      onConfirm: emitRemove,
    });
  }

  function rollbackPlugin(): void {
    const cur = untrack(activeItem);
    if (cur === null || !cur.canRollback) return;
    const id = cur.id;
    const emitRollback = (): void => {
      emitIntent({ kind: 'extensionAction', op: 'rollback', id });
    };
    if (overlay === undefined) {
      emitRollback();
      return;
    }
    overlay.openConfirm({
      title: '回退版本',
      message: '切回上一个版本并恢复其参数？',
      confirmLabel: '回退版本',
      danger: false,
      onConfirm: emitRollback,
    });
  }

  function selectModel(modelId: string): void {
    const cur = untrack(activeItem);
    if (cur === null || cur.models === null || cur.enabled || cur.models.progress !== null) return;
    emitIntent({ kind: 'extensionAction', op: 'modelSelect', id: cur.id, model: modelId });
  }

  function removeSelectedModel(): void {
    const cur = untrack(activeItem);
    if (
      cur === null ||
      cur.models === null ||
      cur.enabled ||
      cur.models.progress !== null ||
      !cur.models.canRemoveModel
    ) {
      return;
    }
    const id = cur.id;
    const model = cur.models.selectedId;
    const modelName = cur.models.selectedName;
    const emitRemoveModel = (): void => {
      emitIntent({
        kind: 'extensionAction',
        op: 'modelRemove',
        id,
        model,
      });
    };
    if (overlay === undefined) {
      emitRemoveModel();
      return;
    }
    overlay.openConfirm({
      title: '移除所选模型',
      message: `移除 ${modelName} 的离线文件？下次使用时需要重新下载。`,
      confirmLabel: '移除',
      danger: true,
      onConfirm: emitRemoveModel,
    });
  }

  function importSelectedModel(): void {
    const cur = untrack(activeItem);
    if (
      cur === null ||
      cur.models === null ||
      cur.enabled ||
      cur.models.progress !== null ||
      cur.models.canRemoveModel
    ) {
      return;
    }
    emitIntent({
      kind: 'extensionAction',
      op: 'modelImport',
      id: cur.id,
      model: cur.models.selectedId,
    });
  }

  function reloadPlugin(): void {
    const cur = untrack(activeItem);
    if (cur === null) return;
    emitIntent({ kind: 'extensionAction', op: 'reload', id: cur.id });
  }

  function triggerControllerJob(): void {
    const cur = untrack(activeItem);
    const derived = untrack(controllerJob);
    if (cur === null || derived === null || derived.buttonLabel === null) return;
    emitIntent({
      kind: 'extensionAction',
      op: 'controllerJob',
      id: cur.id,
      cancel: derived.cancel,
    });
  }

  function runControllerCommand(actionKey: string): void {
    const cur = untrack(activeItem);
    if (cur === null || cur.controller === null) return;
    emitIntent({
      kind: 'extensionAction',
      op: 'controllerAction',
      id: cur.id,
      actionKey,
    });
  }

  function panelHit(hitIndex: number, mount: string, revision: number): void {
    const cur = untrack(activeItem);
    if (cur === null || !cur.enabled || !cur.connected || !cur.ready) return;
    const trimmedMount = typeof mount === 'string' ? mount.trim() : '';
    if (
      trimmedMount.length === 0 ||
      !Number.isSafeInteger(revision) ||
      revision < 0 ||
      !Number.isSafeInteger(hitIndex) ||
      hitIndex < 0
    ) {
      return;
    }
    emitIntent({
      kind: 'extensionAction',
      op: 'panelHit',
      id: cur.id,
      hitIndex,
      mount: trimmedMount,
      revision,
    });
  }

  function panelSlider(
    hitIndex: number,
    value: number,
    mount?: string,
    paramIndex?: number,
    revision?: number,
    dragContinue?: boolean,
  ): void {
    const cur = untrack(activeItem);
    if (cur === null || !cur.enabled || !cur.connected || !cur.ready) return;
    const panel = cur.panel;
    const resolvedMount = mount !== undefined && mount.length > 0 ? mount : readPanelMount(panel);
    const matchedHit = panel?.hits.find((h) => h.hitIndex === hitIndex && h.kind === 'slider');
    const rawParamIndex = paramIndex !== undefined ? paramIndex : matchedHit?.paramIndex;
    const resolvedParamIndex =
      rawParamIndex !== undefined && Number.isFinite(rawParamIndex) && rawParamIndex >= 0
        ? Math.floor(rawParamIndex)
        : undefined;
    const rawRev = revision !== undefined ? revision : panel?.revision;
    const resolvedRevision =
      rawRev !== undefined && Number.isSafeInteger(rawRev) && rawRev >= 0 ? rawRev : undefined;
    emitIntent({
      kind: 'extensionAction',
      op: 'panelSlider',
      id: cur.id,
      hitIndex,
      value: clampUnit(value),
      ...(resolvedMount !== undefined ? { mount: resolvedMount } : {}),
      ...(resolvedParamIndex !== undefined ? { paramIndex: resolvedParamIndex } : {}),
      ...(resolvedRevision !== undefined ? { revision: resolvedRevision } : {}),
      ...(dragContinue === true ? { dragContinue: true } : {}),
    });
  }

  function setPreset(presetIndex: number, presetLabel?: string): void {
    const cur = untrack(activeItem);
    if (cur === null || !cur.enabled || !cur.connected || !cur.ready) return;
    const explicit = presetLabel?.trim() ?? '';
    const preset =
      explicit.length > 0
        ? (cur.presets.find((p) => p.label.trim() === explicit) ??
          cur.presets.find((p) => p.index === presetIndex))
        : cur.presets.find((p) => p.index === presetIndex);
    const resolvedLabel = explicit.length > 0 ? explicit : (preset?.label.trim() ?? '');
    if (resolvedLabel.length === 0) return;
    emitIntent({
      kind: 'extensionAction',
      op: 'setPreset',
      id: cur.id,
      presetLabel: resolvedLabel,
    });
  }

  function setParam(index: number, normalizedValue: number, paramId?: string): void {
    const cur = untrack(activeItem);
    if (cur === null || !cur.enabled || !cur.connected || !cur.ready) return;
    const explicitId = paramId?.trim() ?? '';
    const param =
      explicitId.length > 0
        ? (cur.parameters.find((p) => p.id.trim() === explicitId) ??
          cur.parameters.find((p) => p.index === index))
        : cur.parameters.find((p) => p.index === index);
    const resolvedParamId = explicitId.length > 0 ? explicitId : (param?.id.trim() ?? '');
    if (resolvedParamId.length === 0) return;
    const value =
      param !== undefined && !param.isBoolean
        ? quantizeParamValue(normalizedValue, param.min, param.max, param.step)
        : clampUnit(normalizedValue);
    emitIntent({
      kind: 'extensionAction',
      op: 'setParam',
      id: cur.id,
      paramId: resolvedParamId,
      value,
    });
  }

  function runTask(taskId: string): void {
    const cur = untrack(activeItem);
    if (cur === null || !cur.enabled || !cur.connected || !cur.ready || cur.running) return;
    emitIntent({ kind: 'extensionAction', op: 'runTask', id: cur.id, taskId });
  }

  function selectGraphPreset(preset: string): void {
    const cur = untrack(activeItem);
    if (
      cur === null ||
      !cur.enabled ||
      !cur.connected ||
      !cur.ready ||
      cur.routing === null ||
      !cur.routing.ready
    ) {
      return;
    }
    emitIntent({ kind: 'extensionAction', op: 'graphPreset', id: cur.id, preset });
  }

  function graphOp(op: ExtensionGraphOpKind, value: string): void {
    const cur = untrack(activeItem);
    if (
      cur === null ||
      !cur.enabled ||
      !cur.connected ||
      !cur.ready ||
      cur.routing === null ||
      !cur.routing.ready
    ) {
      return;
    }
    const trimmed = value.trim();
    if (trimmed.length === 0) return;
    const limit = op === 'import' ? UI_INTENT_LIMITS.graphJson : UI_INTENT_LIMITS.folderName;
    if (countUnicodeChars(trimmed) > limit) return;
    emitIntent({
      kind: 'extensionAction',
      op: 'graphOp',
      id: cur.id,
      graphOp: op,
      value: trimmed,
    });
  }

  function openGraphMenu(anchor?: AnchorBoxTuple): void {
    const cur = untrack(activeItem);
    if (
      overlay === undefined ||
      cur === null ||
      !cur.enabled ||
      !cur.connected ||
      !cur.ready ||
      cur.routing === null ||
      !cur.routing.ready
    ) {
      return;
    }

    const pluginIdVal = cur.id;
    const activeName = cur.routing.active.trim();
    const savedScenes = cur.routing.saved.filter((name) => name.trim().length > 0);
    const items: MenuItemSpec[] = [];
    const actions: Array<() => void> = [];

    items.push({
      key: 'import',
      label: '粘贴场景 JSON',
      group: 0,
    });
    actions.push(() => {
      overlay.openInput({
        title: '粘贴场景 JSON',
        label: '输入或粘贴分轨场景 JSON',
        placeholder: '粘贴分轨场景 JSON',
        initialValue: '',
        confirmLabel: '导入',
        maxLength: UI_INTENT_LIMITS.graphJson,
        validate: (raw) => {
          const trimmed = raw.trim();
          if (trimmed.length === 0) return '请输入分轨场景 JSON';
          if (countUnicodeChars(trimmed) > UI_INTENT_LIMITS.graphJson) {
            return `内容不能超过 ${UI_INTENT_LIMITS.graphJson} 个字符`;
          }
          return null;
        },
        onSubmit: (raw) => {
          const trimmed = raw.trim();
          if (trimmed.length === 0) return;
          emitIntent({
            kind: 'extensionAction',
            op: 'graphOp',
            id: pluginIdVal,
            graphOp: 'import',
            value: trimmed,
          });
        },
      });
    });

    if (activeName.length > 0) {
      items.push({
        key: 'save',
        label: '保存当前场景',
        group: 0,
      });
      actions.push(() => {
        overlay.openInput({
          title: '保存当前场景',
          label: '场景名称（同名覆盖）',
          placeholder: '输入场景名称',
          initialValue: activeName,
          confirmLabel: '保存',
          maxLength: UI_INTENT_LIMITS.folderName,
          validate: (raw) => {
            const trimmed = raw.trim();
            if (trimmed.length === 0) return '请输入场景名称';
            if (countUnicodeChars(trimmed) > UI_INTENT_LIMITS.folderName) {
              return `名称不能超过 ${UI_INTENT_LIMITS.folderName} 个字符`;
            }
            return null;
          },
          onSubmit: (raw) => {
            const trimmed = raw.trim();
            if (trimmed.length === 0) return;
            emitIntent({
              kind: 'extensionAction',
              op: 'graphOp',
              id: pluginIdVal,
              graphOp: 'save',
              value: trimmed,
            });
          },
        });
      });
    }

    for (let i = 0; i < savedScenes.length; i++) {
      const scene = savedScenes[i]!;
      items.push({
        key: `restore:${scene}`,
        label: `应用 · ${scene}`,
        selected: scene === activeName,
        group: 1,
      });
      actions.push(() => {
        emitIntent({
          kind: 'extensionAction',
          op: 'graphOp',
          id: pluginIdVal,
          graphOp: 'restore',
          value: scene,
        });
      });

      items.push({
        key: `remove:${scene}`,
        label: `删除 · ${scene}`,
        danger: true,
        group: 1,
      });
      actions.push(() => {
        overlay.openConfirm({
          title: '删除场景',
          message: `删除场景「${scene}」？`,
          confirmLabel: '删除',
          danger: true,
          onConfirm: () => {
            emitIntent({
              kind: 'extensionAction',
              op: 'graphOp',
              id: pluginIdVal,
              graphOp: 'remove',
              value: scene,
            });
          },
        });
      });
    }

    overlay.openMenu({
      kind: 'popover',
      title: '管理分轨场景',
      items,
      anchor: anchor !== undefined ? sanitizeAnchorTuple(anchor) : DEFAULT_MENU_ANCHOR,
      onSelect: (index) => {
        actions[index]?.();
      },
    });
  }

  function moveOrder(delta: -1 | 1): void {
    const cur = untrack(activeItem);
    if (cur === null || !cur.enabled || cur.order === null) return;
    if (delta === -1 && !cur.order.canUp) return;
    if (delta === 1 && !cur.order.canDown) return;
    emitIntent({ kind: 'extensionAction', op: 'move', id: cur.id, delta });
  }

  function cancelTask(): void {
    const cur = untrack(activeItem);
    if (cur === null || !cur.running) return;
    emitIntent({ kind: 'extensionAction', op: 'cancel', id: cur.id });
  }

  if (initial !== undefined) {
    sync(initial, initialHostLoadFailure);
  } else if (initialHostLoadFailure !== undefined) {
    const normalized = normalizeLoadFailure(initialHostLoadFailure);
    if (normalized !== null) {
      loadFailureSig(normalized);
    }
  }

  return {
    pluginId,
    present,
    loading,
    loadFailure: loadFailureSig,
    mbx,
    item,
    activeItem,
    controlsReady,
    panelHits,
    statusText,
    frameInfo,
    panelErrorText,
    controllerJob,
    routingView,
    toggleButtonLabel,
    removeButtonLabel,
    sync,
    reset,
    retryLoad,
    refresh,
    toggleEnabled,
    removePlugin,
    rollbackPlugin,
    selectModel,
    removeSelectedModel,
    importSelectedModel,
    reloadPlugin,
    triggerControllerJob,
    runControllerCommand,
    panelHit,
    panelSlider,
    setPreset,
    setParam,
    runTask,
    selectGraphPreset,
    graphOp,
    openGraphMenu,
    moveOrder,
    cancelTask,
  };
}
