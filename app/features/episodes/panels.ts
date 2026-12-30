import { batch, computed, signal } from '@lim/signals-runtime';
import type { EpisodeIntent, Key, List, Tab, Filter } from '../../contracts/controls';
export function createEpisodePanel() {
  const active = signal<Tab | undefined>(undefined);
  const list = signal<List | undefined>(undefined);
  const section = signal<Key | null | undefined>(undefined);
  const reorder = signal<boolean | undefined>(undefined);
  const filters = signal<Partial<Record<Filter, string>>>({});
  function select(e: EpisodeIntent) {
    batch(() => {
      switch (e.kind) {
        case 'watchTab':
          active(e.tab);
          if (e.tab === 'queue') section(null);
          break;
        case 'episodeTab':
          list(e.tab);
          if (e.tab === 'season') section(null);
          break;
        case 'section':
          section(e.id);
          filters({ ...filters(), seasonFilter: '' });
          break;
        case 'detailFilter':
          if (
            ['subtitleFilter', 'chaptersFilter', 'partsFilter', 'seasonFilter'].includes(e.target)
          )
            filters({ ...filters(), [e.target]: e.value });
          break;
        case 'reorder':
          reorder(e.value);
          break;
      }
    });
  }
  // Layout changes share the active tab. Both names are read-only native fields.
  const view = computed(() => ({
    watchSide: active(),
    watchMobile: active(),
    watchSection: section(),
    watchQueue: list(),
    watchReorder: reorder(),
    ...filters(),
  }));
  return { select, view };
}
