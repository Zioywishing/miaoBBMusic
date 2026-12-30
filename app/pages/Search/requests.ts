import {
  controls,
  searchPlan,
  submit,
  type SearchInput,
  type Submission,
} from './composables/useSearchFilters';

export { searchTab } from './composables/useSearchFilters';

type Event = SearchInput | Submission | { type: 'controls'; params: Record<string, unknown> };

export function discoveryEvent(input: unknown) {
  if (!input || typeof input !== 'object') throw new Error('发现页事件无效');
  const event = input as Event;
  switch (event.type) {
    case 'controls':
      return controls(event.params);
    case 'submit':
      return submit(event);
    case 'search':
      return searchPlan(event);

    default:
      throw new Error('未知发现页事件');
  }
}
