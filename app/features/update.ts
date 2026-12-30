import { computed, signal } from '@lim/signals-runtime';
// No package URL, file path, installation authority or unverified file enters
// this reducer. The native controller matches request ids before delivery.
type Stage = 'available' | 'downloading' | 'installing' | 'ready' | 'failed';
type Input =
  | { type: 'start'; stage: Stage; canInstall: boolean }
  | { type: 'check'; busy: boolean; fixture: boolean }
  | {
      type: 'result';
      status: 'Launched' | 'NeedsPermission' | 'Cancelled' | 'Failed';
      message: string | null;
      verified: boolean;
    };

export function updateEvent(event: Input) {
  switch (event.type) {
    case 'check':
      if (event.busy) return { action: 'ignore' };
      return event.fixture
        ? { action: 'notice', message: '测试模式已禁用在线检查更新' }
        : { action: 'check' };
    case 'start':
      if (!event.canInstall) return { action: 'browser' };
      if (event.stage === 'downloading' || event.stage === 'installing')
        return { action: 'ignore' };
      return { action: event.stage === 'ready' ? 'install' : 'download' };
    case 'result': {
      const keep = event.status === 'Launched';
      switch (event.status) {
        case 'Launched':
          return {
            action: event.verified ? 'ready' : 'ignore',
            keep,
            message: '已拉起系统安装界面，如未弹出可点「继续安装」',
          };
        case 'Cancelled':
          return {
            action: event.verified ? 'ready' : 'ignore',
            keep,
            message: '已取消安装，可点击「继续安装」重试',
          };
        case 'NeedsPermission':
          return {
            action: event.verified ? 'ready' : 'failed',
            keep,
            notice: '请先允许安装未知应用',
            message: event.message ?? '请在系统设置中允许安装未知应用，返回后点「继续安装」',
          };
        case 'Failed':
          return {
            action: 'failed',
            keep,
            message: event.message ?? '无法拉起系统安装，请改用浏览器下载',
          };
      }
    }
  }
}

type Metadata = {
  type: 'view';
  canInstall: boolean;
  version: string;
  commit: string;
  size: string;
};

function actions(stage: Stage, install: boolean) {
  const meter = stage === 'downloading',
    launching = stage === 'installing';
  const busy = meter || launching;
  const status =
    stage === 'available'
      ? null
      : meter
        ? { kind: 'meter', height: 44, offset: 0, text: '正在下载安装包…' }
        : launching
          ? { kind: 'hint', height: 30, offset: 4, text: '正在校验并拉起系统安装界面…' }
          : stage === 'ready'
            ? { kind: 'hint', height: 44, offset: 0, text: '安装包已就绪，点击继续安装' }
            : { kind: 'error', height: 44, offset: 0, text: '无法下载更新' };
  return {
    blockDismiss: busy,
    status,
    primary: busy
      ? null
      : stage === 'ready'
        ? '继续安装'
        : stage === 'failed'
          ? '重试'
          : install
            ? '立即更新'
            : '前往下载',
    secondary: install || busy ? '取消' : '关闭',
    browser: install ? '浏览器打开' : null,
  };
}

type Receipt =
  | Metadata
  | { type: 'checked'; id: number; available: boolean }
  | { type: 'show' | 'close' | 'dispose' }
  | { type: 'downloaded'; id: number; verified: boolean }
  | { type: 'begin'; canInstall: boolean }
  | { type: 'installation'; id: number }
  | ({ id: number } & Extract<Input, { type: 'result' }>)
  | { type: 'check'; fixture: boolean };

// A download grants one installation attempt. Only the verified file handle
// may be reused after the system sends a permission or cancellation result.
export function createUpdater() {
  let next = 0;
  let checking: number | undefined;
  let download: number | undefined;
  let installer: number | undefined;
  const stage = signal<Stage | undefined>(undefined);
  const availableActions = computed(() => {
    const active = stage();
    return active && { installer: actions(active, true), link: actions(active, false) };
  });
  return (e: Receipt) => {
    switch (e.type) {
      case 'view': {
        const buttons = availableActions();
        if (!buttons) return null;
        const hash = e.version.includes('-beta') && e.commit ? ' (' + e.commit + ')' : '';
        return {
          title: '发现新版本 v' + e.version + hash,
          meta: '安装包 ' + e.size + ' · ' + (e.canInstall ? 'ARM64' : '前往浏览器下载'),
          fallback: '本次更新包含问题修复与体验改进。',
          ...(e.canInstall ? buttons.installer : buttons.link),
        };
      }
      case 'dispose':
        checking = download = installer = undefined;
        stage(undefined);
        return null;
      case 'close':
        download = installer = undefined;
        stage(undefined);
        return null;
      case 'show':
        download = installer = undefined;
        stage('available');
        return null;
      case 'check': {
        const plan = updateEvent({ ...e, busy: checking !== undefined });
        if (plan.action !== 'check') return plan;
        checking = ++next;
        return { action: 'check', id: checking };
      }
      case 'checked':
        if (checking !== e.id) return false;
        checking = undefined;
        if (e.available) stage('available');
        return true;
      case 'begin': {
        const current = stage();
        if (!current) return { action: 'ignore' };
        const plan = updateEvent({ type: 'start', stage: current, canInstall: e.canInstall });
        if (plan.action === 'download') {
          stage('downloading');
          download = ++next;
          return { action: 'download', id: download };
        }
        if (plan.action === 'install') {
          installer = undefined;
          stage('installing');
        }
        return plan;
      }
      case 'downloaded':
        if (e.id !== download || stage() !== 'downloading') return false;
        download = undefined;
        stage(e.verified ? 'installing' : 'failed');
        return true;
      case 'installation':
        if (stage() !== 'installing' || installer !== undefined) return false;
        installer = e.id;
        return true;
      case 'result': {
        if (e.id !== installer) return { action: 'ignore' };
        const plan = updateEvent(e);
        if (!('keep' in plan && plan.keep)) installer = undefined;
        if (plan.action === 'ready' || plan.action === 'failed') stage(plan.action);
        return plan;
      }
    }
  };
}
