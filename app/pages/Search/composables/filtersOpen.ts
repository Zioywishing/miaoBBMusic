import { computed, signal } from '@lim/signals-runtime';
import { bindControls } from '../../../composables/useControls';
export function filterDisclosure() {
  const open = signal<boolean | undefined>(undefined);
  return Object.assign(
    bindControls<{ kind: 'searchFilters'; value: boolean }>(
      ['searchFilters'],
      (e) => open(e.value),
      computed(() => ({ filterOpen: open() })),
    ),
    { open: computed(() => open()) },
  );
}
