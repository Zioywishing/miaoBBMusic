import type { WidgetTree } from '../../../contracts/sections';

// Glass/backdrop rendering and IME geometry belong to two distinct attachments.
export function SearchBar(tree: WidgetTree) {
  return tree.group(tree.outlet('cancelSearch'), tree.named('searchBar'));
}
export function searchMetrics(idle: boolean) {
  return {
    kind: 'searchBar',
    idle,
    height: idle ? 52 : 48,
    maxWidth: 640,
    leading: idle ? 0 : 44,
    trailing: idle ? 52 : 0,
    spacing: idle ? 12 : 0,
    icon: idle ? 'close' : 'back',
  } as const;
}
