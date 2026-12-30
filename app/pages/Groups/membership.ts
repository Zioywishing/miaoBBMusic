import { computed, signal } from '@lim/signals-runtime';
import { groupRows } from '../../features/community/catalog';
import type { BoundPage, GroupFacts } from '../../contracts/sections';
import type { Intent } from '../../contracts/controls';
import { numberKey, type Route } from '../../router/routes';

export function membership(facts: GroupFacts | null, selected: string[] | null) {
  const { rows, save } = groupRows({
    type: 'groupRows',
    tags: facts?.tags ?? [],
    tag: facts?.tag ?? '',
    stored: facts?.stored ?? [],
    selected,
  });
  return {
    rows,
    visible: { rows: rows.map(({ id, active, editable }) => ({ id, active, editable })), save },
  };
}

// The draft belongs to this mounted target. Only a signed ID crosses the
// action boundary. A stale checkbox cannot submit a replacement set of IDs.
export function model({ params }: Route) {
  const mid = numberKey(params.mid);
  const source = signal<GroupFacts | null>(null);
  const selected = signal<string[] | null>(null);
  const state = computed(() => membership(source(), selected()));
  const binding = {
    receive(snapshot) {
      const facts = snapshot?.community?.membership;
      if (!facts || numberKey(facts.mid) !== mid) {
        source(null);
        return;
      }
      const old = source();
      if (
        old &&
        (old.stored.join(',') !== facts.stored.join(',') ||
          old.tags.join(',') !== facts.tags.join(','))
      )
        selected(null);
      source(facts);
    },
    project: computed(() => ({ editor: state().visible })),
  } satisfies BoundPage;
  return {
    binding,
    read: () => ({}),
    accept(event: Intent) {
      if (event.kind !== 'tagSelection' || mid === '0' || !source()) return false;
      if (event.id === null) {
        selected(null);
        return true;
      }
      const choice = state().rows.find((row) => row.id && row.id === event.id);
      if (!choice) return false;
      selected(choice.toggle);
      return true;
    },
  };
}
