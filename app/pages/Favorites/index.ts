import { subscriptions } from './subscriptions';
import type { PageInput, Snapshot } from '../../contracts/sections';
import { access, shelf, queueTools } from '../../features/library/Shelf';
export function Favorites(p: PageInput, s: Snapshot) {
  const { gate, external } = access(p, s);
  const tab = p.params?.tab;
  const picker = (p.params?.pick || s.library?.organize) && !gate;
  const folder = s.library?.folder;
  const mode = !s.library?.organize
    ? 'pick'
    : folder?.mode === 'move'
      ? 'move'
      : folder?.mode === 'copy'
        ? 'copy'
        : 'transfer';
  const titles = {
    pick: '收藏到',
    move: '移动至收藏夹',
    copy: '复制至收藏夹',
    transfer: '选择目标收藏夹',
  };
  const orders = (
    [
      ['mtime', '最近收藏'],
      ['view', '最多播放'],
      ['pubtime', '最新投稿'],
    ] as const
  ).map(([id, label]) => ({ id, label, active: (folder?.order || 'mtime') === id }));
  return shelf(
    p,
    s,
    picker
      ? {
          kind: 'folderPicker',
          cloud: tab === 'cloud',
          mode,
          title: titles[mode],
          submit: s.pending ? '保存中…' : '完成',
          empty: s.library?.organize ? '暂无其他自建收藏夹' : '暂无可用的收藏夹',
        }
      : tab === 'cloud'
        ? gate
          ? {
              kind: 'libraryGate',
              icon: 'cloud',
              title: '未登录 B 站账号',
              hint: '登录后可同步浏览 B 站云端收藏夹、一键播放或导入本地',
              label: '去登录',
              gap: 13.6,
            }
          : {
              kind: 'cloudFolders',
              queueTools: queueTools(p.queueVisible?.() ?? false),
              external,
              orders,
              showSearch: (folder?.count ?? 0) >= 12 || !!folder?.query,
            }
        : tab === 'pgc' || tab === 'timeline'
          ? subscriptions(
              tab === 'timeline',
              gate,
              !!p.loading,
              s.library?.records ?? 0,
              s.library?.seasons,
            )
          : {
              kind: 'localFolders',
              queueTools: queueTools(p.queueVisible?.() ?? false),
              filter: p.folderFilter ?? filteredFolder(),
            },
    1248,
  );
}

import { folderFilter, filteredFolder } from './model';
export function model({ params }: import('../../router/routes').Route) {
  return !params.pick && (!params.tab || params.tab === 'local') ? folderFilter() : undefined;
}
