import { computed, signal } from '@lim/signals-runtime';
import { bindControls } from '../../composables/useControls';
export function messagePrompt() {
  const notice = signal<string | undefined>(undefined);
  return Object.assign(
    bindControls<{ kind: 'messageNotice'; value: string }>(
      ['messageNotice'],
      (e) => notice(e.value),
      computed(() => ({ messageNotice: notice() })),
    ),
    { notice: computed(() => notice()) },
  );
}
