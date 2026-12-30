import { discussionPane } from '../discussion/pane';
import { signal, computed } from '@lim/signals-runtime';
import { bindControls, combine } from '../../composables/useControls';
import { createEpisodePanel } from './panels';
import type { Intent } from '../../contracts/controls';
type DetailAction = Extract<
  Intent,
  {
    kind:
      | 'searchFilters'
      | 'resumeDismissed'
      | 'summaryClosed'
      | 'descriptionOpen'
      | 'expandedInfo';
  }
>;
export function detailPanels() {
  const state = createEpisodePanel();
  const expanded = signal<boolean | undefined>(undefined);
  const description = signal<boolean | undefined>(undefined);
  const resume = signal<boolean | undefined>(undefined);
  const summary = signal<boolean | undefined>(undefined);
  const controls = combine(
    bindControls(
      ['watchTab', 'episodeTab', 'section', 'detailFilter', 'reorder'],
      state.select,
      state.view,
    ),
    bindControls<DetailAction>(
      ['expandedInfo', 'descriptionOpen', 'summaryClosed', 'resumeDismissed'],
      (e) => {
        if (e.kind === 'expandedInfo') expanded(e.value);
        if (e.kind === 'descriptionOpen') description(e.value);
        if (e.kind === 'summaryClosed') summary(e.value);
        if (e.kind === 'resumeDismissed') resume(e.value);
      },
      computed(() => ({
        expandedInfo: expanded(),
        descriptionOpen: description(),
        summaryClosed: summary(),
        resumeDismissed: resume(),
      })),
    ),
  );
  return Object.assign(controls, {
    presentation: computed(() => ({
      selected: state.view().watchSide,
      queue: state.view().watchQueue,
      editing: state.view().watchReorder,
      expanded: expanded(),
      description: description(),
      summaryClosed: summary(),
      resumeDismissed: resume(),
    })),
  });
}
export function videoPage() {
  const video = detailPanels();
  return Object.assign(combine(video, discussionPane()), { presentation: video.presentation });
}
