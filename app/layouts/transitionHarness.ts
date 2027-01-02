/** Test-only driver. The same declarations and slots are used by the mounted application. */
import { createScope, flushAll } from '@lim/signals-runtime';
import { initializeTransitionInputs, transitionInputs } from '../native/transition';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { flushMockMappings } from '../native/motionMapping';
import { DURATION } from '../theme/motion';
import { LIGHT_PALETTE } from '../theme/tokens';
import { CoverTransitionOverlay } from './CoverTransitionOverlay';
import { createShell, type ShellState } from './Shell';

let mock: ReturnType<typeof createStrictMockLimCore> | undefined;
const scopes: import('@lim/signals-runtime').Scope[] = [];
export function disposeTransitionHarnesses() {
  if (!mock) return;
  scopes.splice(0).forEach((scope) => scope.dispose());
  if (mock.core.engine.slotCount() !== 0) throw new Error('Transition harness leaked slots');
  mock = undefined;
  Reflect.deleteProperty(globalThis, '__lim_core');
}

export function createTransitionHarness(initial: ShellState, touch: boolean) {
  mock ??= createStrictMockLimCore();
  globalThis.__lim_core = mock.core;
  const eng = mock.core.engine;
  const scope = createScope();
  scopes.push(scope);
  const ui = createShell(initial, touch);
  const overlay = CoverTransitionOverlay(scope, {
    width: ui.width,
    height: ui.height,
    palette: () => LIGHT_PALETTE,
  });
  const sync = initializeTransitionInputs(scope);
  const inputs = transitionInputs();
  sync(initial);
  const { pageTransitionSlots: roots, motionSlots: out } = ui.bindTransitions(
    scope,
    inputs,
    overlay.slots,
  );
  function step(u: number) {
    const duration = ui.animation().kind === 'page' ? DURATION.standard : DURATION.spatial;
    eng.setSlot(inputs.elapsed, [duration * u, 0]);
    flushAll();
    flushMockMappings();
  }
  function update(state: ShellState, now: number) {
    sync(ui.update(state, now));
    flushAll();
    flushMockMappings();
  }
  function animation() {
    flushAll();
    const meta = ui.animation();
    const cover = meta.kind.startsWith('cover-'),
      full = meta.kind.startsWith('fullscreen-');
    const [radius, alpha, decorAlpha, decorScale] = eng.getSlot(out.detail);
    const [incomingAlpha, outgoingAlpha, incomingFrameAlpha, outgoingFrameAlpha] = eng.getSlot(
      out.weights,
    );
    return {
      ...meta,
      radius,
      alpha,
      decorAlpha,
      decorScale,
      incomingAlpha,
      outgoingAlpha,
      incomingFrameAlpha,
      outgoingFrameAlpha,
      rect: cover || full ? eng.getSlot(out.rect) : null,
      image: cover ? eng.getSlot(out.image) : null,
      clip: cover || full ? eng.getSlot(out.clip) : null,
      fullscreenProgress: eng.getSlot(inputs.fullscreenState)[0],
      incomingDx: eng.getSlot(roots.incomingTranslation)[2],
      outgoingDx: eng.getSlot(roots.outgoingTranslation)[2],
      startAlpha: eng.getSlot(overlay.slots.startAlphaSlot),
      coverAlpha: eng.getSlot(overlay.slots.coverAlphaSlot),
    };
  }
  return { ...ui, update, animation, step, inputs, roots, out, eng, slots: overlay.slots };
}
