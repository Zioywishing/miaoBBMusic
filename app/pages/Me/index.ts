import { For } from '@lim/signals-runtime';
import { template, type WidgetTree } from '../../contracts/sections';
import { ActionList } from '../../components/ActionList';
function AccountContents(tree: WidgetTree) {
  return For({
    each: tree.items,
    key: (item) => item.key,
    children: (scope, get) => {
      const entry = get();
      const row = entry.row;
      if (row.kind === 'shortcuts' || row.kind === 'links')
        return ActionList(scope, {
          entries: () =>
            row.items.map((item) => ({ id: row.kind + '.' + item.dest, label: item.label })),
          width: () => tree.state().snapshot?.frame?.width ?? 1,
          dark: tree.dark,
          horizontal: row.kind === 'shortcuts',
          rowHeight: row.rowHeight,
          font: row.kind === 'shortcuts' ? 14 : 16,
          labelY: row.kind === 'shortcuts' ? 50 : 18,
          left: row.kind === 'shortcuts' ? 0 : 54,
          right: row.kind === 'shortcuts' ? 0 : 48,
          register: (handle) => tree.position(scope, row.kind, handle),
          bind: (key) => tree.handle(key ? '@' + key : entry.key),
          decoration: (key) => tree.outlet(key + '.icons'),
        });
      return tree.widget(entry.key);
    },
  });
}
import { numberKey } from '../../router/routes';
import {
  scroll,
  type Row,
  type Link,
  type Snapshot,
  type PageInput,
} from '../../contracts/sections';
const shortcuts: Link[] = [
  { dest: 'history', label: '历史' },
  { dest: 'favorites', label: '收藏' },
  { dest: 'later', label: '稍后再看' },
  { dest: 'downloads', label: '离线缓存' },
];
const settings: Link[] = [
  { dest: 'plugins', label: '插件管理' },
  { dest: 'settings', label: '设置' },
];

export function Me({ w: width }: PageInput, state: Snapshot) {
  const phone = width <= 750;
  const gap: Row = { kind: 'gap', height: width >= 1280 ? 32 : 24 };
  const guest = !state.authenticated;
  const rows: Row[] = [
    { kind: 'gap', height: phone ? 12 : 16 },
    {
      kind: 'profile',
      guest,
      title: guest ? '登录' : '我的账号',
      caption: guest ? '登录后同步观看记录和收藏' : '查看个人主页',
      height: phone ? 64 : 72,
      mid: guest ? '0' : numberKey(state.userId),
    },
    gap,
    { kind: 'shortcuts', items: shortcuts, height: 96, rowHeight: 96 },
    gap,
  ];
  if (!state.empty || state.pending)
    rows.push({ kind: 'recent', pending: state.empty, columns: width < 1280 ? 4 : 5 }, gap);
  rows.push({ kind: 'links', items: settings, height: settings.length * 60, rowHeight: 60 });
  return { ...scroll(...rows), [template]: AccountContents };
}
