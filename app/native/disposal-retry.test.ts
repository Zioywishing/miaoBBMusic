/**
 * P1-07 Disposal Failure Retry Regression Suite (`disposal-retry.test.ts`).
 *
 * Injects transient first-call native destruction errors into every native adapter and
 * native-resource component (`glass.ts`, `scroll.ts`, `motion.ts`, `textInput.ts`, `Image.ts`,
 * `GlassSurface.ts`) and verifies:
 * 1. When the first native destroy throws, the handle/state is preserved (never silently nulled).
 * 2. After clearing the fault, retrying disposal succeeds and releases all native handles & slots.
 * 3. Subsequent disposal calls are 100% idempotent with zero duplicate native destroy invocations.
 */

import { afterEach, describe, expect, test } from 'bun:test';
import { SlotKind } from '@lim/ui-core';
import type {
  LimCoreGlobal,
  NodeHandle,
  ReactiveImageFilterHandle,
  ReactivePictureHandle,
  RuntimeEffectHandle,
} from '@lim/ui-core';
import {
  Show,
  createScope,
  createSlot,
  fixed,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { GlassSurface, type GlassSurfaceMode } from '../components/GlassSurface';
import { Image } from '../components/Image';
import { color4f } from '../theme/tokens';
import {
  createGlassEffects,
  type GlassBackdropSlots,
  type GlassBackdropSpec,
  type LimLiquidGlassGlobal,
} from './glass';
import type { LimMediaImageGlobal } from './mediaImage';
import {
  clearMotionSettledListeners,
  createClockController,
  createElasticController,
  createLiquidLensController,
  createMatrixTweenController,
  createScalarTweenController,
  createSpringController,
  createVec4TweenController,
  type LimMotionGlobal,
} from './motion';
import {
  clearPrimaryScrolls,
  clearScrollStateListeners,
  createScrollController,
  getPrimaryScrollId,
  registerPrimaryScroll,
  type LimScrollGlobal,
} from './scroll';
import {
  EMPTY_TEXT_EDIT_EFFECTS,
  clearTextInputHostListeners,
  createTextInputController,
  dispatchTextInputHostEvent,
  registerTextInputHostListener,
  type LimTextInputGlobal,
  type TextEditingSnapshot,
} from './textInput';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_liquid_glass?: LimLiquidGlassGlobal | undefined;
  __lim_scroll?: LimScrollGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_text_input?: LimTextInputGlobal | undefined;
  __lim_media_image?: LimMediaImageGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function setupMockCore() {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(0, { width: 800, height: 600 }, 2.0);
  return { mock, root };
}

function assertZeroLeaks(mock: ReturnType<typeof createStrictMockLimCore>) {
  expect(mock.core.engine.slotCount()).toBe(0);
  expect(mock.liveEffectCount()).toBe(0);
  expect(mock.liveReactiveCount()).toBe(0);
  expect(mock.livePictureCount()).toBe(0);
}

afterEach(() => {
  clearMotionSettledListeners();
  clearScrollStateListeners();
  clearPrimaryScrolls();
  clearTextInputHostListeners();
  g.__lim_liquid_glass = undefined;
  g.__lim_scroll = undefined;
  g.__lim_motion = undefined;
  g.__lim_text_input = undefined;
  g.__lim_media_image = undefined;
  g.__lim_core = undefined;
});

describe('P1-07 disposal failure retry & idempotency', () => {
  test('glass.ts: createGlassEffects preserves id on destroyEffects throw, cleans up on retry, and is idempotent', () => {
    const { mock } = setupMockCore();
    const liveEffects = new Set<number>();
    let nextId = 1;
    let failDestroy = true;
    let destroyAttempts = 0;

    g.__lim_liquid_glass = {
      GLASS_SHADOW_PAD: 24,
      compileEffects() {
        const id = nextId++;
        liveEffects.add(id);
        return id;
      },
      destroyEffects(id) {
        destroyAttempts++;
        if (failDestroy) {
          throw new Error(`transient destroyEffects failure (${id})`);
        }
        if (!liveEffects.delete(id)) {
          throw new Error(`double destroyEffects (${id})`);
        }
      },
      bindBackdrop() {
        throw new Error('unused');
      },
      bindDeviceBackdrop() {
        throw new Error('unused');
      },
      bindShadow() {
        throw new Error('unused');
      },
    };

    // 1. Direct handle.dispose() retry path
    const s1 = createScope();
    const fx1 = createGlassEffects(s1);
    expect(fx1.id).toBe(1);
    expect(liveEffects.has(1)).toBe(true);

    expect(() => fx1.dispose()).toThrow(/transient destroyEffects/);
    expect(destroyAttempts).toBe(1);
    expect(fx1.id).toBe(1);
    expect(liveEffects.has(1)).toBe(true);

    failDestroy = false;
    fx1.dispose();
    expect(destroyAttempts).toBe(2);
    expect(fx1.id).toBeNull();
    expect(liveEffects.size).toBe(0);

    // Second dispose + scope.dispose() must be idempotent
    fx1.dispose();
    s1.dispose();
    expect(destroyAttempts).toBe(2);

    // 2. Scope-driven dispose() retry path (NativeResourcePhase.Effect)
    failDestroy = true;
    destroyAttempts = 0;
    const s2 = createScope();
    const fx2 = createGlassEffects(s2);
    expect(fx2.id).toBe(2);

    expect(() => s2.dispose()).toThrow(/transient destroyEffects/);
    expect(destroyAttempts).toBe(1);
    expect(fx2.id).toBe(2);
    expect(s2.disposed).toBe(false);
    expect(liveEffects.has(2)).toBe(true);

    failDestroy = false;
    s2.dispose();
    expect(destroyAttempts).toBe(2);
    expect(fx2.id).toBeNull();
    expect(s2.disposed).toBe(true);
    expect(liveEffects.size).toBe(0);

    // Third dispose is idempotent
    s2.dispose();
    fx2.dispose();
    expect(destroyAttempts).toBe(2);

    assertZeroLeaks(mock);
  });

  test('scroll.ts: createScrollController preserves id & subscriptions on destroy/unsubscribe throw, cleans up on retry, and is idempotent', () => {
    const { mock } = setupMockCore();
    const liveIds = new Set<number>();
    const subscribedIds = new Set<number>();
    let nextId = 1;
    let failUnsubscribe = false;
    let failDestroy = false;
    let unsubscribeAttempts = 0;
    let destroyAttempts = 0;

    g.__lim_scroll = {
      create() {
        const id = nextId++;
        liveIds.add(id);
        return id;
      },
      setBounds() {},
      scrollTo() {},
      animateTo() {},
      cancel() {},
      offset() {
        return [0, 0];
      },
      subscribe(id) {
        subscribedIds.add(id);
      },
      unsubscribe(id) {
        unsubscribeAttempts++;
        if (failUnsubscribe) {
          throw new Error(`transient scroll unsubscribe failure (${id})`);
        }
        subscribedIds.delete(id);
      },
      destroy(id) {
        destroyAttempts++;
        if (failDestroy) {
          throw new Error(`transient scroll destroy failure (${id})`);
        }
        if (!liveIds.delete(id)) {
          throw new Error(`double scroll destroy (${id})`);
        }
      },
    };

    const scope = createScope();
    const slot = createSlot(scope, SlotKind.Vec2, [0, 0]);
    const ctrl = createScrollController(scope, slot.handle, { axes: 'vertical' });
    expect(ctrl.id).toBe(1);
    ctrl.subscribe(() => {});
    registerPrimaryScroll(1);
    expect(getPrimaryScrollId()).toBe(1);
    expect(subscribedIds.has(1)).toBe(true);

    // First failure during unsubscribe preserves id and primary scroll
    failUnsubscribe = true;
    expect(() => ctrl.destroy()).toThrow(/transient scroll unsubscribe/);
    expect(unsubscribeAttempts).toBe(1);
    expect(destroyAttempts).toBe(0);
    expect(ctrl.id).toBe(1);
    expect(liveIds.has(1)).toBe(true);
    expect(getPrimaryScrollId()).toBe(1);

    // Next failure during native destroy preserves id and primary scroll
    failUnsubscribe = false;
    failDestroy = true;
    expect(() => ctrl.destroy()).toThrow(/transient scroll destroy/);
    expect(destroyAttempts).toBe(1);
    expect(ctrl.id).toBe(1);
    expect(liveIds.has(1)).toBe(true);
    expect(getPrimaryScrollId()).toBe(1);

    // Clear fault -> retry succeeds, clears id, listeners, and primary scroll
    failDestroy = false;
    ctrl.destroy();
    expect(destroyAttempts).toBe(2);
    expect(ctrl.id).toBeNull();
    expect(liveIds.size).toBe(0);
    expect(subscribedIds.size).toBe(0);
    expect(getPrimaryScrollId()).toBeNull();

    // Subsequent destroy() and scope.dispose() are idempotent
    ctrl.destroy();
    scope.dispose();
    expect(destroyAttempts).toBe(2);

    assertZeroLeaks(mock);
  });

  test('motion.ts: Spring, Elastic, LiquidLens, Clock, ScalarTween, Vec4Tween, and MatrixTween preserve id on destroy throw, recover on retry, and are idempotent', () => {
    const { mock } = setupMockCore();

    const liveSprings = new Set<number>();
    const liveElastics = new Set<number>();
    const liveLenses = new Set<number>();
    const liveClocks = new Set<number>();
    const liveTweens = new Set<number>();

    const attempts = {
      spring: 0,
      elastic: 0,
      lens: 0,
      clock: 0,
      tween: 0,
    };
    const failFlags = {
      spring: true,
      elastic: true,
      lens: true,
      clock: true,
      tween: true,
    };

    let nextId = 1;

    g.__lim_motion = {
      createSpring() {
        const id = nextId++;
        liveSprings.add(id);
        return id;
      },
      setSpringTarget() {},
      snapSpring() {},
      impulseSpring() {},
      destroySpring(id) {
        attempts.spring++;
        if (failFlags.spring) throw new Error(`transient destroySpring (${id})`);
        if (!liveSprings.delete(id)) throw new Error(`double destroySpring (${id})`);
      },

      createLiquidLens() {
        const id = nextId++;
        liveLenses.add(id);
        return id;
      },
      setLensTarget() {},
      snapLens() {},
      impulseLens() {},
      destroyLiquidLens(id) {
        attempts.lens++;
        if (failFlags.lens) throw new Error(`transient destroyLiquidLens (${id})`);
        if (!liveLenses.delete(id)) throw new Error(`double destroyLiquidLens (${id})`);
      },

      createHero() {
        return nextId++;
      },
      setHeroState() {},
      impulseHero() {},
      destroyHero() {},

      createElastic() {
        const id = nextId++;
        liveElastics.add(id);
        return id;
      },
      setElasticTarget() {},
      impulseElastic() {},
      snapElastic() {},
      destroyElastic(id) {
        attempts.elastic++;
        if (failFlags.elastic) throw new Error(`transient destroyElastic (${id})`);
        if (!liveElastics.delete(id)) throw new Error(`double destroyElastic (${id})`);
      },

      createClock() {
        const id = nextId++;
        liveClocks.add(id);
        return id;
      },
      setClockRunning() {},
      destroyClock(id) {
        attempts.clock++;
        if (failFlags.clock) throw new Error(`transient destroyClock (${id})`);
        if (!liveClocks.delete(id)) throw new Error(`double destroyClock (${id})`);
      },

      createScalarTween() {
        const id = nextId++;
        liveTweens.add(id);
        return id;
      },
      createVec4Tween() {
        const id = nextId++;
        liveTweens.add(id);
        return id;
      },
      createMatrixTween() {
        const id = nextId++;
        liveTweens.add(id);
        return id;
      },
      startScalarTween() {
        return 1;
      },
      startVec4Tween() {
        return 1;
      },
      startMatrixTween() {
        return 1;
      },
      snapScalarTween() {},
      snapVec4Tween() {},
      snapMatrixTween() {},
      setMatrixTweenPivot() {},
      cancelTween() {},
      destroyTween(id) {
        attempts.tween++;
        if (failFlags.tween) throw new Error(`transient destroyTween (${id})`);
        if (!liveTweens.delete(id)) throw new Error(`double destroyTween (${id})`);
      },

      isActive: () => false,
      hasActiveAnimations: () => false,
    };

    const scope = createScope();
    const scalarSlot = createSlot(scope, SlotKind.Scalar, 0);
    const matrixSlot = createSlot(scope, SlotKind.Matrix, mock.core.skia.Matrix.identity());
    const vec4Slot = createSlot(scope, SlotKind.Vec4, [0, 0, 100, 40]);

    // 1. Spring
    const spring = createSpringController(scope, scalarSlot.handle, {
      stiffness: 300,
      damping: 28,
    });
    const springId = spring.id!;
    expect(springId).toBeGreaterThan(0);
    expect(() => spring.destroy()).toThrow(/transient destroySpring/);
    expect(spring.id).toBe(springId);
    expect(liveSprings.has(springId)).toBe(true);
    failFlags.spring = false;
    spring.destroy();
    expect(spring.id).toBeNull();
    expect(liveSprings.size).toBe(0);
    spring.destroy();
    expect(attempts.spring).toBe(2);

    // 2. Elastic
    const elastic = createElasticController(scope, matrixSlot.handle, {
      stiffnessX: 300,
      dampingX: 28,
    });
    const elasticId = elastic.id!;
    expect(() => elastic.destroy()).toThrow(/transient destroyElastic/);
    expect(elastic.id).toBe(elasticId);
    expect(liveElastics.has(elasticId)).toBe(true);
    failFlags.elastic = false;
    elastic.destroy();
    expect(elastic.id).toBeNull();
    expect(liveElastics.size).toBe(0);
    elastic.destroy();
    expect(attempts.elastic).toBe(2);

    // 3. LiquidLens
    const lens = createLiquidLensController(scope, vec4Slot.handle, {
      stiffness: 300,
      damping: 26,
      x: 0,
      y: 0,
      width: 60,
      height: 40,
    });
    const lensId = lens.id!;
    expect(() => lens.destroy()).toThrow(/transient destroyLiquidLens/);
    expect(lens.id).toBe(lensId);
    expect(liveLenses.has(lensId)).toBe(true);
    failFlags.lens = false;
    lens.destroy();
    expect(lens.id).toBeNull();
    expect(liveLenses.size).toBe(0);
    lens.destroy();
    expect(attempts.lens).toBe(2);

    // 4. Clock
    const clock = createClockController(scope, scalarSlot.handle, 1);
    const clockId = clock.id!;
    expect(() => clock.destroy()).toThrow(/transient destroyClock/);
    expect(clock.id).toBe(clockId);
    expect(liveClocks.has(clockId)).toBe(true);
    failFlags.clock = false;
    clock.destroy();
    expect(clock.id).toBeNull();
    expect(liveClocks.size).toBe(0);
    clock.destroy();
    expect(attempts.clock).toBe(2);

    // 5. ScalarTween
    const scalarTween = createScalarTweenController(scope, scalarSlot.handle, { initial: 0 });
    const scalarTweenId = scalarTween.id!;
    failFlags.tween = true;
    const beforeScalar = attempts.tween;
    expect(() => scalarTween.destroy()).toThrow(/transient destroyTween/);
    expect(scalarTween.id).toBe(scalarTweenId);
    expect(liveTweens.has(scalarTweenId)).toBe(true);
    failFlags.tween = false;
    scalarTween.destroy();
    expect(scalarTween.id).toBeNull();
    expect(liveTweens.has(scalarTweenId)).toBe(false);
    scalarTween.destroy();
    expect(attempts.tween).toBe(beforeScalar + 2);

    // 6. Vec4Tween
    const vec4Tween = createVec4TweenController(scope, vec4Slot.handle, {
      initial: [0, 0, 10, 10],
    });
    const vec4TweenId = vec4Tween.id!;
    failFlags.tween = true;
    const beforeVec4 = attempts.tween;
    expect(() => vec4Tween.destroy()).toThrow(/transient destroyTween/);
    expect(vec4Tween.id).toBe(vec4TweenId);
    expect(liveTweens.has(vec4TweenId)).toBe(true);
    failFlags.tween = false;
    vec4Tween.destroy();
    expect(vec4Tween.id).toBeNull();
    expect(liveTweens.has(vec4TweenId)).toBe(false);
    vec4Tween.destroy();
    expect(attempts.tween).toBe(beforeVec4 + 2);

    // 7. MatrixTween
    const matrixTween = createMatrixTweenController(scope, matrixSlot.handle, {
      pivot: [50, 25],
      initial: [1, 1, 0, 0],
    });
    const matrixTweenId = matrixTween.id!;
    failFlags.tween = true;
    const beforeMatrix = attempts.tween;
    expect(() => matrixTween.destroy()).toThrow(/transient destroyTween/);
    expect(matrixTween.id).toBe(matrixTweenId);
    expect(liveTweens.has(matrixTweenId)).toBe(true);
    failFlags.tween = false;
    matrixTween.destroy();
    expect(matrixTween.id).toBeNull();
    expect(liveTweens.has(matrixTweenId)).toBe(false);
    matrixTween.destroy();
    expect(attempts.tween).toBe(beforeMatrix + 2);

    // Scope disposal after all controllers are destroyed must not trigger any duplicate destroys
    scope.dispose();
    expect(attempts).toEqual({ spring: 2, elastic: 2, lens: 2, clock: 2, tween: 6 });
    expect(liveSprings.size).toBe(0);
    expect(liveElastics.size).toBe(0);
    expect(liveLenses.size).toBe(0);
    expect(liveClocks.size).toBe(0);
    expect(liveTweens.size).toBe(0);
    assertZeroLeaks(mock);
  });

  test('textInput.ts: createTextInputController preserves id & host listener on destroy throw, recovers on retry, and is idempotent', () => {
    const liveIds = new Set<number>();
    let nextId = 1;
    let failDestroy = true;
    let destroyAttempts = 0;
    let detachAttempts = 0;

    const emptySnap: TextEditingSnapshot = {
      text: '',
      selectionBase: 0,
      selectionExtent: 0,
      affinity: 'downstream',
      composingStart: null,
      composingEnd: null,
      scrollX: 0,
      canUndo: false,
      canRedo: false,
      revision: 0,
    };

    g.__lim_text_input = {
      create() {
        const id = nextId++;
        liveIds.add(id);
        return id;
      },
      destroy(id) {
        destroyAttempts++;
        if (failDestroy) {
          throw new Error(`transient textInput destroy failure (${id})`);
        }
        if (!liveIds.delete(id)) {
          throw new Error(`double textInput destroy (${id})`);
        }
        return true;
      },
      value: () => emptySnap,
      setText: () => EMPTY_TEXT_EDIT_EFFECTS,
      setValue: () => EMPTY_TEXT_EDIT_EFFECTS,
      applyImeValue: () => EMPTY_TEXT_EDIT_EFFECTS,
      applyAction: () => EMPTY_TEXT_EDIT_EFFECTS,
      selectPosition: () => EMPTY_TEXT_EDIT_EFFECTS,
      selectWord: () => EMPTY_TEXT_EDIT_EFFECTS,
      beginSelectionDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      beginWordSelectionDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      updateSelectionDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      endSelectionDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      beginHandleDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      updateHandleDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      endHandleDrag: () => EMPTY_TEXT_EDIT_EFFECTS,
      clampViewportScroll: () => ({ changed: false, scrollX: 0 }),
      panViewportScroll: () => ({ changed: false, scrollX: 0 }),
      autoScrollVelocity: () => 0,
      stepAutoScroll: () => ({ changed: false, scrollX: 0 }),
      focus() {},
      blur() {},
      detach() {
        detachAttempts++;
      },
    };

    const scope = createScope();
    const ctrl = createTextInputController(scope);
    expect(ctrl.id).toBe(1);

    let hostEvents = 0;
    registerTextInputHostListener(1, {
      onHostImeSync: () => {
        hostEvents++;
      },
      onHostSubmit: () => {},
      onHostBlur: () => {},
    });
    ctrl.focusHost(1 as unknown as NodeHandle, {
      multiline: false,
      search: false,
      placeholder: '',
      fontSize: 14,
      inkArgb: -1,
      mutedArgb: -1,
    });

    // First destroy fails -> id & listener remain intact
    expect(() => ctrl.destroy()).toThrow(/transient textInput destroy/);
    expect(destroyAttempts).toBe(1);
    expect(detachAttempts).toBe(1);
    expect(ctrl.id).toBe(1);
    expect(liveIds.has(1)).toBe(true);
    expect(dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: 1 })).toBe(true);
    expect(hostEvents).toBe(1);

    // Clear fault -> retry succeeds, nulls id, drops host listener
    failDestroy = false;
    ctrl.destroy();
    expect(destroyAttempts).toBe(2);
    expect(ctrl.id).toBeNull();
    expect(liveIds.size).toBe(0);
    expect(dispatchTextInputHostEvent({ kind: 'imeSync', controllerId: 1 })).toBe(false);

    // Repeated destroy and scope.dispose are idempotent
    ctrl.destroy();
    scope.dispose();
    expect(destroyAttempts).toBe(2);
  });

  test('Image.ts: unbind and destroyPicture preserve handles on first-call throw, recover on retry, and are idempotent', () => {
    const { mock, root } = setupMockCore();

    const liveBindings = new Set<number>();
    let nextId = 1;
    let failUnbind = false;
    let unbindAttempts = 0;
    let failDestroyPicture = false;
    let destroyPictureAttempts = 0;

    mock.setOnDestroyPictureHook(() => {
      destroyPictureAttempts++;
      if (failDestroyPicture) {
        throw new Error('transient destroyPicture failure');
      }
    });

    g.__lim_media_image = {
      bind() {
        const id = nextId++;
        liveBindings.add(id);
        const picture = mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
        return { id, picture };
      },
      update: () => true,
      unbind(id) {
        unbindAttempts++;
        if (failUnbind) {
          throw new Error(`transient media unbind failure (${id})`);
        }
        if (!liveBindings.delete(id)) {
          throw new Error(`double media unbind (${id})`);
        }
        return true;
      },
    };

    // 1. Direct unmount: unbind fails on 1st call, recovers on 2nd, idempotent on 3rd
    const app1 = mountLimApp(
      (s) =>
        Image(s, {
          assetKey: fixed('cover:retry-unbind'),
          role: fixed('cover'),
          width: fixed(160),
          height: fixed(90),
          radius: fixed(12),
        }),
      { viewport: 0, root },
    );
    expect(liveBindings.has(1)).toBe(true);
    expect(mock.livePictureCount()).toBe(1);

    failUnbind = true;
    expect(() => app1.unmount()).toThrow(/transient media unbind/);
    expect(unbindAttempts).toBe(1);
    expect(liveBindings.has(1)).toBe(true);
    expect(app1.scope.disposed).toBe(false);

    failUnbind = false;
    app1.unmount();
    expect(unbindAttempts).toBe(2);
    expect(liveBindings.size).toBe(0);
    expect(app1.scope.disposed).toBe(true);
    assertZeroLeaks(mock);

    app1.unmount();
    expect(unbindAttempts).toBe(2);

    // 2. Direct unmount: destroyPicture fails on 1st call, recovers on 2nd, idempotent on 3rd
    unbindAttempts = 0;
    destroyPictureAttempts = 0;
    const app2 = mountLimApp(
      (s) =>
        Image(s, {
          assetKey: fixed('cover:retry-picture'),
          role: fixed('cover'),
          width: fixed(160),
          height: fixed(90),
        }),
      { viewport: 0, root },
    );
    expect(liveBindings.has(2)).toBe(true);
    expect(mock.livePictureCount()).toBe(1);

    failDestroyPicture = true;
    expect(() => app2.unmount()).toThrow(/transient destroyPicture/);
    expect(destroyPictureAttempts).toBe(1);
    expect(mock.livePictureCount()).toBe(1);
    expect(app2.scope.disposed).toBe(false);

    failDestroyPicture = false;
    app2.unmount();
    expect(destroyPictureAttempts).toBe(2);
    expect(mock.livePictureCount()).toBe(0);
    expect(app2.scope.disposed).toBe(true);
    assertZeroLeaks(mock);

    app2.unmount();
    expect(destroyPictureAttempts).toBe(2);

    // 3. Deferred disposal inside Show branch: both unbind and destroyPicture fail first, recover on flushDeferredDisposals
    unbindAttempts = 0;
    destroyPictureAttempts = 0;
    const visible = signal(true);
    const app3 = mountLimApp(
      () =>
        Show({
          when: visible,
          children: (branchScope) =>
            Image(branchScope, {
              assetKey: fixed('cover:retry-deferred'),
              role: fixed('cover'),
              width: fixed(160),
              height: fixed(90),
            }),
        }),
      { viewport: 0, root },
    );
    expect(liveBindings.has(3)).toBe(true);
    expect(mock.livePictureCount()).toBe(1);

    failUnbind = true;
    failDestroyPicture = true;
    expect(() => visible(false)).toThrow(/transient media unbind/);
    expect(unbindAttempts).toBe(1);
    expect(destroyPictureAttempts).toBe(1);
    expect(liveBindings.has(3)).toBe(true);
    expect(mock.livePictureCount()).toBe(1);

    failUnbind = false;
    failDestroyPicture = false;
    flushDeferredDisposals();
    expect(unbindAttempts).toBe(2);
    expect(destroyPictureAttempts).toBe(2);
    expect(liveBindings.size).toBe(0);
    expect(mock.livePictureCount()).toBe(0);

    // Second flush is idempotent
    flushDeferredDisposals();
    expect(unbindAttempts).toBe(2);
    expect(destroyPictureAttempts).toBe(2);

    app3.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('GlassSurface.ts: destroyReactive preserves activeLiquidFilter & dependent slots on first throw, recovers cleanly on retry, and is idempotent', () => {
    const { mock, root } = setupMockCore();

    const liveEffects = new Set<number>();
    const effByFilter = new Map<ReactiveImageFilterHandle, RuntimeEffectHandle>();
    let nextEffId = 1;
    let failDestroyReactive = false;
    let destroyReactiveAttempts = 0;

    const origDestroyReactive = mock.core.skia.destroyReactive.bind(mock.core.skia);
    mock.core.skia.destroyReactive = (handle) => {
      destroyReactiveAttempts++;
      if (failDestroyReactive) {
        throw new Error('transient destroyReactive failure');
      }
      origDestroyReactive(handle);
      const paired = effByFilter.get(handle as ReactiveImageFilterHandle);
      if (paired !== undefined) {
        effByFilter.delete(handle as ReactiveImageFilterHandle);
        mock.core.skia.destroyRuntimeEffect(paired);
      }
    };

    const bindTracked = (
      _spec: GlassBackdropSpec,
      slots: GlassBackdropSlots,
    ): ReactiveImageFilterHandle => {
      const eff = mock.core.skia.compileRuntimeShader('half4 main(float2 p) { return half4(1); }');
      const filter = mock.core.skia.bindBackdropFilter({
        kind: 'runtimeShader',
        effect: eff,
        sampleRadius: 4,
        childShaderName: 'u_bg',
        uniforms: {
          u_viewport: slots.viewportMeta,
          u_track: slots.trackGeom,
          u_optics_a: slots.opticsA,
          u_optics_b: slots.opticsB,
          u_lift: slots.lensLift,
        },
      });
      effByFilter.set(filter, eff);
      return filter;
    };

    g.__lim_liquid_glass = {
      GLASS_SHADOW_PAD: 24,
      compileEffects() {
        const id = nextEffId++;
        liveEffects.add(id);
        return id;
      },
      destroyEffects(id) {
        if (!liveEffects.delete(id)) {
          throw new Error(`double destroyEffects (${id})`);
        }
      },
      bindBackdrop(_id, spec, slots) {
        return bindTracked(spec, slots);
      },
      bindDeviceBackdrop(_id, spec, slots) {
        return bindTracked(spec, slots);
      },
      bindShadow() {
        throw new Error('unused');
      },
    };

    // 1. Scope unmount retry: destroyReactive fails first -> reactive filter + bound slots retained;
    //    clearing fault and retrying unmount releases reactive filter, effects, and every slot.
    const app1 = mountLimApp(
      (s) =>
        GlassSurface(s, {
          mode: fixed('liquid'),
          material: fixed('clear'),
          width: fixed(240),
          height: fixed(60),
          radius: fixed(30),
          light: fixed(false),
          dpr: fixed(2),
        }),
      { viewport: 0, root },
    );
    expect(mock.liveReactiveCount()).toBe(1);
    expect(mock.core.engine.slotCount()).toBe(10);
    expect(liveEffects.size).toBe(1);

    failDestroyReactive = true;
    expect(() => app1.unmount()).toThrow(/transient destroyReactive/);
    expect(destroyReactiveAttempts).toBe(1);
    expect(mock.liveReactiveCount()).toBe(1);
    // Slots referenced by the still-live ReactiveImageFilter must also be retained (SlotInUse).
    expect(mock.core.engine.slotCount()).toBeGreaterThan(0);
    expect(app1.scope.disposed).toBe(false);

    failDestroyReactive = false;
    app1.unmount();
    expect(destroyReactiveAttempts).toBe(2);
    expect(app1.scope.disposed).toBe(true);
    expect(liveEffects.size).toBe(0);
    assertZeroLeaks(mock);

    // Third unmount is completely idempotent
    app1.unmount();
    expect(destroyReactiveAttempts).toBe(2);

    // 2. Mode switch retirement (`liquid` -> `tint`): deferred destroyReactive fails first, recovers on flushDeferredDisposals
    destroyReactiveAttempts = 0;
    const modeSig = signal<GlassSurfaceMode>('liquid');
    const app2 = mountLimApp(
      (s) =>
        GlassSurface(s, {
          mode: modeSig,
          material: fixed('clear'),
          width: fixed(200),
          height: fixed(52),
          radius: fixed(26),
          light: fixed(true),
          dpr: fixed(2),
        }),
      { viewport: 0, root },
    );
    expect(mock.liveReactiveCount()).toBe(1);

    failDestroyReactive = true;
    expect(() => modeSig('tint')).toThrow(/transient destroyReactive/);
    expect(destroyReactiveAttempts).toBe(1);
    expect(mock.liveReactiveCount()).toBe(1);

    failDestroyReactive = false;
    flushDeferredDisposals();
    expect(destroyReactiveAttempts).toBe(2);
    expect(mock.liveReactiveCount()).toBe(0);

    // Subsequent flush is idempotent
    flushDeferredDisposals();
    expect(destroyReactiveAttempts).toBe(2);

    // Clean unmount
    app2.unmount();
    flushAll();
    flushDeferredDisposals();
    expect(liveEffects.size).toBe(0);
    assertZeroLeaks(mock);
    expect(color4f('#ffffff')).toEqual([1, 1, 1, 1]);
  });
});
