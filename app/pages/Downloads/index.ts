import { Show } from '@lim/signals-runtime';
import { access } from '../../features/library/Shelf';
import {
  scroll,
  template,
  type List,
  type PageInput,
  type Row,
  type Snapshot,
  type WidgetTree,
} from '../../contracts/sections';

function StorageAndTasks(tree: WidgetTree) {
  return Show({
    when: () => tree.items().some((r) => r.kind === 'storageSummary'),
    children: () =>
      tree.group(
        tree.widget('downloads/gap/0'),
        tree.group(
          tree.named('storageSummary'),
          tree.widget('downloads/gap/1'),
          tree.named('taskTabs'),
        ),
        tree.widget('downloads/gap/2'),
        tree.named('taskList'),
        tree.widget('downloads/gap/3'),
      ),
  });
}
const tabs = [
  { id: 'all', title: '全部', empty: '暂无离线缓存' },
  { id: 'completed', title: '已完成', empty: '暂无已完成的离线缓存' },
  { id: 'active', title: '下载中', empty: '当前没有进行中的下载任务' },
] as const;
export function taskControls(tab: unknown, count: number, done: number, queue: boolean) {
  const selected = tabs.find((t) => t.id === tab) ?? tabs[0];
  const counts = { all: count, completed: done, active: count - done };
  return {
    tabs: tabs.map((t) => ({
      id: t.id,
      label: t.title + ' ' + counts[t.id],
      active: selected.id === t.id,
    })),
    play: queue && selected.id !== 'active' && done >= 2 ? '全部连播' : null,
    empty: selected.empty,
  };
}
export function Downloads(p: PageInput, s: Snapshot) {
  if (access(p, s).fallback) return { ...scroll(), [template]: StorageAndTasks };
  const f = s.library?.downloads;
  const loading = p.loading && !f?.known;
  const { tabs, play, empty } = taskControls(
    p.params?.tab,
    f?.count ?? 0,
    f?.done ?? 0,
    p.preferenceValues?.enablePlayQueue === true,
  );
  const part = (widget: List): Row => ({
    kind: 'shelf',
    maxWidth: 768,
    widget,
    gate: false,
    draft: false,
  });
  const gap = (height: number): Row => ({ kind: 'gap', height });
  return {
    ...scroll(
      gap(8),
      part({
        kind: 'storageSummary',
        loading,
        clear: '清空全部',
        prompt: f?.count ? '清空全部下载任务及离线文件？' : null,
        presets: [1, 2, 5, 10, 20],
        limit: '上限 ',
        warning: (f?.usage ?? 0) >= 0.9 ? '缓存空间接近上限' : null,
      }),
      gap(18.390625),
      part({ kind: 'taskTabs', loading, tabs, play }),
      gap(18.390625),
      part({
        kind: 'taskList',
        retry: '重试',
        remove: '删除此分集的离线文件？',
        cancel: '取消任务并移除已下载的部分？',
        loading,
        empty,
        hint: '可在视频播放页「···」菜单中选择「缓存到本地」',
      }),
      gap(24),
    ),
    [template]: StorageAndTasks,
  };
}
