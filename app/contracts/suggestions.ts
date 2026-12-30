export type SuggestionEvent =
  | { type: 'edit'; page: number; text: string; composing: boolean; direct: boolean }
  | { type: 'due'; page: number; text: string; focused: boolean }
  | { type: 'blur' };

export interface SuggestionSession {
  visible(page: number): boolean;
  input(event: SuggestionEvent): number | null;
  move(
    page: number,
    down: boolean,
  ): { index: number; page: number; term: string; items: string[] } | undefined;
}
