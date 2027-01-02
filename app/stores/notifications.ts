import { signal } from '@lim/signals-runtime';
export function closeOverlay(e: {
  open: boolean;
  update: boolean;
  parent: boolean;
  playing: boolean;
  animate: boolean;
  reduced: boolean;
}) {
  if (!e.open) return { mode: e.animate ? 'keep' : 'cancel', abort: false };
  return {
    mode: e.parent && e.playing ? 'restore' : e.animate && !e.reduced ? 'animate' : 'cancel',
    abort: e.update,
  };
}

type Kind = 'input' | 'confirm' | 'menu' | 'drawer' | 'update';
const notices = {
  watchAndBlockUnavailable: '稍后再看和屏蔽状态暂不可用',
  watchUnavailable: '稍后再看状态暂不可用',
  blockUnavailable: '屏蔽状态暂不可用',
  followingFailed: '关注列表加载失败，点按关注可重试',
  pageExpired: '页面已失效',
  invalidRefresh: '刷新序号无效',
  saveBusy: '上一项操作正在保存，请稍候再试',
  timerEnded: '定时播放已结束',
  liveOptionExpired: '直播选项已失效，请重新选择',
  queued: '已加入播放队列',
  queuedNext: '已设为下一个播放',
  noVideoFrame: '当前没有可截取的视频画面',
  screenshotEncode: '截图编码失败，请重试',
  screenshotSave: '无法保存截图，请检查剩余空间后重试',
  screenshotMemory: '截图所需内存不足',
  screenshotRead: '无法读取视频画面，请重试',
  audioScreenshot: '纯音频模式暂不支持截帧',
  fileOperationBusy: '请先完成当前文件操作',
  undo: '撤回',
} as const;

type NoticeEvent =
  | { code: keyof typeof notices | 'saveUncertain'; detail?: string }
  | {
      code:
        | 'operationRestored'
        | 'screenshotSaved'
        | 'blockedAuthor'
        | 'retryPrompt'
        | 'unavailableAction';
      detail: string;
    };

function eventText(event: NoticeEvent): string {
  const { code, detail } = event;
  switch (code) {
    case 'saveUncertain':
      return detail ? `保存结果待确认，${detail}` : '保存结果待确认';
    case 'operationRestored':
      return `操作失败，已恢复：${detail}`;
    case 'screenshotSaved':
      return `截图已保存至 ${detail}`;
    case 'blockedAuthor':
      return `已屏蔽 UP 主「${detail}」`;
    case 'retryPrompt':
      return `${detail}。重试？`;
    case 'unavailableAction':
      return `无法执行操作 ${detail}`;
    default:
      return notices[code];
  }
}

type Request =
  | { op: 'menu' }
  | { op: 'show'; kind: Kind; capture: boolean; section?: string }
  | { op: 'take' | 'forgetParent' | 'dispose' }
  | { op: 'close'; animate: boolean; reduced: boolean; playing: boolean }
  | { op: 'offer'; lifetime: number }
  | { op: 'eventText'; event: NoticeEvent }
  | { op: 'notify'; event?: NoticeEvent }
  | { op: 'expire' | 'activate' | 'dismiss'; ticket: number; elapsed?: boolean };

// Text, platform resources and action payloads stay attached to ticketed native
// objects. Notifications and modal navigation are independent state machines.
export function createOverlays(drawer?: (section: string | undefined) => void) {
  const modal = signal<Kind | null>(null);
  let presentation = 0;
  let parent = false;
  let section: string | undefined;
  let next = 0,
    menu = 0;
  let message: { kind: 'toast' | 'action'; ticket: number } | null = null;
  const accept = (e: Request) => {
    switch (e.op) {
      case 'menu':
        return ++menu;
      case 'show': {
        if (e.kind === 'drawer') section = e.section ?? 'hub';
        const capture = e.capture && modal() === 'drawer';
        parent = capture || (parent && e.kind !== 'drawer');
        presentation++;
        modal(e.kind);
        return { capture };
      }
      case 'forgetParent':
        parent = false;
        return null;
      case 'take':
        modal(null);
        return null;
      case 'close': {
        const decision = closeOverlay({
          ...e,
          open: modal() !== null,
          update: modal() === 'update',
          parent,
        });
        if (modal()) parent = false;
        modal(null);
        return decision;
      }
      case 'eventText':
        return eventText(e.event);
      case 'offer':
      case 'notify': {
        const ticket = ++next;
        message = { ticket, kind: e.op === 'offer' ? 'action' : 'toast' };
        const lifetime = e.op === 'offer' ? e.lifetime : 3000;
        return e.op === 'notify' && e.event
          ? { ticket, lifetime, text: eventText(e.event) }
          : { ticket, lifetime };
      }
      case 'dismiss':
      case 'expire':
      case 'activate': {
        if (e.ticket !== message?.ticket) return false;
        const allow = e.op !== 'activate' || (message.kind === 'action' && !e.elapsed);
        message = null;
        return allow;
      }
      case 'dispose':
        modal(null);
        message = null;
        parent = false;
        return null;
    }
  };
  const dispatch = (e: Request) => {
    const result = accept(e);
    if (
      e.op === 'show' ||
      e.op === 'take' ||
      e.op === 'close' ||
      e.op === 'forgetParent' ||
      e.op === 'dispose'
    )
      drawer?.(modal() === 'drawer' || parent ? section : undefined);
    return result;
  };
  // The identity survives a closing animation. A replacement gets its own
  // scope even when both prompts have identical text, size and affordances.
  return Object.assign(dispatch, { presentation: () => presentation });
}
