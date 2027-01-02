// No package URL, file path, installation authority or unverified file enters
// this reducer. The native controller matches request ids before delivery.
export type Stage = 'available' | 'downloading' | 'installing' | 'ready' | 'failed';
export type Input =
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
