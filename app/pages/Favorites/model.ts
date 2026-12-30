import { computed, signal } from '@lim/signals-runtime';
import { bindControls } from '../../composables/useControls';
import { folderOrder } from '../../features/library/policy';
import type { BoundPage } from '../../contracts/sections';
export function filteredFolder(query = '', key = '') {
  const sort = [
    ['added', '默认顺序'],
    ['title', '标题'],
    ['author', 'UP 主'],
    ['duration', '时长'],
  ] as const;
  const active = sort.find(([id]) => key === id) ?? sort[0];
  return {
    query,
    sort: active[1],
    choices: sort.map(([id, label]) => ({ id, label, active: id === active[0] })),
    ...folderOrder(query, active[0]),
  };
}
export function folderFilter() {
  const query = signal<string | undefined>(undefined);
  const order = signal<string | undefined>(undefined);
  const controls = bindControls<{ kind: 'localQuery' | 'localSort'; value: string }>(
    ['localQuery', 'localSort'],
    (e) => {
      if (e.kind === 'localQuery') query(e.value);
      else order(e.value);
    },
    computed(() => ({ localQuery: query(), localSort: order() })),
  );
  const binding: BoundPage = {
    project: computed(() => ({ folderFilter: filteredFolder(query(), order()) })),
  };
  return { ...controls, binding };
}
