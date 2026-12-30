import { computed, signal } from '@lim/signals-runtime';
import { discussionEvent, type DiscussionEvent } from './requests';

type Social<T extends DiscussionEvent['type']> = Extract<DiscussionEvent, { type: T }>;
type Address = Omit<Social<'draft'>, 'type' | 'save' | 'text'>;
type Lane = 'focus' | 'thread';
type Page = { page: number; more: boolean };
type Event =
  | Social<'focus'>
  | (Omit<Social<'focused'>, 'failed' | 'missing'> & Page)
  | { type: 'readError'; lane: Lane; markers: string[] }
  | { type: 'thread'; address: Address }
  | { type: 'back' | 'leave' | 'sendFailed' }
  | { type: 'replies'; append: boolean }
  | ({ type: 'replyPage'; append: boolean; incoming: string[] } & Page)
  | { type: 'begin'; address: Address; grid: boolean }
  | { type: 'close'; save: boolean; text: boolean }
  | Omit<Social<'send'>, 'root' | 'parent'>
  | (Social<'posted'> & { sending: boolean })
  | {
      type: 'changed';
      remove: boolean;
      id: string;
      focus: string;
      focusChild: boolean;
      threadChild: boolean;
      main: boolean;
      standalone: boolean;
    };

type Read = {
  page: number;
  pageSize: number;
  read: { timeoutMs: number; retryMs: number };
};
type Thread = Page & { root: string; ids: Set<string> };

function decide(event: DiscussionEvent) {
  const plan = discussionEvent(event);
  if (plan === null) return null;
  if (typeof plan !== 'object' || Array.isArray(plan)) throw new Error('无效的讨论决策');
  return plan;
}

function address(a: Address) {
  if (!a.oid && !a.video && !a.aid) throw new Error('缺少讨论目标');
  const root = a.root || a.parent;
  const parent = a.parent || root;
  const plan = decide({ ...a, type: 'draft', root, parent, save: false, text: false });
  if (!plan || plan.keep === undefined) throw new Error('无效的草稿目标');
  return { key: plan.key, root, parent, address: { ...a, root, parent } };
}

function failure(markers: string[]) {
  const matches = (...keys: string[]) => keys.some((key) => markers.includes(key));
  if (matches('12006', '-404', '12022', '没有该评论', '不存在', '已删除')) return 'missing';
  if (matches('429', '403', '412', '-352', '风控', '频繁', '登录', '拒绝', '关闭评论', '游标'))
    return 'stop';
  return matches(
    'timeout',
    'timed out',
    '超时',
    'connection reset',
    'connection closed',
    '502 bad gateway',
    '503 service unavailable',
    '504 gateway timeout',
  )
    ? 'retry'
    : 'stop';
}

// One instance per main VM. Native snapshots retain IME text, byte offsets and
// render resources. Only the controller selects, restores or releases a snapshot.
export function createComposer() {
  type Draft = ReturnType<typeof address>;
  const drafts = new Map<string, Draft>();
  let editing: Draft | undefined;
  const transmission = signal<'idle' | 'sending' | 'failed'>('idle');
  const delivery = computed(() => ({
    sending: transmission() === 'sending',
    failed: transmission() === 'failed',
  }));
  let last: Draft | undefined;
  let thread: Thread | undefined;
  let interrupted = false;
  const reads = new Map<Lane, Read & { retried: boolean }>();
  function visible() {
    return !thread || last?.root === thread.root ? (last?.key ?? null) : null;
  }
  function start(lane: Lane, request: Read) {
    const { page, pageSize, read } = request;
    reads.set(lane, { page, pageSize, read, retried: false });
    // The native read must make one attempt only. Completion comes back here
    // before any retry is scheduled, under the same native cancellation token.
    return { page, pageSize, read: { timeoutMs: read.timeoutMs }, delayMs: 0 };
  }
  function request(append: boolean) {
    if (!thread || reads.has('thread')) return null;
    const plan = decide({
      type: 'replies',
      append,
      loading: false,
      more: thread.more,
      page: thread.page,
    });
    if (!plan || plan.pageSize === undefined) return null;
    return { ...start('thread', plan), append };
  }
  return (input: unknown) => {
    if (!input || typeof input !== 'object') throw new Error('无效的讨论事件');
    const e = input as Event;
    switch (e.type) {
      case 'leave':
        drafts.clear();
        transmission('idle');
        editing = last = thread = undefined;
        interrupted = false;
        reads.clear();
        return null;
      case 'begin': {
        if (editing) return null;
        transmission('idle');
        editing = address(e.address);
        const restore = drafts.delete(editing.key);
        if (last?.key === editing.key) last = undefined;
        const { key, root, parent } = editing;
        return { key, root, parent, restore, grid: e.grid, visible: visible() };
      }
      case 'close': {
        if (!editing) throw new Error('没有正在编辑的评论');
        const { key } = editing;
        const plan = decide({ ...editing.address, ...e, type: 'draft' });
        if (!plan || plan.keep === undefined) throw new Error('草稿操作失败');
        if (plan.keep) {
          last = editing;
          drafts.set(key, last);
        }
        transmission('idle');
        editing = undefined;
        return { key, keep: drafts.has(key), visible: visible() };
      }
      case 'send': {
        if (!editing) return null;
        const plan = decide({
          ...e,
          pending: transmission() === 'sending',
          root: editing.root,
          parent: editing.parent,
        });
        if (plan?.submit) transmission('sending');
        return { ...plan, ...delivery() };
      }
      case 'sendFailed':
        if (editing && transmission() === 'sending') transmission('failed');
        return delivery();
      case 'focus': {
        const plan = decide(e);
        if (!plan || plan.auto === undefined) return null;
        interrupted = !!thread || !!editing;
        return { ...plan, ...start('focus', plan) };
      }
      case 'readError': {
        const read = reads.get(e.lane);

        const reason = failure(e.markers);
        if (read && !read.retried && reason === 'retry') {
          read.retried = true;
          return {
            retry: {
              page: read.page,
              pageSize: read.pageSize,
              read: { timeoutMs: read.read.timeoutMs },
              delayMs: read.read.retryMs,
            },
          };
        }
        reads.delete(e.lane);
        return {
          error: e.lane === 'focus' && reason === 'missing' ? '原评论已被删除或不可见' : null,
        };
      }
      case 'focused': {
        reads.delete('focus');
        const plan = decide({ ...e, failed: false, missing: false });
        if (!plan || plan.compose === undefined || plan.thread === undefined)
          throw new Error('无效的定位结果');
        if (interrupted || e.editing) return { ...plan, thread: false, compose: false };
        if (plan.thread) {
          thread = { root: e.root, page: e.page, more: e.more, ids: new Set(e.replies) };
        }
        return { ...plan, visible: visible() };
      }
      case 'thread': {
        const { root } = address(e.address);
        if (!root) throw new Error('缺少回复根评论');
        interrupted = true;
        reads.delete('thread');
        thread = { root, page: 0, more: false, ids: new Set() };
        return { root, visible: visible(), request: request(false) };
      }
      case 'back':
        interrupted = true;
        reads.delete('thread');
        thread = undefined;
        return visible();
      case 'replies':
        return request(e.append);
      case 'replyPage': {
        reads.delete('thread');
        if (!thread) throw new Error('回复线程已关闭');
        const current = thread;
        const append = e.append;
        const plan = decide({
          type: 'replyPage',
          append,
          previous: current.page,
          page: e.page,
          existing: e.incoming.filter((id) => current.ids.has(id)),
          incoming: e.incoming,
        });
        if (!plan || plan.indices === undefined) throw new Error('无效的回复页');
        if (plan.error) return plan;
        if (!append) current.ids.clear();
        for (const id of e.incoming) current.ids.add(id);
        current.page = e.page;
        current.more = e.more;
        return plan;
      }
      case 'posted': {
        const plan = decide(e);
        if (!plan || plan.previewLimit === undefined) throw new Error('无效的发送结果');
        if (plan.thread) thread?.ids.add(e.id);
        const close = transmission() === 'sending' && !!editing;
        transmission('idle');
        return { ...plan, close };
      }
      case 'changed': {
        const drop: string[] = [];
        if (e.remove && e.id) {
          for (const [key, draft] of drafts) {
            if (draft.parent === e.id || draft.root === e.id) {
              drafts.delete(key);
              if (last === draft) last = undefined;
              drop.push(key);
            }
          }
          thread?.ids.delete(e.id);
        }
        const root = thread?.root;
        const back = !!root && root === e.id && e.remove;
        const focus = !!e.focus && e.focus === e.id;
        const missing = !e.main && !e.focusChild && !e.threadChild && !focus && root !== e.id;
        const parent = e.remove && (e.threadChild ? root : e.focusChild ? e.focus : null);
        return {
          drop,
          visible: visible(),
          back,
          parent: parent || null,
          focusError: focus && e.remove ? '原评论已删除' : null,
          reload: missing && e.standalone,
          refresh: missing && !e.standalone,
          retry: missing && !e.standalone && !!thread,
        };
      }
      default:
        throw new Error('未知讨论事件');
    }
  };
}
