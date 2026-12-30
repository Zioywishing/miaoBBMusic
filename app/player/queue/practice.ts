import { Invalid, uint, type Fields, type Item } from './list';

export type Bookmark = {
  id: string;
  label: string;
  startMs: number;
  endMs: number;
  videoId: string;
  partId: string | null;
  createdAt: number;
};
export type BookmarkOp = 'list' | 'save' | 'remove';
export type BookmarkRequest = {
  op: 'bookmarks';
  method: BookmarkOp;
  payload: Fields;
  session: number;
};
const step = 500;

export class Practice {
  a: number | null = null;
  b: number | null = null;
  loading = false;
  saving = false;
  bookmarks: Bookmark[] = [];

  get active() {
    return this.a !== null && this.b !== null && this.a < this.b;
  }

  // Return a new range only when the decoder's seek guard must be reset.
  edit(method: string, payload: Fields, position: number, current: Item, session: number) {
    if (uint(payload.session) && payload.session !== session) throw new Invalid('当前视频已切换');
    const duration = current.durationMs || Number.MAX_SAFE_INTEGER;
    const scope = { videoId: current.videoId, partId: current.partId, session };
    let { a, b } = this;
    let jump = false;
    let request: BookmarkRequest | undefined;
    switch (method) {
      case 'queue.loopA':
      case 'queue.loopB': {
        const at = Math.min(duration, uint(payload.positionMs) ? payload.positionMs : position);
        if (method === 'queue.loopA') a = at;
        else b = at;
        if (a !== null && b !== null) {
          const start = Math.min(a, b);
          b = Math.min(duration, Math.max(a, b, start + step));
          if (b - start < 100) throw new Invalid('循环区间太短');
          a = start;
        }
        break;
      }
      case 'queue.nudgeA':
      case 'queue.nudgeB': {
        const delta = payload.deltaMs;
        if (typeof delta !== 'number' || !Number.isSafeInteger(delta))
          throw new Invalid('调整时间无效');
        if (method === 'queue.nudgeA') {
          if (a === null) throw new Invalid('请先设置 A 点');
          a = Math.max(0, Math.min(a + delta, b === null ? duration : b - step));
        } else {
          if (b === null) throw new Invalid('请先设置 B 点');
          b = Math.min(duration, Math.max(b + delta, (a ?? 0) + step));
        }
        break;
      }
      case 'queue.loopClear':
        a = b = null;
        break;
      case 'queue.bookmarkApply':
      case 'queue.loopRange': {
        const range =
          method === 'queue.loopRange' ? payload : this.bookmarks.find((v) => v.id === payload.id);
        if (!range) throw new Invalid('书签不存在');
        if (!uint(range.startMs)) throw new Invalid('缺少起点');
        if (!uint(range.endMs)) throw new Invalid('缺少终点');
        a = range.startMs;
        b = Math.min(duration, range.endMs);
        if (b - a < 100) throw new Invalid('循环区间无效');
        jump = true;
        break;
      }
      case 'queue.bookmarks':
        this.loading = true;
        request = { op: 'bookmarks', session, method: 'list', payload: scope };
        break;
      case 'queue.bookmarkSave':
      case 'queue.bookmarkRemove':
        if (this.saving) throw new Invalid('正在更新书签');
        if (method === 'queue.bookmarkSave') {
          if (!this.active) throw new Invalid('请先设置 A 和 B 两点');
          const label = typeof payload.label === 'string' ? payload.label.trim() : '';
          request = {
            op: 'bookmarks',
            session,
            method: 'save',
            payload: { ...scope, startMs: a, endMs: b, label },
          };
        } else {
          if (!this.bookmarks.some((v) => v.id === payload.id)) throw new Invalid('书签不存在');
          request = {
            op: 'bookmarks',
            session,
            method: 'remove',
            payload: { ...scope, id: payload.id },
          };
        }
        this.saving = true;
        break;
      default:
        throw new Invalid('未知的队列操作');
    }
    this.a = a;
    this.b = b;
    return { request, range: request ? undefined : { a, b, jump } };
  }

  complete(method: BookmarkOp, rows: Bookmark[] | null, current: Item) {
    if (method === 'list') this.loading = false;
    else this.saving = false;
    if (rows)
      this.bookmarks = rows
        .filter(
          (row) =>
            row.videoId === current.videoId &&
            (row.partId ?? '') === current.partId &&
            row.endMs - row.startMs >= 100,
        )
        .slice(0, 50);
  }
}
