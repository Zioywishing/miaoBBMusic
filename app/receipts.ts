import type { Capabilities, Completion } from './services/reads';
import { Inbox, type InboxEvent, type InboxView } from './stores/inbox';
import type { SuggestionEvent, SuggestionSession } from './contracts/suggestions';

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

export function createEvents(
  api: Capabilities,
  Suggestions: new (
    api: Capabilities,
    publish: (page: number, term: string, items: string[]) => void,
  ) => SuggestionSession,
) {
  let effects: Effects = {};
  const inbox = new Inbox(api, (view, retry) => {
    effects.inbox = view;
    if (retry) effects.retry = retry;
  });
  const suggestions = new Suggestions(api, (page, term, items) => {
    effects.suggestions = { page, term, items };
  });
  return {
    unread: inbox.counts,
    suggestVisible: (page: number) => suggestions.visible(page),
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
        case 'reset':
          effects = { clearSuggestions: true, delayMs: null };
          suggestions.input({ type: 'blur' });
          inbox.input({ type: 'reset' });
          if (event.type === 'close') api.dispose();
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
