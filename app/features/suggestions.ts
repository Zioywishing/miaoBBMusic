import type { Capabilities, ReadTask } from '../native/tasks';

export type SuggestionEvent =
  | { type: 'edit'; page: number; text: string; composing: boolean; direct: boolean }
  | { type: 'due'; page: number; text: string; focused: boolean }
  | { type: 'blur' };

export class Suggestions {
  private edit = 0;
  private current: { page: number; term: string; items: string[] } | undefined;
  private index = -1;
  move(page: number, down: boolean) {
    const current = this.current;
    if (!current || current.page !== page || !current.items.length) return;
    const count = current.items.length;
    this.index =
      this.index < 0 ? (down ? 0 : count - 1) : (this.index + (down ? 1 : -1) + count) % count;
    return { ...current, index: this.index };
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
            this.current = { page: draft.page, term: draft.text, items };
            this.index = -1;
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
    this.current = undefined;
    this.index = -1;
    this.request?.cancel();
    this.request = undefined;
    this.draft = undefined;
    if (event.type === 'blur' || event.composing || event.direct || !event.text.trim()) return null;
    this.draft = { page: event.page, text: event.text };
    return 200;
  }
}
