export type Mode = 'order' | 'loop' | 'single' | 'shuffle';
export const labels = {
  order: '顺序播放',
  loop: '列表循环',
  single: '单曲循环',
  shuffle: '随机播放',
};
export const cycle: Record<Mode, Mode> = {
  order: 'loop',
  loop: 'single',
  single: 'shuffle',
  shuffle: 'order',
};
export function mode(value: unknown): Mode | undefined {
  if (value === 'order' || value === 'loop' || value === 'single' || value === 'shuffle')
    return value;
  return undefined;
}
export class Invalid extends Error {}
export type Fields = Record<string, unknown>;
export type Item = {
  videoId: string;
  partId: string;
  title: string;
  authorName: string;
  authorId: string | null;
  coverId: string | null;
  durationMs: number;
};
export function uint(n: unknown): n is number {
  return typeof n === 'number' && Number.isSafeInteger(n) && n >= 0;
}
function text(v: unknown) {
  return typeof v === 'string' ? v.trim() : '';
}
function id(v: unknown) {
  const s = uint(v) ? String(v) : text(v);
  return s === '0' ? '' : s;
}
export function item(v: Fields): Item | null {
  const videoId = text(v.videoId);
  if (!videoId) return null;
  return {
    videoId,
    partId: id(v.partId),
    title: text(v.title) || videoId,
    authorName: text(v.authorName) || text(v.creator),
    authorId: id(v.authorId) || null,
    coverId: text(v.coverId) || null,
    durationMs: uint(v.durationMs) ? v.durationMs : 0,
  };
}
export function same(a: Item, b: Item) {
  return a.videoId === b.videoId && a.partId === b.partId;
}
export type Delta =
  | { op: 'replace'; items: Item[] }
  | { op: 'put'; index: number; item: Item }
  | { op: 'move'; from: number; to: number }
  | { op: 'remove'; index: number };

export const limit = 100;
export class List {
  items: Item[] = [];
  current: number | null = null;
  changes: Delta[] = [];

  replace(items: Item[] = [], index = -1) {
    this.items = items;
    this.current = index < 0 || !items.length ? null : Math.min(index, items.length - 1);
    this.changes = [{ op: 'replace', items }];
  }

  row(payload: Fields) {
    const index = payload.index;
    if (!uint(index)) throw new Invalid('缺少队列位置');
    const row = this.items[index];
    if (!row) throw new Invalid('队列位置无效');
    if (
      typeof payload.videoId === 'string' &&
      (payload.videoId !== row.videoId || payload.partId !== row.partId)
    )
      throw new Invalid('队列已更新，请重新选择');
    return index;
  }

  put(index: number, entry: Item) {
    this.items[index] = entry;
    if (this.changes[0]?.op !== 'replace') this.changes.push({ op: 'put', index, item: entry });
  }

  upsert(entry: Item) {
    let i = this.items.findIndex((v) => same(v, entry));
    if (i < 0)
      i = this.items.findIndex((v) => v.videoId === entry.videoId && (!v.partId || !entry.partId));
    const old = this.items[i];
    if (!old) {
      this.put(this.items.length, entry);
      return this.items.length - 1;
    }
    this.put(i, {
      videoId: entry.videoId,
      partId: entry.partId || old.partId,
      title: entry.title && entry.title !== entry.videoId ? entry.title : old.title,
      authorName: entry.authorName || old.authorName,
      authorId: entry.authorId ?? old.authorId,
      coverId: entry.coverId ?? old.coverId,
      durationMs: entry.durationMs || old.durationMs,
    });
    return i;
  }

  move(from: number, to: number) {
    if (!uint(to) || to >= this.items.length) throw new Invalid('目标位置无效');
    if (from === to) return;
    const selected = this.current === null ? null : this.items[this.current];
    this.items.splice(to, 0, this.items.splice(from, 1)[0]!);
    if (selected) this.current = this.items.indexOf(selected);
    if (this.changes[0]?.op !== 'replace') this.changes.push({ op: 'move', from, to });
  }

  insertNext(entry: Item) {
    const i = this.upsert(entry);
    if (i !== this.current)
      this.move(i, this.current === null ? 0 : this.current + (i < this.current ? 0 : 1));
  }

  remove(index: number) {
    this.items.splice(index, 1);
    const i = this.current;
    this.current =
      i === null || !this.items.length
        ? null
        : Math.min(i - Number(index < i), this.items.length - 1);
    this.changes.push({ op: 'remove', index });
  }

  canStep(mode: Mode, forward: boolean) {
    const i = this.current;
    return (
      this.items.length > 0 &&
      (mode !== 'order' ||
        (forward ? i === null || i + 1 < this.items.length : i !== null && i > 0))
    );
  }

  step(mode: Mode, forward: boolean) {
    if (!this.canStep(mode, forward)) return null;
    const n = this.items.length;
    const i = this.current;
    if (i === null) return forward ? 0 : n - 1;
    if (mode === 'shuffle' && n > 1) {
      const pick = Math.floor(Math.random() * (n - 1));
      return pick >= i ? pick + 1 : pick;
    }
    return (i + (forward ? 1 : n - 1)) % n;
  }
}

type Part = { id: string; durationMs: number };
export type Detail = Fields & { parts: Part[]; episodes: Fields[] };
export function resolve(target: Item, detail: Detail, resume?: string): Item {
  const part = detail.parts.find((p) => p.id === resume) ?? detail.parts[0];
  if (!part) throw new Invalid('没有可播放的分 P');
  const partId = id(part.id);
  if (!partId) throw new Invalid('分 P 编号无效');
  const ep = id(detail.epId);
  const videoId = ep
    ? 'ep' + ep
    : (target.videoId.startsWith('av') && text(detail.bvid)) || target.videoId;
  return {
    videoId,
    partId,
    title:
      target.title === target.videoId || !target.title
        ? text(detail.title) || target.title
        : target.title,
    authorName: target.authorName || text(detail.creator),
    authorId: target.authorId ?? (id(detail.authorId) || null),
    coverId: target.coverId ?? (text(detail.coverId) || null),
    durationMs: part.durationMs || target.durationMs,
  };
}

export class Context {
  previous: Item | null = null;
  next: Item | null = null;
  constructor(
    readonly videoId: string,
    readonly parts: Part[],
  ) {}
  static from(videoId: string, detail: Detail, related: Fields[] = []) {
    const c = new Context(videoId, detail.parts);
    let found = false;
    for (const ep of detail.episodes) {
      const row = item(ep.isPgc && id(ep.epId) ? { ...ep, videoId: 'ep' + id(ep.epId) } : ep);
      if (!row) continue;
      if (row.videoId === videoId) found = true;
      else if (found) {
        c.next = row;
        break;
      } else c.previous = row;
    }
    if (!found) c.previous = null;
    if (!c.next)
      for (const tile of related) {
        const row = item(typeof tile.videoId === 'string' ? tile : { ...tile, videoId: tile.bvid });
        if (row && row.videoId !== videoId) {
          c.next = row;
          break;
        }
      }
    return c;
  }
  adjacent(current: Item | null, forward: boolean) {
    if (!current || current.videoId !== this.videoId) return null;
    const i = this.parts.findIndex((p) => p.id === current.partId);
    const part = i >= 0 && this.parts[i + (forward ? 1 : -1)];
    if (part && id(part.id))
      return { ...current, partId: id(part.id), durationMs: part.durationMs };
    return forward ? this.next : this.previous;
  }
}
