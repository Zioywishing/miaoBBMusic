import {
  scroll,
  template,
  type PageInput,
  type Plan,
  type Snapshot,
} from '../../contracts/sections';

export {
  mountDownloadsPage,
  type DownloadsPageAddress,
  type DownloadsPageContext,
  type MountedDownloadsPage,
} from './view';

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

export function Downloads(_input: PageInput, _state: Snapshot): Plan {
  return { ...scroll(), [template]: () => null };
}
