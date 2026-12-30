import type { SearchFacts } from '../../../contracts/sections';
import { computed, type Accessor } from '@lim/signals-runtime';
export function visibleSearch(s: SearchFacts) {
  const linkPage = !!(!s.literal && s.results && (s.link || (s.pending && s.short && s.matches)));
  const idle = !s.results || linkPage;
  const fallback = idle && linkPage && !s.preview && s.matches;
  const discovery = idle && !fallback && !s.draft && !s.preview;
  return {
    idle,
    linkPage,
    fallback,
    discovery,
    history: discovery && s.history && s.historyEnabled !== false,
    hot: discovery && s.hot,
    suggestions: !s.preview && s.draft && s.editing && s.suggest,
    preview: s.preview,
  };
}
export function useSearch(read: Accessor<SearchFacts>) {
  const visible = computed(() => visibleSearch(read()));
  const idle = computed(() => visible().idle);
  const showHistory = computed(() => visible().history);
  const showSuggestions = computed(() => visible().suggestions);
  return { visible, idle, showHistory, showSuggestions };
}
