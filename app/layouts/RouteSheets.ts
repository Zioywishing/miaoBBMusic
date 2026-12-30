import { computed, For, signal } from '@lim/signals-runtime';
import type { NodeHandle } from '@lim/ui-core';
import { NativePart } from '../components/VirtualList';
import { relationsHeading } from '../router/pages';
import type { SheetResource } from '../contracts/sections';

export function sheetPlan(list: readonly SheetResource[]) {
  return list.map((r, index) => ({
    key: r.widget + '/' + r.id + '/' + index,
    ...r,
    scrim: index === 0 && r.widget === 'relations',
    interactive: r.phase === 'current' || r.phase === 'enter',
    ...(r.widget === 'relations' ? relationsHeading(r.own) : { title: '', placeholder: '' }),
  }));
}
const empty: readonly SheetResource[] = [];
export function RouteSheets() {
  const list = signal<readonly SheetResource[]>(empty);
  const ordered = computed(() => sheetPlan(list()));
  const mounts = new Map<string, NodeHandle>();
  const node = For({
    each: ordered,
    key: (row) => row.key,
    children: (_, row) => {
      const key = row().key;
      return NativePart((handle) => {
        if (mounts.has(key)) throw new Error('Duplicate sheet lease');
        mounts.set(key, handle);
        return () => {
          if (mounts.get(key) === handle) mounts.delete(key);
        };
      });
    },
  });
  return {
    node,
    present(rows?: SheetResource[]) {
      list(rows?.length ? rows : empty);
    },
    bindings() {
      return ordered().map(({ key, widget, interactive, scrim, title, placeholder, phase }) => {
        const mount = mounts.get(key);
        if (!mount) throw new Error('Unbound sheet');
        return { mount, widget, interactive, scrim, title, placeholder, phase };
      });
    },
  };
}
