// Each choice binds to the native item that opened the menu. The VM needs no
// video, account, part, cover, or author identifiers to decide what to show.
type Membership = boolean | null;
type Event =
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

function option(label: string, action: Choice, active = false) {
  return { label, action, active };
}

function later(present: boolean) {
  return present ? option('移出稍后再看', 'remove', true) : option('加入稍后再看', 'add');
}

export function tileMenuEvent(event: Event) {
  switch (event.op) {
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
      const buttons = [];
      if (event.queue) {
        buttons.push(option('下一个播放', 'next'), option('加入播放队列', 'enqueue'));
      }
      buttons.push(
        event.authenticated === false
          ? option('加入稍后再看', 'loginHint')
          : later(event.present ?? event.cachedPresent ?? false),
      );
      if (event.author) {
        buttons.push(option('前往 UP 主空间', 'space'));
        buttons.push(
          (event.blocked ?? event.cachedBlocked ?? false)
            ? option('取消屏蔽此 UP 主', 'unblock')
            : option('屏蔽此 UP 主', 'block'),
        );
      }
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
