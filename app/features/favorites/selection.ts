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
export function draft(p: Fields, rows: readonly Fields[], pending: boolean, loading: boolean) {
  const addNodeIds: string[] = [],
    removeNodeIds: string[] = [],
    addFolderIds: string[] = [],
    delFolderIds: string[] = [];
  const tabs: Record<string, unknown> = { pick: p.pick };
  for (const [key, value] of Object.entries(p)) {
    if (key === 'folderId' || key.startsWith('pick.local.') || key.startsWith('pick.cloud.'))
      tabs[key] = value;
    if (typeof value !== 'boolean') continue;
    if (key.startsWith('pick.local.')) (value ? addNodeIds : removeNodeIds).push(key.slice(11));
    if (key.startsWith('pick.cloud.')) (value ? addFolderIds : delFolderIds).push(key.slice(11));
  }
  const choices = rows.map((r) => {
    if (!r) return { checked: false, patch: null };
    const key = 'pick.' + r.scope + '.' + r.id;
    const checked = typeof p[key] === 'boolean' ? p[key] : r.active;
    return {
      checked,
      patch: !r.id || pending ? null : { [key]: checked === r.active ? !checked : null },
    };
  });
  return {
    tabs,
    choices,
    cancel: !pending,
    submit:
      pending || loading
        ? null
        : { videoId: p.pick, addNodeIds, removeNodeIds, addFolderIds, delFolderIds },
  };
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

// The video, not the selected folder tab, bounds the lifetime of the draft.
// No membership keys are emitted into route or navigation history.
export class FavoriteDrafts {
  private owner = '';
  private epoch = 0;
  private changes: Record<string, boolean> = {};
  enter(video: string) {
    if (this.owner !== video) {
      this.owner = video;
      this.epoch++;
      this.changes = {};
    }
  }
  reset() {
    this.enter('');
  }
  view(video: string, rows: readonly Fields[], pending: boolean, loading: boolean) {
    this.enter(video);
    const plan = draft({ pick: video, ...this.changes }, rows, pending, loading);
    return {
      ...plan,
      tabs: { pick: video },
      choices: plan.choices.map(({ checked, patch }) => ({
        checked,
        patch: patch ? { favoriteEdit: { epoch: this.epoch, fields: patch } } : null,
      })),
    };
  }
  edit(video: string, edit: Fields) {
    if (
      !video ||
      video !== this.owner ||
      edit.epoch !== this.epoch ||
      !edit.fields ||
      typeof edit.fields !== 'object'
    )
      return false;
    const entries = Object.entries(edit.fields);
    if (entries.length !== 1) return false;
    const [key, value] = entries[0]!;
    if (!/^pick\.(?:local|cloud)\..+/.test(key)) return false;
    if (value === null) delete this.changes[key];
    else if (typeof value === 'boolean') this.changes[key] = value;
    else return false;
    return true;
  }
}
