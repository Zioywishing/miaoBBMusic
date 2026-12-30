import { For } from '@lim/signals-runtime';
import {
  scroll,
  template,
  type PageInput,
  type Snapshot,
  type WidgetTree,
} from '../../contracts/sections';
import { packageSections } from '../../features/plugins/Detail';

function PackageBody(tree: WidgetTree) {
  return tree.group(
    For({
      each: tree.items,
      key: (entry) => entry.key,
      children: (_, entry) => tree.widget(entry().key),
    }),
  );
}
export function Plugin({ params }: PageInput, s: Snapshot) {
  if (!params?.extension) return { ...scroll(), [template]: PackageBody };
  const parts = packageSections(s.extension ?? { present: false, loading: true }, false);
  return {
    ...scroll(
      { kind: 'gap', height: 8 },
      ...parts.map((part) => ({ kind: 'packageSection' as const, part, width: 640 })),
      { kind: 'gap', height: 28 },
    ),
    [template]: PackageBody,
  };
}
