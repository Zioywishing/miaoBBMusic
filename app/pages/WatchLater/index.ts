import type { List, PageInput, Snapshot } from '../../contracts/sections';
import { access, shelf, queueTools } from '../../features/library/Shelf';
import { listSummary } from '../../features/library/activity';

export function laterSections(
  total: number,
  watched: number,
  pending: boolean,
  loading: boolean,
  queueVisible = false,
): List[] {
  const summary = listSummary('later', { pending }, total, watched, false);
  const label = (name: string, count: number) => (loading ? name : name + ' ' + count);
  const all = label('全部', total);
  const menu: Extract<List, { kind: 'watchLater' }>['menu'] = [];
  if (summary.clearViewed)
    menu.push({
      action: 'viewed',
      label: '清理已看完',
      prompt: '从稍后再看移除所有已看完的视频？',
    });
  if (summary.clearAll)
    menu.push({ action: 'all', label: '清空列表', prompt: '清空 B 站稍后再看的全部视频？' });
  return [
    { kind: 'laterFilters', all, unfinished: label('未看完', total - watched), pending },
    {
      kind: 'watchLater',
      queueTools: queueTools(queueVisible),
      menu,
      loading,
      showQueue: total > 0,
      empty: pending ? '列表里的视频都看完了' : '稍后再看列表为空',
      hint: pending ? '' : '可在任意视频卡片「⋯」或播放页一键加入',
      reset: pending ? all : null,
    },
  ];
}
export function WatchLater(p: PageInput, s: Snapshot) {
  const total = s.library?.records ?? 0;
  const data = s.library?.activity;
  return shelf(
    p,
    s,
    access(p, s).gate
      ? { kind: 'libraryGate', gap: 12, hint: '登录后管理 B 站稍后再看', label: '去登录' }
      : laterSections(
          total,
          data?.watched ?? 0,
          !!data?.pending,
          p.loading && total === 0,
          p.queueVisible?.() ?? false,
        ),
    1248,
  );
}
