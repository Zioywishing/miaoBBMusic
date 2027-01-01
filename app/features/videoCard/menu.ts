// Each choice binds to the native item that opened the menu. The VM needs no
// video, account, part, cover, or author identifiers to decide what to show.
type Membership = boolean | null;
type LibraryCard = {
  op: 'library';
  source: 'local' | 'cloud' | 'later' | 'history';
  playable: boolean;
  queue: boolean;
  author: boolean;
  organize: boolean;
  remove: 'none' | 'folder' | 'localHistory' | 'cloudHistory' | 'later';
};
type Event =
  | LibraryCard
  | { op: 'pending' }
  | { op: 'later'; authenticated: Membership; present: Membership }
  | {
      op: 'menu';
      queue: boolean;
      author: boolean;
      authenticated: Membership;
      present: Membership;
      blocked: Membership;
      cachedPresent: Membership;
      cachedBlocked: Membership;
      laterFailed: boolean;
      blockFailed: boolean;
    };

type Choice =
  | 'next'
  | 'enqueue'
  | 'loginHint'
  | 'login'
  | 'add'
  | 'remove'
  | 'space'
  | 'block'
  | 'unblock'
  | 'disabled';

type MenuOption = {
  label: string;
  action: Choice | 'move' | 'copy' | 'delete';
  active: boolean;
  confirmPrefix?: string;
  confirmSuffix?: string;
};

function option(
  label: string,
  action: Choice | 'move' | 'copy' | 'delete',
  active = false,
  confirm?: { readonly confirmPrefix: string; readonly confirmSuffix: string },
): MenuOption {
  return confirm ? { label, action, active, ...confirm } : { label, action, active };
}

function later(present: boolean) {
  return present ? option('移出稍后再看', 'remove', true) : option('加入稍后再看', 'add');
}

function navigation(queue: boolean) {
  return queue ? [option('下一个播放', 'next'), option('加入播放队列', 'enqueue')] : [];
}
function creator(blocked: boolean) {
  return [
    option('前往 UP 主空间', 'space'),
    blocked
      ? option('取消屏蔽此 UP 主', 'unblock')
      : option('屏蔽此 UP 主', 'block', false, { confirmPrefix: '屏蔽「', confirmSuffix: '」？' }),
  ];
}
function libraryMenu(e: LibraryCard) {
  const items = [];
  if (e.playable) {
    items.push(...navigation(e.queue));
    if (e.source !== 'later') items.push(later(false));
    if (e.author) items.push(...creator(false));
  }
  if (e.organize) items.push(option('移至其他收藏夹', 'move'), option('复制到收藏夹', 'copy'));
  if (e.remove !== 'none') {
    const label = {
      folder: e.source === 'local' ? '从收藏夹移除' : '移出此收藏夹',
      later: '移出稍后再看',
      localHistory: '删除历史记录',
      cloudHistory: '删除云端历史',
    }[e.remove];
    items.push(option(label, 'delete'));
  }
  return { items };
}

export function tileMenuEvent(event: Event) {
  switch (event.op) {
    case 'library':
      return libraryMenu(event);
    case 'pending':
      return option('正在查询稍后再看…', 'disabled');
    case 'later':
      if (event.authenticated === false) return option('登录后查看稍后再看', 'login');
      // A detail action requires confirmed membership, even if a previous
      // menu on the same page already proposed an action for this video.
      return event.present === null
        ? option('稍后再看状态暂不可用', 'disabled')
        : later(event.present);
    case 'menu': {
      const buttons = [
        ...navigation(event.queue),
        event.authenticated === false
          ? option('加入稍后再看', 'loginHint')
          : later(event.present ?? event.cachedPresent ?? false),
      ];
      if (event.author) buttons.push(...creator(event.blocked ?? event.cachedBlocked ?? false));
      const notice =
        event.laterFailed && event.blockFailed
          ? '稍后再看和屏蔽状态暂不可用'
          : event.laterFailed
            ? '稍后再看状态暂不可用'
            : event.blockFailed
              ? '屏蔽状态暂不可用'
              : null;
      return { buttons, notice };
    }
  }
}
