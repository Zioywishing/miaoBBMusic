import type { WidgetTree } from '../../../contracts/sections';
export function SearchResults(tree: WidgetTree) {
  return tree.group(
    tree.named('searchTabs'),
    tree.named('searchFilters'),
    tree.named('searchResults'),
  );
}
import type { SearchWidget } from '../../../contracts/sections';
export function resultParts(): SearchWidget[] {
  return [
    { kind: 'searchTabs', before: 8, after: 12 },
    { kind: 'searchFilters' },
    { kind: 'searchResults' },
  ];
}
