import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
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
  PluginModelItemProjection,
  PluginModelsProjection,
  PluginOrderProjection,
  PluginPanelHitProjection,
  PluginPanelProjection,
  PluginParamProjection,
  PluginPresetProjection,
  PluginPreviewProjection,
  PluginRoutingPresetProjection,
  PluginRoutingProjection,
  PluginTaskProjection,
  PluginsCatalogProjection,
} from '../../contracts/m2';
import { emitUiIntent, type UiIntentEmitter } from '../../native/uiIntents';

export type {
  PluginCatalogItemProjection,
  PluginControllerCommandProjection,
  PluginControllerJobProjection,
  PluginControllerProjection,
  PluginDetailItemProjection,
  PluginDetailProjection,
  PluginModelItemProjection,
  PluginModelsProjection,
  PluginOrderProjection,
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

const EMPTY_CATALOG_ITEMS: readonly PluginCatalogItemProjection[] = Object.freeze([]);
const EMPTY_PANEL_HITS: readonly PluginPanelHitProjection[] = Object.freeze([]);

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
  if (!Number.isFinite(value) || value <= 0) return 0;
  if (value >= 1) return 1;
  return value;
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
    a.sizeLabel === b.sizeLabel &&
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

function sameArray<T>(
  a: readonly T[],
  b: readonly T[],
  eq: (left: T, right: T) => boolean,
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (left === undefined || right === undefined || !eq(left, right)) {
      return false;
    }
  }
  return true;
}

function sameModelItem(a: PluginModelItemProjection, b: PluginModelItemProjection): boolean {
  return (
    a.id === b.id &&
    a.name === b.name &&
    a.sizeMbText === b.sizeMbText &&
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
    sameArray(a.items, b.items, sameModelItem)
  );
}

function sameControllerJob(
  a: PluginControllerJobProjection | null,
  b: PluginControllerJobProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.text === b.text &&
    a.failed === b.failed &&
    a.running === b.running &&
    a.buttonLabel === b.buttonLabel &&
    a.cancel === b.cancel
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
    sameArray(a.commands, b.commands, sameControllerCommand)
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
  const raw = (panel as PluginPanelProjection & { readonly mount?: unknown }).mount;
  return typeof raw === 'string' && raw.length > 0 ? raw : undefined;
}

function samePanel(a: PluginPanelProjection | null, b: PluginPanelProjection | null): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.state === b.state &&
    a.error === b.error &&
    a.height === b.height &&
    readPanelMount(a) === readPanelMount(b) &&
    a.revision === b.revision &&
    sameArray(a.hits, b.hits, samePanelHit)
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
    a.displayText === b.displayText &&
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
  return a.id === b.id && a.label === b.label && a.active === b.active;
}

function sameRouting(
  a: PluginRoutingProjection | null,
  b: PluginRoutingProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.ready === b.ready &&
    a.activeLabel === b.activeLabel &&
    sameArray(a.presets, b.presets, sameRoutingPreset)
  );
}

function sameOrder(a: PluginOrderProjection | null, b: PluginOrderProjection | null): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.index === b.index && a.count === b.count && a.canUp === b.canUp && a.canDown === b.canDown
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
    a.statusText === b.statusText &&
    a.frameInfo === b.frameInfo &&
    a.hasPanel === b.hasPanel &&
    a.taskResultText === b.taskResultText &&
    sameModels(a.models, b.models) &&
    sameController(a.controller, b.controller) &&
    samePanel(a.panel, b.panel) &&
    sameArray(a.presets, b.presets, samePreset) &&
    sameArray(a.parameters, b.parameters, sameParam) &&
    sameArray(a.tasks, b.tasks, sameTask) &&
    sameRouting(a.routing, b.routing) &&
    sameOrder(a.order, b.order)
  );
}

// ---------------------------------------------------------------------------
// 1. Plugins Catalog Store
// ---------------------------------------------------------------------------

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
  retry(phase?: LoadFailurePhase): void;
  importPackage(): void;
  refresh(): void;
  installPreview(): void;
  deferPreview(): void;
  discardPreview(): void;
  openPlugin(item: PluginCatalogItemProjection): void;
}

export function createPluginsCatalogStore(
  emitIntent: UiIntentEmitter = emitUiIntent,
  initial?: PluginsCatalogStoreInput | null,
  initialHostLoadFailure?: LoadFailure | null,
): PluginsCatalogStore {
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
      if (!sameArray(untrack(items), next.items, sameCatalogItem)) {
        items(next.items.length === 0 ? EMPTY_CATALOG_ITEMS : next.items.slice());
      }
    });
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

export interface PluginDetailStore {
  readonly pluginId: Accessor<string>;
  readonly present: Accessor<boolean>;
  readonly loading: Accessor<boolean>;
  readonly mbx: Accessor<boolean>;
  readonly item: Accessor<PluginDetailItemProjection | null>;
  readonly activeItem: Accessor<PluginDetailItemProjection | null>;
  readonly controlsReady: Accessor<boolean>;
  readonly panelHits: Accessor<readonly PluginPanelHitProjection[]>;
  sync(input: PluginDetailProjection | null | undefined): void;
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
  panelHit(hitIndex: number, mount?: string, revision?: number): void;
  panelSlider(hitIndex: number, value: number, mount?: string, paramIndex?: number): void;
  setPreset(presetIndex: number, presetLabel?: string): void;
  setParam(index: number, normalizedValue: number, paramId?: string): void;
  runTask(taskId: string): void;
  selectGraphPreset(preset: string): void;
  openGraphMenu(): void;
  moveOrder(delta: -1 | 1): void;
  cancelTask(): void;
}

export function createPluginDetailStore(
  emitIntent: UiIntentEmitter = emitUiIntent,
  initial?: PluginDetailProjection | null,
): PluginDetailStore {
  const pluginId = signal('');
  const present = signal(false);
  const loading = signal(true);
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

  function sync(input: PluginDetailProjection | null | undefined): void {
    const next = input ?? EMPTY_PLUGIN_DETAIL;
    batch(() => {
      if (untrack(pluginId) !== next.pluginId) pluginId(next.pluginId);
      if (untrack(present) !== next.present) present(next.present);
      if (untrack(loading) !== next.loading) loading(next.loading);
      if (untrack(mbx) !== next.mbx) mbx(next.mbx);
      if (!sameDetailItem(untrack(item), next.item)) {
        item(next.item);
      }
    });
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
    emitIntent({ kind: 'extensionAction', op: 'remove', id: cur.id });
  }

  function rollbackPlugin(): void {
    const cur = untrack(activeItem);
    if (cur === null || !cur.canRollback) return;
    emitIntent({ kind: 'extensionAction', op: 'rollback', id: cur.id });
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
    emitIntent({
      kind: 'extensionAction',
      op: 'modelRemove',
      id: cur.id,
      model: cur.models.selectedId,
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
    const job = cur?.controller?.job;
    if (cur === null || job == null || job.buttonLabel === null) return;
    emitIntent({
      kind: 'extensionAction',
      op: 'controllerJob',
      id: cur.id,
      cancel: job.cancel,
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

  function panelHit(hitIndex: number, mount?: string, revision?: number): void {
    const cur = untrack(activeItem);
    if (cur === null || !cur.enabled || !cur.connected || !cur.ready) return;
    const panel = cur.panel;
    const resolvedMount = mount !== undefined && mount.length > 0 ? mount : readPanelMount(panel);
    const resolvedRevision =
      revision !== undefined && Number.isFinite(revision) && revision >= 0
        ? Math.floor(revision)
        : panel !== null &&
            panel.state === 'ready' &&
            Number.isFinite(panel.revision) &&
            panel.revision >= 0
          ? Math.floor(panel.revision)
          : undefined;
    emitIntent({
      kind: 'extensionAction',
      op: 'panelHit',
      id: cur.id,
      hitIndex,
      ...(resolvedMount !== undefined ? { mount: resolvedMount } : {}),
      ...(resolvedRevision !== undefined ? { revision: resolvedRevision } : {}),
    });
  }

  function panelSlider(hitIndex: number, value: number, mount?: string, paramIndex?: number): void {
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
    emitIntent({
      kind: 'extensionAction',
      op: 'panelSlider',
      id: cur.id,
      hitIndex,
      value: clampUnit(value),
      ...(resolvedMount !== undefined ? { mount: resolvedMount } : {}),
      ...(resolvedParamIndex !== undefined ? { paramIndex: resolvedParamIndex } : {}),
    });
  }

  function setPreset(presetIndex: number, presetLabel?: string): void {
    const cur = untrack(activeItem);
    if (cur === null || !cur.enabled || !cur.connected || !cur.ready) return;
    const preset =
      presetLabel !== undefined && presetLabel.length > 0
        ? (cur.presets.find((p) => p.label === presetLabel) ??
          cur.presets.find((p) => p.index === presetIndex))
        : cur.presets.find((p) => p.index === presetIndex);
    const resolvedLabel =
      presetLabel !== undefined && presetLabel.length > 0
        ? presetLabel
        : preset !== undefined && preset.label.length > 0
          ? preset.label
          : undefined;
    emitIntent({
      kind: 'extensionAction',
      op: 'setPreset',
      id: cur.id,
      presetIndex: preset?.index ?? presetIndex,
      ...(resolvedLabel !== undefined ? { presetLabel: resolvedLabel } : {}),
    });
  }

  function setParam(index: number, normalizedValue: number, paramId?: string): void {
    const cur = untrack(activeItem);
    if (cur === null || !cur.enabled || !cur.connected || !cur.ready) return;
    const param =
      paramId !== undefined && paramId.length > 0
        ? (cur.parameters.find((p) => p.id === paramId) ??
          cur.parameters.find((p) => p.index === index))
        : cur.parameters.find((p) => p.index === index);
    const value =
      param !== undefined && !param.isBoolean
        ? quantizeParamValue(normalizedValue, param.min, param.max, param.step)
        : clampUnit(normalizedValue);
    const resolvedParamId =
      paramId !== undefined && paramId.length > 0
        ? paramId
        : param !== undefined && param.id.length > 0
          ? param.id
          : undefined;
    emitIntent({
      kind: 'extensionAction',
      op: 'setParam',
      id: cur.id,
      index: param?.index ?? index,
      value,
      ...(resolvedParamId !== undefined ? { paramId: resolvedParamId } : {}),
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

  function openGraphMenu(): void {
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
    emitIntent({ kind: 'extensionAction', op: 'openGraphMenu', id: cur.id });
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
    sync(initial);
  }

  return {
    pluginId,
    present,
    loading,
    mbx,
    item,
    activeItem,
    controlsReady,
    panelHits,
    sync,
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
    openGraphMenu,
    moveOrder,
    cancelTask,
  };
}
