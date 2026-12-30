import type { List, PageInput, Snapshot } from '../../contracts/sections';
import { access, shelf } from '../../features/library/Shelf';

const media = [
  { id: 'all', label: '全部', empty: '云端' },
  { id: 'archive', label: '视频', empty: '视频' },
  { id: 'pgc', label: '番剧', empty: '番剧与影视' },
  { id: 'live', label: '直播', empty: '直播' },
] as const;

export function historySections(
  cloud: boolean,
  count: number,
  f: NonNullable<Snapshot['library']>['activity'],
): List[] {
  const filtered = !!f?.query;
  const search = cloud && filtered;
  const current = media.find((x) => x.id === f?.business) ?? media[0];
  const menu: HistoryOption[] = [];
  if (cloud && f?.known) {
    if (f.shadowError) menu.push({ id: 'retry', label: '无法读取云端记录状态，重试' });
    if (typeof f.paused === 'boolean')
      menu.push({ id: 'pause', label: '暂停记录云端历史', active: f.paused });
    menu.push({
      id: 'erase',
      label: '清空云端历史',
      prompt: '清空 B 站账号下的全部观看历史？其他设备上的云端记录也会删除。',
    });
  }
  return [
    {
      kind: 'historyTools',
      cloud,
      search,
      showSearch: cloud || count >= 10 || filtered,
      count: count ? count + ' 条记录' : '',
      prompt: '输入标题或 UP 主名称',
      placeholder: cloud ? '搜索 B 站云端历史…' : '搜索历史记录',
      erase: '清空历史',
      confirm: '清空这台设备上的全部观看记录？',
      filters: cloud
        ? media.map(({ id, label }) => ({ id, label, active: id === current.id }))
        : [],
      menu,
      paused: f?.paused === true,
      pausedLabel: '已暂停记录 B 站云端观看历史',
      resume: '恢复记录',
      banner: '关键词“{query}”的云端历史结果',
      reset: '清除搜索',
    },
    {
      kind: 'historyRows',
      cloud,
      search,
      groups: ['今天', '昨天', '本周', '更早'],
      empty: search
        ? '未找到与“{query}”匹配的云端历史记录。'
        : cloud
          ? '暂无' + current.empty + '观看历史'
          : filtered
            ? '没有找到匹配的观看记录'
            : '还没有观看历史',
      reset: filtered ? (cloud ? '清除搜索' : '清除筛选') : null,
      footer: search ? '已显示全部搜索结果' : '已显示全部云端历史',
    },
  ];
}
type HistoryOption = Extract<List, { kind: 'historyTools' }>['menu'][number];

export function History(p: PageInput, s: Snapshot) {
  const cloud = p.params?.tab === 'cloud';
  return shelf(
    p,
    s,
    access(p, s).gate
      ? {
          kind: 'libraryGate',
          gap: 13.6,
          hint: '登录后同步查看 B 站云端观看历史，支持跨设备断点续播。',
          label: '去登录',
        }
      : historySections(cloud, s.library?.records ?? 0, s.library?.activity),
    cloud ? 1248 : 976,
  );
}
