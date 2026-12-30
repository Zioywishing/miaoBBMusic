import { signal, computed, batch } from '@lim/signals-runtime';
import type { SuggestionEvent } from '../../../contracts/suggestions';
import type { Capabilities, ReadTask } from '../../../services/reads';

export class Suggestions {
  private edit = 0;
  private readonly matches = signal<{ page: number; term: string; items: string[] } | undefined>(
    undefined,
  );
  private readonly selected = signal(-1);
  private readonly cursor = computed(() => {
    const current = this.matches();
    return current ? { ...current, index: this.selected() } : undefined;
  });
  visible(page: number) {
    const current = this.matches();
    return current?.page === page && current.items.length > 0;
  }
  move(page: number, down: boolean) {
    const current = this.matches();
    if (!current || current.page !== page || !current.items.length) return;
    const count = current.items.length;
    const index = this.selected();
    this.selected(index < 0 ? (down ? 0 : count - 1) : (index + (down ? 1 : -1) + count) % count);
    return this.cursor();
  }
  private request: ReadTask<string[]> | undefined;
  private draft: { page: number; text: string } | undefined;
  constructor(
    private readonly api: Capabilities,
    private readonly publish: (page: number, term: string, items: string[]) => void,
  ) {}

  input(event: SuggestionEvent): number | null {
    if (event.type === 'due') {
      const draft = this.draft;
      this.draft = undefined;
      if (!event.focused || !draft || draft.page !== event.page || draft.text !== event.text)
        return null;
      const revision = this.edit;
      this.request = this.api.suggest(draft.text);
      void this.request.result.then(
        (items) => {
          if (revision === this.edit) {
            this.request = undefined;
            batch(() => {
              this.matches({ page: draft.page, term: draft.text, items });
              this.selected(-1);
            });
            this.publish(draft.page, draft.text, items);
          }
        },
        () => {
          // Suggestions are optional. Leave the submitted query and results intact.
          if (revision === this.edit) this.request = undefined;
        },
      );
      return null;
    }
    this.edit++;
    batch(() => {
      this.matches(undefined);
      this.selected(-1);
    });
    this.request?.cancel();
    this.request = undefined;
    this.draft = undefined;
    if (event.type === 'blur' || event.composing || event.direct || !event.text.trim()) return null;
    this.draft = { page: event.page, text: event.text };
    return 200;
  }
}
