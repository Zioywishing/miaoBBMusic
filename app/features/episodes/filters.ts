import type { Filter, List } from '../../contracts/controls';

type FilterPanel = Exclude<List, 'queue'> | 'subtitles';
type Field = { key: Filter; placeholder: string; threshold: number; gap: number };

const threshold = 15;
export const episodeFilters = {
  chapters: { key: 'chaptersFilter', placeholder: '筛章节…', threshold, gap: 7.2 },
  parts: { key: 'partsFilter', placeholder: '筛分 P…', threshold, gap: 7.2 },
  season: { key: 'seasonFilter', placeholder: '筛合集…', threshold, gap: 7.2 },
  subtitles: { key: 'subtitleFilter', placeholder: '搜索字幕…', threshold, gap: 8 },
} as const satisfies Record<FilterPanel, Field>;

const targets = new Set<string>(Object.values(episodeFilters).map((f) => f.key));
export function isFilterTarget(target: string): target is Filter {
  return targets.has(target);
}
export function filterFor(active: string) {
  return Object.prototype.hasOwnProperty.call(episodeFilters, active)
    ? episodeFilters[active as FilterPanel]
    : null;
}

// The drawer has a single query document across tabs, separate from the detail fields.
export const drawerFilters = {
  threshold,
  chapters: episodeFilters.chapters.placeholder,
  parts: episodeFilters.parts.placeholder,
  season: episodeFilters.season.placeholder,
} as const;
