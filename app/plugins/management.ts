export interface Target {
  id: string;
  revision: string;
}
interface Item extends Target {
  name: string;
  kind?: string;
  signed?: boolean;
  native?: boolean;
  controller?: boolean;
  enabled?: boolean;
  error?: boolean;
  ready?: boolean;
  window?: boolean;
  pcm?: boolean;
  effect?: boolean;
  bundled?: boolean;
  rollback?: boolean;
  hasBuiltin?: boolean;
  running?: boolean;
  transferring?: boolean;
  selectedModel?: string;
  models?: { id: string; local: boolean; name: string; mb: string }[];
  presets?: string[];
  saved?: string[];
  routed?: boolean;
}
interface Preview extends Target {
  signerChanged?: boolean;
  native?: boolean;
  effect?: boolean;
}
export type Catalog = {
  type: 'catalog';
  items: Item[];
  preview?: Preview | null;
  scanned: boolean;
  complete: boolean;
  loading: boolean;
  failed: boolean;
  // The Android command can acknowledge while the scanner is still working.
  removal?: { target: Target; currentPage: boolean } | null;
};
export type Surface = {
  type: 'surface';
  page: string;
  detail: string;
  drawer: string;
  parent: boolean;
  closing: boolean;
  blocked: boolean;
};
export type Action = {
  type: 'action';
  method: string;
  page: string;
  shown: boolean;
  item?: Item | null;
  preview?: Preview | null;
  target: Target;
  confirmed?: string;
  loading?: boolean;
  pending?: boolean;
  playing?: boolean;
  model?: string;
  delta?: number;
  op?: string;
  preset?: string;
  message?: boolean;
  value?: number;
  replacingWindow?: boolean;
};

function same(a: Target | null | undefined, b: Target) {
  return !!a && !!b.id && !!b.revision && a.id === b.id && a.revision === b.revision;
}

function describe(item: Item, replacing: boolean) {
  const current = item.models?.find((m) => m.id === item.selectedModel);
  const status = item.error
    ? '需要检查'
    : item.transferring
      ? '下载中'
      : item.running
        ? '处理中'
        : item.ready
          ? '已启用'
          : item.enabled
            ? '连接中'
            : '未启用';
  const button = item.transferring ? '取消' : item.enabled ? '停用' : '启用';
  const toggle = item.transferring ? 'modelCancel' : item.enabled ? 'disable' : 'enable';
  const trust =
    item.window && replacing
      ? '启用后将替换当前分轨效果。原生插件可访问应用私有数据，确认信任并启用？'
      : item.effect
        ? '此音效会处理播放音频，插件代码以应用权限运行。确认信任并启用？'
        : item.native
          ? '此插件含原生代码，可联网并访问应用私有数据。确认信任来源并启用？'
          : '此插件可读取播放状态、控制播放器和联网。确认信任来源并启用？';
  const enable =
    current && !current.local
      ? `将从插件指定的来源下载 ${current.name}（${current.mb} MB）。${trust}`
      : trust;
  const label = item.hasBuiltin ? '恢复内置版' : '移除插件';
  const kind = item.window
    ? '分轨'
    : item.pcm
      ? '实时音效'
      : item.kind === 'task'
        ? '后台任务'
        : item.kind === 'service'
          ? '插件服务'
          : item.kind === 'video'
            ? '视频处理'
            : '播放控制';
  return {
    kind,
    origin: item.bundled ? '内置' : item.signed ? '已签名' : '本地',
    page: 'plugin',
    drawer: 'extension',
    status,
    button,
    toggle,
    enable,
    label,
    remove: item.bundled ? '' : `${label}「${item.name}」并清理已安装的外部版本及其配置？`,
    rollback: item.rollback ? '切回上一个版本并恢复其参数？' : '',
    modelRemove: current?.local ? `移除 ${current.name} 的离线文件？下次使用时需要重新下载。` : '',
  };
}
function previewView(p: Preview, replace: boolean) {
  return {
    replace,
    warning: p.signerChanged
      ? '作者签名已变化。请核实来源，继续会替换当前版本并停用原有实例。'
      : p.effect
        ? '音效将处理播放音频。请确认来源可信，安装后需单独启用。'
        : p.native
          ? '含原生代码，启用后可能读取应用私有数据。只安装可信来源。'
          : '脚本可控制播放。安装后需单独启用。',
    confirm: p.signerChanged ? '确认更换作者签名并替换当前插件？' : '',
  };
}
export function catalog(e: Catalog) {
  const complete = e.scanned && e.complete;
  const replacing = e.items.some((i) => i.enabled && i.window);
  const request = e.removal;
  const wait = !!request?.currentPage && !e.failed && (e.loading || !complete);
  const back =
    !!request?.currentPage && !wait && !e.failed && !e.items.some((i) => same(i, request.target));
  return {
    complete,
    wait,
    back,
    preview: e.preview
      ? previewView(
          e.preview,
          e.items.some((i) => i.id === e.preview?.id),
        )
      : null,
    items: Object.fromEntries(e.items.map((i) => [i.id, describe(i, replacing)])),
  };
}

export function surface(e: Surface) {
  const drawer = e.drawer === 'extension';
  const detail = e.page === 'plugin';
  return {
    load: detail ? 'state' : e.page === 'plugins' ? 'refresh' : null,
    panel: drawer || e.parent || e.closing ? 'drawer' : detail && e.detail ? 'detail' : null,
    interactive: drawer || (!e.blocked && !e.closing && detail && !!e.detail),
  };
}

const stale = { op: 'reject', error: '插件版本已变，请重新打开。', refresh: true };
const busy = { op: 'reject', error: '请先完成当前插件操作' };
const invalid = { op: 'reject', error: '插件操作已失效，请刷新后重试' };
const send = { op: 'send' };
export function action(e: Action) {
  const { method, item, preview, target } = e;
  if (method === 'refresh') return { op: 'refresh' };
  if (e.pending) return busy;
  if (['import', 'install', 'discard', 'defer'].includes(method)) {
    if (e.page !== 'plugins') return invalid;
    if (e.loading) return busy;
    if (method === 'import') return preview ? busy : send;
    if (!preview || !same(preview, target)) return stale;
    if (method === 'discard') return send;
    if (preview.signerChanged && e.confirmed !== previewView(preview, !!item).confirm) return stale;
    if (method === 'defer') return item ? { op: e.playing ? 'defer' : 'install' } : stale;
    return send;
  }
  if (!item || !same(item, target)) return stale;
  if (method === 'open') return { op: 'drawer' };
  if (method === 'controller') {
    return item.enabled && item.controller && (!e.message || e.shown) ? { op: 'invoke' } : invalid;
  }

  if (method === 'remove' || method === 'rollback') {
    if (e.loading || preview) return busy;
    const prompt = describe(item, !!e.replacingWindow)[method];
    if (!prompt || prompt !== e.confirmed) return stale;
    return e.page === 'plugins' || (e.page === 'plugin' && e.shown) ? { op: 'change' } : invalid;
  }
  if (!e.shown) return invalid;
  if (method === 'reload') return item.enabled ? { op: 'reload' } : invalid;
  if (method === 'modelCancel') return item.transferring ? send : invalid;
  if (method === 'disable') return item.enabled ? send : invalid;
  if (method === 'enable' || method.startsWith('model')) {
    if (e.loading || item.transferring || preview) return busy;
    if (item.enabled) return invalid;
    const view = describe(item, !!e.replacingWindow);
    if (method === 'enable') return e.confirmed === view.enable ? { op: 'enable' } : stale;
    const model = item.models?.find((m) => m.id === e.model);
    if (!model) return invalid;
    if (method === 'modelSelect') return send;
    if (model.id !== item.selectedModel) return stale;
    if (method === 'modelImport') return model.local ? invalid : send;
    if (method === 'modelRemove' && model.local && e.confirmed === view.modelRemove) return send;
    return invalid;
  }
  if (!item.enabled) return invalid;
  if (method === 'cancel') return item.running ? send : invalid;
  if (!item.ready) return invalid;
  switch (method) {
    case 'run':
      return item.running ? busy : send;
    case 'set':
      return Number.isFinite(e.value)
        ? { op: 'set', value: Math.min(1, Math.max(0, e.value!)) }
        : invalid;
    case 'setMany':
    case 'resetParameters':
      return send;
    case 'move':
      return item.pcm && (e.delta === 1 || e.delta === -1) ? send : invalid;
    case 'graph':
      if (!item.window || !e.preset?.trim()) return invalid;
      switch (e.op) {
        case 'preset':
          return e.preset === 'dry' || item.presets?.includes(e.preset) ? send : invalid;
        case 'restore':
        case 'remove':
          return item.saved?.includes(e.preset) ? send : invalid;
        case 'save':
          return item.routed ? send : invalid;
        case 'import':
          return send; // Native graph parser validates the original bytes.
        default:
          return invalid;
      }
    default:
      return invalid;
  }
}

export type Lifecycle =
  | { type: 'activation'; pending: boolean; ok: boolean }
  | { type: 'playbackBoundary'; loading: boolean; complete: boolean; pending: boolean };

export function lifecycle(e: Lifecycle) {
  if (e.type === 'activation') {
    if (!e.pending) return { op: 'ignore' };
    // The platform owns the transaction. Only its probationary revision can
    // be committed or rolled back by this first activation receipt.
    return e.ok
      ? { op: 'commit' }
      : { op: 'recover', message: '新版插件未通过启动检查，请检查回退结果' };
  }
  return e.pending
    ? { op: 'ignore' }
    : e.complete && !e.loading
      ? { op: 'install' }
      : { op: 'reject', error: '插件清单正在更新，请重新确认安装' };
}
