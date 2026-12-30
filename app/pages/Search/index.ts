import { template, type WidgetTree } from '../../contracts/sections';
import { controls } from './composables/useSearchFilters';
import type { SearchFacts } from '../../contracts/sections';
import { computed, Show } from '@lim/signals-runtime';
import type { Plan, SearchWidget, PageInput } from '../../contracts/sections';
import { useSearch, visibleSearch } from './composables/useSearch';
import { SearchBar, searchMetrics } from './components/SearchBar';
import { SearchHistory, historyStyle, Trending } from './components/SearchHistory';
import { SearchResults, resultParts } from './components/SearchResults';
import { SearchSuggestions, suggestionStyle } from './components/SearchSuggestions';

export function searchFacts(state: PageInput): SearchFacts {
  return (
    state.snapshot?.search ?? {
      results: state.params?.searchResults === true,
      literal: false,
      link: false,
      preview: false,
      short: false,
      editing: false,
      draft: false,
      matches: false,
      history: false,
      hot: false,
      suggest: false,
      pending: state.loading,
    }
  );
}
function searchSections(
  view: ReturnType<typeof visibleSearch>,
  phone: boolean,
): Omit<Plan, typeof template> {
  const rows: SearchWidget[] = [searchMetrics(view.idle)];
  if (view.preview) rows.push({ kind: 'direct', link: view.linkPage, spacing: 12 });
  if (!view.idle) rows.push(...resultParts());
  if (view.fallback)
    rows.push(
      {
        kind: 'linkChoices',
        edit: '修改关键词',
        keyword: '按关键词搜索',
        prompt: '搜索视频、番剧、影视或粘贴链接',
      },
      { kind: 'linkResult' },
    );
  if (view.discovery) rows.push({ kind: 'searchFailures' });
  if (view.history) rows.push(historyStyle(phone));
  if (view.hot) rows.push(Trending(phone));
  if (view.suggestions) rows.push(suggestionStyle());

  return {
    surface: 'scroll',
    keyboard: true,
    rows: [
      ...rows.map((widget) => ({ kind: 'search', widget }) as const),
      { kind: 'gap', height: 13.6 },
    ],
  };
}
function SearchContents(tree: WidgetTree) {
  const facts = computed(() => searchFacts(tree.state()));
  const model = useSearch(facts);
  const view = model.visible;
  return [
    SearchBar(tree),
    tree.transition(
      Show({ when: () => view().preview, children: () => tree.named('direct') }),
      Show({ when: () => !model.idle(), children: () => SearchResults(tree) }),
      Show({
        when: () => view().fallback,
        children: () => tree.group(tree.named('linkChoices'), tree.named('linkResult')),
      }),
      Show({ when: () => view().discovery, children: () => tree.named('searchFailures') }),
      SearchHistory(tree, model.showHistory, () => view().hot),
      SearchSuggestions(tree, model.showSuggestions),
      tree.named('gap'),
    ),
  ];
}
export function Search(state: PageInput) {
  const facts = searchFacts(state);
  const params = facts.filters ?? {};
  return {
    ...searchSections(visibleSearch(facts), state.w <= 600),
    [template]: SearchContents,
    searchControls: controls({ ...params, filterOpen: state.searchOpen ?? params.filterOpen }),
  };
}

export { filterDisclosure as model } from './composables/filtersOpen';
export { keys as addressKeys } from './components/SearchFilters';
