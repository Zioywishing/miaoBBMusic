import type { WidgetTree } from '../../../contracts/sections';
import { Show, type Accessor } from '@lim/signals-runtime';
export function SearchHistory(
  tree: WidgetTree,
  history: Accessor<boolean>,
  hot: Accessor<boolean>,
) {
  return tree.group(
    Show({ when: history, children: () => tree.named('searchHistory') }),
    Show({ when: hot, children: () => tree.named('trending') }),
  );
}
export function historyStyle(phone: boolean) {
  return {
    kind: 'searchHistory',
    heading: '搜索历史',
    clear: '清空',
    limit: phone ? 4 : 6,
    spacing: 12,
    clearAction: 'search.history.clear',
    removeAction: 'search.history.remove',
  } as const;
}
export function Trending(phone: boolean) {
  return { kind: 'trending', heading: '热门搜索', spacing: 28, columns: phone ? 1 : 2 } as const;
}
