import { computed, signal } from '@lim/signals-runtime';
import { bindControls } from '../../composables/useControls';
export function folderFilter() {
  const query = signal<string | undefined>(undefined);
  const order = signal<string | undefined>(undefined);
  return bindControls<{ kind: 'localQuery' | 'localSort'; value: string }>(
    ['localQuery', 'localSort'],
    (e) => {
      if (e.kind === 'localQuery') query(e.value);
      else order(e.value);
    },
    computed(() => ({ localQuery: query(), localSort: order() })),
  );
}
