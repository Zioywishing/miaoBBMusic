import type { WidgetTree } from '../../../contracts/sections';
import { Show, type Accessor } from '@lim/signals-runtime';
export function SearchSuggestions(tree: WidgetTree, visible: Accessor<boolean>) {
  return Show({ when: visible, children: () => tree.named('searchSuggestions') });
}
export function suggestionStyle(maxHeight = 234) {
  return {
    kind: 'searchSuggestions',
    offset: 12,
    minimum: 58,
    maximum: maxHeight,
    margin: 20,
  } as const;
}
