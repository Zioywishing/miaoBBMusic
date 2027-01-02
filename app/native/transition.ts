import { SlotKind } from '@lim/ui-core';
import { createSlot, signal, type Scope } from '@lim/signals-runtime';
import { bindMotionMapping } from './motionMapping';
import { DURATION } from '../theme/motion';
interface Timing {
  readonly reduced: boolean;
  readonly transition?:
    | { readonly kind: string; readonly elapsedMs?: number | undefined }
    | null
    | undefined;
  readonly sheetElapsedMs?: number | null | undefined;
}

function createInputs(scope: Scope) {
  const elapsed = createSlot(scope, SlotKind.Vec2, [0, 0]);
  const durations = createSlot(scope, SlotKind.Vec2, [0, 0]);
  const page = createSlot(scope, SlotKind.Scalar, 1);
  const sheet = createSlot(scope, SlotKind.Scalar, 1);
  const search = createSlot(scope, SlotKind.Scalar, 1);
  const fullscreenActive = signal(false);
  const retargets = new Set<() => void>();
  const fullscreenRect = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const fullscreenState = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  bindMotionMapping(scope, (m) => {
    for (const [i, output] of [page, sheet].entries()) {
      const duration = m.read(durations.handle, i);
      m.write(
        output.handle,
        m.select(duration, m.clamp(m.div(m.read(elapsed.handle, i), m.max(1, duration)), 0, 1), 1),
      );
    }
  });
  return {
    slots: {
      elapsed: elapsed.handle,
      page: page.handle,
      sheet: sheet.handle,
      search: search.handle,
      fullscreenRect: fullscreenRect.handle,
      fullscreenActive,
      onRetarget(owner: Scope, sample: () => void) {
        retargets.add(sample);
        owner.onCleanup(() => {
          retargets.delete(sample);
        });
      },
      retarget() {
        for (const sample of retargets) sample();
      },
      fullscreenState: fullscreenState.handle,
    },
    sync(state: Timing) {
      const t = state.transition;
      fullscreenActive(!state.reduced && t?.kind.startsWith('fullscreen-') === true);
      const duration =
        !t || state.reduced || t.kind === 'none'
          ? 0
          : t.kind === 'page' || t.kind === 'cover-fallback'
            ? DURATION.standard
            : DURATION.spatial;
      durations.set([
        duration,
        state.reduced || state.sheetElapsedMs == null ? 0 : DURATION.standard,
      ]);
      elapsed.set([t?.elapsedMs ?? 0, state.sheetElapsedMs ?? 0]);
    },
  };
}
let current: ReturnType<typeof createInputs> | null = null;
export function initializeTransitionInputs(scope: Scope) {
  const inputs = createInputs(scope);
  current = inputs;
  scope.onCleanup(() => {
    if (current === inputs) current = null;
  });
  return inputs.sync;
}
export function tryTransitionInputs() {
  return current?.slots ?? null;
}
export function transitionInputs() {
  if (!current) throw new Error('Transition slots require a mounted scope');
  return current.slots;
}
