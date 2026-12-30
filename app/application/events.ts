import type { Capabilities, Completion } from '../native/tasks';
import { Inbox, type InboxEvent, type InboxView } from '../features/inbox';
import { Suggestions, type SuggestionEvent } from '../features/suggestions';

type Input =
  | { type: 'moveSuggestion'; page: number; down: boolean }
  | SuggestionEvent
  | InboxEvent
  | { type: 'complete'; results: Completion[] }
  | { type: 'close' };
type Effects = {
  delayMs?: number | null;
  inbox?: InboxView;
  retry?: string;
  clearSuggestions?: boolean;
  suggestions?: { index?: number; page: number; term: string; items: string[] };
};

export function createEvents(api: Capabilities) {
  let effects: Effects = {};
  const inbox = new Inbox(api, (view, retry) => {
    effects.inbox = view;
    if (retry) effects.retry = retry;
  });
  const suggestions = new Suggestions(api, (page, term, items) => {
    effects.suggestions = { page, term, items };
  });
  return {
    dispatch_batch(event: Input) {
      switch (event.type) {
        case 'complete':
          for (const result of event.results) api.complete(result);
          break;
        case 'moveSuggestion': {
          const value = suggestions.move(event.page, event.down);
          if (value) effects.suggestions = value;
          break;
        }
        case 'edit':
        case 'due':
        case 'blur':
          if (event.type !== 'due') {
            effects.clearSuggestions = true;
            delete effects.suggestions;
          }
          effects.delayMs = suggestions.input(event);
          break;
        case 'close':
          suggestions.input({ type: 'blur' });
          inbox.input({ type: 'reset' });
          api.dispose();
          break;
        default:
          inbox.input(event);
      }
      return null;
    },
    take_effects() {
      const committed = effects;
      effects = {};
      return committed;
    },
  };
}
