import { bindControls } from '../../composables/useControls';
import { batch, computed, signal } from '@lim/signals-runtime';
import type { DiscussionIntent } from '../../contracts/controls';
export function createDiscussionPane() {
  const focusDismissed = signal<boolean | undefined>(undefined);
  const resetCursor = signal(false);
  const order = signal<'hot' | 'time' | undefined>(undefined);
  const retry = signal<Extract<DiscussionIntent, { kind: 'retryPanel' }> | undefined>(undefined);
  function apply(e: DiscussionIntent) {
    batch(() => {
      if (e.kind === 'dismissFocus') {
        focusDismissed(true);
        return;
      }
      if (e.kind === 'sortComments') order(e.order);
      if (e.kind === 'retryPanel') retry(e);
      resetCursor(true);
    });
  }
  return {
    apply,
    view: computed(() => ({
      watchFocusDismissed: focusDismissed(),
      commentSort: order(),
      ...(resetCursor() ? { commentNext: null, commentOffset: null } : {}),
      _retryPanel: retry()?.panel,
      _retryNonce: retry()?.nonce,
    })),
  };
}
export function discussionPane() {
  const pane = createDiscussionPane();
  return bindControls(
    ['sortComments', 'clearCursor', 'retryPanel', 'dismissFocus'],
    pane.apply,
    pane.view,
  );
}
