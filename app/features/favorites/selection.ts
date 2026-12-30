import { signal, computed } from '@lim/signals-runtime';
import { type Fields, text, uint } from '../../utils/scalars';

type Target = { id: string; checked: boolean };
export function validate(data: Fields) {
  const video = text(data.videoId);
  if (!video) return { error: '缺少视频编号' };
  const local: Target[] = [],
    cloud: Target[] = [];
  for (const [add, remove, targets] of [
    ['addNodeIds', 'removeNodeIds', local],
    ['addFolderIds', 'delFolderIds', cloud],
  ] as const) {
    const seen = new Map<string, boolean>();
    for (const key of [add, remove]) {
      if (!(key in data)) continue;
      const ids = data[key],
        checked = key === add;
      if (!Array.isArray(ids)) return { error: '收藏夹列表无效' };
      for (const raw of ids) {
        const id = targets === cloud ? String(uint(raw)) : text(raw);
        if (!id || (targets === cloud && id === '0')) return { error: '收藏夹编号无效' };
        if (seen.has(id) && seen.get(id) !== checked)
          return { error: '同一收藏夹不能同时添加和移除' };
        seen.set(id, checked);
      }
    }
    for (const [id, checked] of seen) targets.push({ id, checked });
    targets.sort((a, b) =>
      a.checked !== b.checked
        ? a.checked
          ? -1
          : 1
        : (targets === cloud ? BigInt(a.id) < BigInt(b.id) : a.id < b.id)
          ? -1
          : 1,
    );
  }
  return { video, local, cloud };
}
export function selection(scope: string, targets: readonly Target[], actual: readonly Fields[]) {
  const writes: Target[] = [];
  let unchanged = 0,
    failed = 0;
  for (const [idx, t] of targets.entries()) {
    const f = actual[idx];
    if (!f || typeof f.current !== 'boolean' || (scope === 'cloud' && f.ownership !== 'created'))
      failed++;
    else if (t.checked === f.current) unchanged++;
    else writes.push(t);
  }
  return {
    writes,
    unchanged,
    failed,
    error: scope === 'cloud' ? '收藏夹已不存在或不可编辑' : '收藏夹已不存在',
  };
}
export function confirmed(writes: readonly Target[], added: string[], removed: string[]) {
  const add = new Set(added),
    del = new Set(removed);
  return writes.filter((t) => (t.checked ? add : del).has(t.id)).length;
}
export function importPlan(
  page: number,
  more: boolean,
  items: readonly Fields[],
  target: string,
  name: string,
) {
  if (!target && !name) return { error: '请输入本地收藏夹名称' };
  const next = page === 0 || (more && items.length > 0);
  const seen = new Set<string>();
  const keep: number[] = [];
  items.forEach((i, index) => {
    const id = text(i.id);
    if (!id || i.invalid === true || i.duplicate === true || seen.has(id)) return;
    seen.add(id);
    keep.push(index);
  });
  return {
    keep,
    create: !target,
    truncated: next && page >= 50,
    next: next && page < 50 ? { page: page + 1, pageSize: 20, order: 'mtime' } : null,
  };
}

type Receipt = {
  scope: string;
  receipt: { saved: number; unchanged: number; failed: number; error: string | null };
};
export function summary(receipts: readonly Receipt[]) {
  const messages = receipts.map(({ scope, receipt: r }) => {
    const parts: string[] = [];
    if (r.saved) parts.push('已保存 ' + r.saved + ' 项');
    if (r.unchanged) parts.push('已有 ' + r.unchanged + ' 项符合选择');
    if (r.failed) parts.push('保存失败 ' + r.failed + ' 项（' + r.error + '）');
    return (scope === 'local' ? '本地收藏' : 'B 站收藏') + parts.join('，');
  });
  return {
    message: messages.join(' · ') || '收藏未更改',
    failed: receipts.some(({ receipt: r }) => r.failed > 0),
  };
}

type Membership = ReadonlyMap<string, boolean>;
type Changes = { local: Membership; cloud: Membership };
const empty = (): Changes => ({ local: new Map(), cloud: new Map() });
function ids(changes: Membership, checked: boolean) {
  return Array.from(changes)
    .filter(([, value]) => value === checked)
    .map(([id]) => id);
}
function valid(scope: unknown, id: unknown): scope is keyof Changes {
  return (
    typeof id === 'string' &&
    !!id &&
    (scope === 'local' || (scope === 'cloud' && uint(id) > 0n && String(uint(id)) === id))
  );
}

// Tabs share a video-scoped membership draft. Rendering a retiring surface
// cannot reactivate its editor. Independent taps may share a generation.
export class FavoriteDrafts {
  private owner = '';
  private epoch = 0;
  private readonly changes = signal<Changes>(empty());
  private readonly delta = computed(() => {
    const { local, cloud } = this.changes();
    return {
      addNodeIds: ids(local, true),
      removeNodeIds: ids(local, false),
      addFolderIds: ids(cloud, true),
      delFolderIds: ids(cloud, false),
    };
  });
  enter(video: string) {
    if (this.owner !== video) {
      this.owner = video;
      this.epoch++;
      this.changes(empty());
    }
  }
  reset() {
    this.enter('');
  }
  view(
    video: string,
    rows: readonly (Fields | null)[],
    pending: boolean,
    loading: boolean,
    final = true,
  ) {
    const attached = video !== '' && video === this.owner;
    const changes = attached ? this.changes() : empty();
    const choices = rows.map((row) => {
      const id = text(row?.id),
        scope = row?.scope;
      if (!valid(scope, id)) return { checked: row?.active === true, patch: null };
      const before = changes[scope].get(id) ?? null;
      const checked = before ?? row?.active === true;
      const next = checked === (row?.active === true) ? !checked : null;
      return {
        checked,
        patch:
          !attached || pending
            ? null
            : { favoriteEdit: { epoch: this.epoch, scope, id, before, next } },
      };
    });
    return {
      tabs: { pick: video },
      choices,
      cancel: !pending,
      submit:
        attached && final && !pending && !loading ? { videoId: video, ...this.delta() } : null,
    };
  }
  edit(video: string, edit: Fields) {
    if (!video || video !== this.owner || edit.epoch !== this.epoch) return false;
    const { scope, id, before, next } = edit;
    if (typeof id !== 'string' || !valid(scope, id) || (next !== null && typeof next !== 'boolean'))
      return false;
    const old = this.changes();
    if ((old[scope].get(id) ?? null) !== before || next === before) return false;
    const updated = new Map(old[scope]);
    if (next === null) updated.delete(id);
    else updated.set(id, next);
    this.changes({ ...old, [scope]: updated });
    return true;
  }
}
