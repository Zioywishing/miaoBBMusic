// The host retains the rows. Only the scalar cells affected by this receipt
// cross the bridge, and only while a write or its rollback is being delivered.
type Column =
  | 'following'
  | 'isFollowing'
  | 'fans'
  | 'liked'
  | 'likes'
  | 'coined'
  | 'coins'
  | 'favorited'
  | 'favorites'
  | 'favorite'
  | 'later'
  | 'watchLater'
  | 'dirty'
  | 'status';
type Cells = Partial<Record<Column, string | boolean | null>>;
type Row = {
  key: string;
  scope: 'detail' | 'series' | 'profile' | 'room' | 'article' | 'item' | 'subscription';
  cells: Cells;
};
export interface RelationEvent {
  op: 'relation';
  phase: 'begin' | 'rollback' | 'confirmed';
  id: number;
  field: 'video' | 'season' | 'status' | 'following' | 'coin' | 'triple' | 'later';
  entity: string;
  value: boolean | string | null;
  selectLike: boolean;
  rows: Row[];
}
const max = (1n << 64n) - 1n;
function integer(x: unknown) {
  return typeof x === 'string' && /^\d{1,20}$/.test(x) ? BigInt(x) : 0n;
}
function add(v: unknown, delta: bigint) {
  const n = integer(v) + delta;
  return String(n > max ? max : n < 0n ? 0n : n);
}
const keys = (x: Cells) => Object.keys(x) as Column[];

function changes(e: RelationEvent, row: Row): Cells {
  const c = row.cells;
  const set: Cells = {};
  const on = e.value === true;
  function like(value: boolean) {
    if (c.liked === value) return;
    set.liked = value;
    set.likes = add(c.likes, value ? 1n : -1n);
  }
  switch (e.field) {
    case 'video':
      like(on);
      set.dirty = true;
      break;
    case 'coin': {
      const n = integer(e.value) || 1n;
      set.coins = add(c.coins, n);
      set.coined = add(c.coined, n);
      if (e.selectLike) like(true);
      set.dirty = true;
      break;
    }
    case 'triple': {
      const current = integer(c.coined);
      like(true);
      set.coined = String(current > 2n ? current : 2n);
      set.coins = add(c.coins, current > 2n ? 0n : 2n - current);
      if (c.favorited !== true) {
        set.favorited = true;
        set.favorites = add(c.favorites, 1n);
      }
      set.favorite = true;
      set.dirty = true;
      break;
    }
    case 'later':
      set.later = on;
      set.watchLater = on;
      set.dirty = true;
      break;
    case 'season':
      set.following = on;
      if (!on) set.status = '0';
      break;
    case 'status':
      if (row.scope === 'series') set.following = true;
      set.status = typeof e.value === 'string' ? e.value : null;
      break;
    case 'following':
      if (row.scope === 'item') {
        if (typeof c.following === 'boolean') set.following = on;
        if (typeof c.isFollowing === 'boolean') set.isFollowing = on;
      } else if (c.following !== on) {
        set.following = on;
        if (row.scope === 'profile') set.fans = add(c.fans, on ? 1n : -1n);
        if (row.scope === 'detail') set.dirty = true;
      }
      break;
  }
  for (const k of keys(set)) if (c[k] === set[k]) delete set[k];
  return set;
}

export class Relations {
  private readonly entries = new Map<string, { before: Cells; after: Cells }>();
  project(e: RelationEvent) {
    if (e.rows.length > 64) throw new RangeError('too many relation targets');
    return e.rows.map((row) => {
      const k = JSON.stringify([e.id, e.field, e.entity, row.scope, row.key]);
      const unset: Column[] = [];
      let set: Cells = {};
      if (e.phase === 'rollback') {
        // Never copy one screen's previous count onto a different instance.
        const entry = this.entries.get(k);
        if (!entry) return null;
        const primary =
          e.field === 'video' ? 'liked' : e.field === 'status' ? 'status' : 'following';
        if (primary in entry.after && row.cells[primary] !== entry.after[primary]) return null;
        for (const column of keys(entry.after)) {
          if (row.cells[column] !== entry.after[column]) continue;
          if (column in entry.before) set[column] = entry.before[column]!;
          else unset.push(column);
        }
      } else {
        set = changes(e, row);
        if (e.phase === 'begin' && keys(set).length && !this.entries.has(k))
          this.entries.set(k, { before: { ...row.cells }, after: { ...set } });
      }
      return keys(set).length || unset.length ? { key: row.key, set, unset } : null;
    });
  }
}

export type DetailReceipt = {
  op: 'detailReceipt';
  method: string;
  action: string;
  multiply: string;
  selectLike: boolean;
  follow: boolean;
  status: string | null;
};
export function detailReceipt(e: DetailReceipt) {
  switch (e.method) {
    case 'watchLater.add':
    case 'watchLater.remove':
      return { field: 'later', value: e.method === 'watchLater.add' };
    case 'pgc.follow':
      return { field: 'season', value: e.follow };
    case 'pgc.updateFollowStatus':
    case 'pgc.followStatusUpdate':
      return { field: 'status', value: e.status };
    case 'video.interact':
      switch (e.action) {
        case 'like':
        case 'unlike':
          return { field: 'video', value: e.action === 'like' };
        case 'coin':
          return { field: 'coin', value: e.multiply, selectLike: e.selectLike };
        case 'triple':
          return { field: 'triple', value: true };
      }
  }
  return null;
}
