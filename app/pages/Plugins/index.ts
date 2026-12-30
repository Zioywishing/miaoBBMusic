import { For } from '@lim/signals-runtime';
import {
  scroll,
  template,
  type Snapshot,
  type WidgetTree,
  type PageInput,
} from '../../contracts/sections';
import { catalogSections } from '../../features/plugins/Catalog';
function Packages(tree: WidgetTree) {
  return For({
    each: tree.items,
    key: (entry) => entry.key,
    children: (_, entry) => {
      const root = tree.widget(entry().key);
      if (entry().kind !== 'extensions') return root;
      return tree.group(
        root,
        For({
          each: () => tree.plan().catalog ?? [],
          key: (part) => part.kind,
          children: (_, part) => tree.outlet('packages.' + part().kind),
        }),
      );
    },
  });
}
export function Plugins(_: PageInput, s: Snapshot) {
  return {
    ...scroll(
      { kind: 'gap', height: 8 },
      { kind: 'extensions', width: 640 },
      { kind: 'gap', height: 28 },
    ),
    [template]: Packages,
    catalog: s.catalog ? catalogSections(s.catalog, false) : [],
  };
}
