import { mode } from '../../stores/queue/list';

// Both surfaces consume the same edition, part, chapter and queue facts.
// Only the detail panel can show a season before its episode list arrives.
type Facts = {
  surface: 'detail' | 'drawer';
  chapters: number;
  episodes: number;
  parts: number;
  items: number;
  enabled: boolean;
  selected: string;
  playMode: string;
  declared?: string;
  seasons?: number;
  pgc?: boolean;
  currentItem?: boolean;
  sections: number;
  preferred: number | null;
  playing: number | null;
};
export function selection(f: Facts) {
  const drawer = f.surface === 'drawer';
  const { chapters, episodes, parts, items, enabled } = f;
  const count = f.declared && BigInt(f.declared) > BigInt(episodes) ? f.declared : String(episodes);
  const season = episodes > 0 || (!drawer && (f.seasons ?? 0) > 1);
  const tabs: { id: string; title: string; count: string }[] = [];
  if (chapters) tabs.push({ id: 'chapters', title: '章节', count: String(chapters) });
  if (season) tabs.push({ id: 'season', title: f.pgc ? '选集' : '合集', count });
  if (parts > 1) tabs.push({ id: 'parts', title: '分 P', count: String(parts) });
  if (drawer ? enabled : items > 0)
    tabs.push({ id: 'queue', title: tabs.length >= 3 ? '队列' : '播放队列', count: String(items) });
  // The drawer folds a queue with only parts into the part list.
  const visible =
    !drawer ||
    (enabled
      ? !!((chapters && (episodes || parts > 1 || items)) || (episodes && (parts > 1 || items)))
      : tabs.length > 1);
  const active =
    visible && tabs.some((t) => t.id === f.selected)
      ? f.selected
      : drawer && visible && enabled && items && f.currentItem
        ? 'queue'
        : season
          ? 'season'
          : parts > 1
            ? 'parts'
            : (tabs[0]?.id ?? '');
  const playMode = mode(f.playMode) ?? 'order';
  const label =
    drawer && !enabled && playMode !== 'single'
      ? '顺序播放'
      : { loop: '列表循环', single: '单曲循环', shuffle: '随机', order: '顺序' }[playMode];
  const index = f.preferred ?? f.playing ?? 0;
  return {
    active,
    label,
    playMode,
    count,
    tabs: visible ? tabs : [],
    section: drawer && index >= f.sections ? 0 : index,
  };
}
