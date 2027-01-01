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
import { ClipScope, DrawOpKind, HitMode, NodeShapeKind, SlotKind } from '@lim/ui-core';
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
import {
  GlassSurface,
  type GlassSurfaceDynamicInfo,
  type GlassSurfaceMode,
} from '../components/GlassSurface';
import { Image } from '../components/Image';
import { color4f } from '../theme/tokens';
import {
  computeGlassSpaceMatrix,
  computeGlassSpaceScale,
  createGlassEffects,
  type GlassBackdropSlots,
  type GlassBackdropSpec,
  type LimLiquidGlassGlobal,
} from './glass';
import {
  bindGlassLensMotion,
  bindSearchGlassFlight,
  hostGlassMotion,
  type GlassLensMotionSpec,
  type LimGlassMotionGlobal,
  type SearchGlassFlightSpec,
} from './glassMotion';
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
  __lim_glass_motion?: LimGlassMotionGlobal | undefined;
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
  g.__lim_glass_motion = undefined;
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
          shadow: fixed(false),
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
          shadow: fixed(false),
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

  test('glass.ts: computeGlassSpaceScale and computeGlassSpaceMatrix align physical pixels', () => {
    expect(computeGlassSpaceScale('liquid', 2.5, true)).toBe(2.5);
    expect(computeGlassSpaceScale('liquid', 2.5, false)).toBe(1);
    expect(computeGlassSpaceScale('performance', 2.5, true)).toBe(1);
    expect(computeGlassSpaceScale('blur', 2.5, true)).toBe(1);
    expect(computeGlassSpaceScale('tint', 2.5, true)).toBe(1);

    expect(computeGlassSpaceMatrix(12.3, 45.7, 1)).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);
    expect(computeGlassSpaceMatrix(0, 0, 2)).toEqual([0.5, 0, 0, 0, 0.5, 0, 0, 0, 1]);

    const m = computeGlassSpaceMatrix(12.3, 45.7, 1.5);
    expect(m[0]).toBeCloseTo(1 / 1.5, 6);
    expect(m[4]).toBeCloseTo(1 / 1.5, 6);
    // (12.3 + tx) * 1.5 = 18.0 (exact integer physical pixel)
    expect((12.3 + m[2]) * 1.5).toBeCloseTo(18, 6);
    // (45.7 + ty) * 1.5 = 69.0 (exact integer physical pixel)
    expect((45.7 + m[5]) * 1.5).toBeCloseTo(69, 6);
  });

  test('glassMotion.ts: bindGlassLensMotion & bindSearchGlassFlight preserve bindingId on unbind throw, recover on retry, and are idempotent', () => {
    const { mock } = setupMockCore();

    expect(hostGlassMotion()).toBeNull();
    const fallbackScope = createScope();
    const fallbackMat = createSlot(
      fallbackScope,
      SlotKind.Matrix,
      mock.core.skia.Matrix.identity(),
    );
    const fallbackVec4 = createSlot(fallbackScope, SlotKind.Vec4, [0, 0, 64, 64]);
    const fallbackScalar = createSlot(fallbackScope, SlotKind.Scalar, 1);

    const lensSpec: GlassLensMotionSpec = {
      stageWidth: 400,
      stageHeight: 225,
      diameter: 64,
      dpr: 2,
      spaceScale: 2,
      performance: false,
      shown: true,
      reduced: false,
      followStageFlight: true,
    };
    const searchSpec: SearchGlassFlightSpec = {
      role: 'active',
      destRect: [16, 48, 328, 44],
      dpr: 2,
      spaceScale: 2,
      light: false,
      performance: false,
    };

    const noopLens = bindGlassLensMotion(
      fallbackScope,
      {
        translationSlot: fallbackMat.handle,
        shapeRectSlot: fallbackVec4.handle,
        opacitySlot: fallbackScalar.handle,
        iconMatrixSlot: fallbackMat.handle,
        hitMatrixSlot: fallbackMat.handle,
      },
      lensSpec,
    );
    expect(noopLens.id).toBeNull();
    expect(noopLens.update(lensSpec)).toBe(false);
    noopLens.dispose();

    const noopFlight = bindSearchGlassFlight(
      fallbackScope,
      {
        searchShift: fallbackMat.handle,
        searchIconShift: fallbackMat.handle,
        searchTextShift: fallbackMat.handle,
        searchBodyShift: fallbackMat.handle,
        searchBodyAlpha: fallbackScalar.handle,
        searchChromeShift: fallbackMat.handle,
        searchChromeAlpha: fallbackScalar.handle,
        pillTranslation: fallbackMat.handle,
        pillShapeRect: fallbackVec4.handle,
      },
      searchSpec,
    );
    expect(noopFlight.id).toBeNull();
    expect(noopFlight.update(searchSpec)).toBe(false);
    noopFlight.dispose();
    fallbackScope.dispose();

    const liveLens = new Set<number>();
    const liveFlight = new Set<number>();
    let nextId = 1;
    let failUnbindLens = true;
    let failUnbindFlight = true;
    let unbindLensAttempts = 0;
    let unbindFlightAttempts = 0;
    const lensUpdates: Array<{ id: number; shown: boolean; hasGlassSlots: boolean }> = [];
    const flightUpdates: Array<{ id: number; role: string; hasGlassSlots: boolean }> = [];

    g.__lim_glass_motion = {
      bindLens() {
        const id = nextId++;
        liveLens.add(id);
        return { id };
      },
      updateLens(id, spec, glassSlots) {
        if (!liveLens.has(id)) return false;
        lensUpdates.push({ id, shown: spec.shown, hasGlassSlots: glassSlots != null });
        return true;
      },
      unbindLens(id) {
        unbindLensAttempts++;
        if (failUnbindLens) {
          throw new Error(`transient unbindLens failure (${id})`);
        }
        if (!liveLens.delete(id)) {
          throw new Error(`double unbindLens (${id})`);
        }
        return true;
      },
      bindSearchFlight() {
        const id = nextId++;
        liveFlight.add(id);
        return { id };
      },
      updateSearchFlight(id, spec, glassSlots) {
        if (!liveFlight.has(id)) return false;
        flightUpdates.push({ id, role: spec.role, hasGlassSlots: glassSlots != null });
        return true;
      },
      unbindSearchFlight(id) {
        unbindFlightAttempts++;
        if (failUnbindFlight) {
          throw new Error(`transient unbindSearchFlight failure (${id})`);
        }
        if (!liveFlight.delete(id)) {
          throw new Error(`double unbindSearchFlight (${id})`);
        }
        return true;
      },
    };

    const s1 = createScope();
    const mat = createSlot(s1, SlotKind.Matrix, mock.core.skia.Matrix.identity());
    const rect = createSlot(s1, SlotKind.Vec4, [0, 0, 64, 64]);
    const alpha = createSlot(s1, SlotKind.Scalar, 1);

    const lens = bindGlassLensMotion(
      s1,
      {
        translationSlot: mat.handle,
        shapeRectSlot: rect.handle,
        opacitySlot: alpha.handle,
        iconMatrixSlot: mat.handle,
        hitMatrixSlot: mat.handle,
      },
      lensSpec,
    );
    expect(lens.id).toBe(1);
    expect(lens.update({ ...lensSpec, shown: false })).toBe(true);
    expect(lensUpdates).toEqual([{ id: 1, shown: false, hasGlassSlots: false }]);

    // First direct dispose throws -> bindingId preserved
    expect(() => lens.dispose()).toThrow(/transient unbindLens/);
    expect(unbindLensAttempts).toBe(1);
    expect(lens.id).toBe(1);
    expect(liveLens.has(1)).toBe(true);

    // Retry succeeds -> id nulled & idempotent
    failUnbindLens = false;
    lens.dispose();
    expect(unbindLensAttempts).toBe(2);
    expect(lens.id).toBeNull();
    expect(liveLens.size).toBe(0);
    lens.dispose();
    expect(unbindLensAttempts).toBe(2);

    // Scope-driven disposal retry for SearchGlassFlight (NativeResourcePhase.Reactive)
    const flight = bindSearchGlassFlight(
      s1,
      {
        searchShift: mat.handle,
        searchIconShift: mat.handle,
        searchTextShift: mat.handle,
        searchBodyShift: mat.handle,
        searchBodyAlpha: alpha.handle,
        searchChromeShift: mat.handle,
        searchChromeAlpha: alpha.handle,
        pillTranslation: mat.handle,
        pillShapeRect: rect.handle,
      },
      searchSpec,
    );
    expect(flight.id).toBe(2);
    expect(flight.update({ ...searchSpec, role: 'returning' }, null)).toBe(true);
    expect(flightUpdates).toEqual([{ id: 2, role: 'returning', hasGlassSlots: false }]);

    expect(() => s1.dispose()).toThrow(/transient unbindSearchFlight/);
    expect(unbindFlightAttempts).toBe(1);
    expect(flight.id).toBe(2);
    expect(s1.disposed).toBe(false);
    expect(liveFlight.has(2)).toBe(true);

    failUnbindFlight = false;
    s1.dispose();
    expect(unbindFlightAttempts).toBe(2);
    expect(flight.id).toBeNull();
    expect(s1.disposed).toBe(true);
    expect(liveFlight.size).toBe(0);

    // Repeated scope.dispose + flight.dispose are idempotent
    s1.dispose();
    flight.dispose();
    expect(unbindFlightAttempts).toBe(2);
    assertZeroLeaks(mock);
  });

  test('GlassSurface.ts: dynamic 2-node (opacitySlot) & 1-node (pill) modes wire SlotRRect, onSlotsChange, and retry-safe disposal', () => {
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
        throw new Error('transient dynamic destroyReactive failure');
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

    // 1. Dynamic 2-node mode with opacitySlot (e.g. PauseCenterBadge circular lens)
    const slotChanges: Array<{ hasSlots: boolean; info: GlassSurfaceDynamicInfo }> = [];
    const modeSig = signal<GlassSurfaceMode>('liquid');
    const app1 = mountLimApp(
      (s) => {
        const translationSlot = createSlot(s, SlotKind.Matrix, mock.core.skia.Matrix.identity());
        const shapeRectSlot = createSlot(s, SlotKind.Vec4, [0, 0, 128, 128]);
        const opacitySlot = createSlot(s, SlotKind.Scalar, 0.85);
        return GlassSurface(s, {
          mode: modeSig,
          material: fixed('clear'),
          width: fixed(64),
          height: fixed(64),
          radius: fixed(32),
          light: fixed(false),
          dpr: fixed(2),
          dynamic: {
            translationSlot: translationSlot.handle,
            shapeRectSlot: shapeRectSlot.handle,
            opacitySlot: opacitySlot.handle,
            envelopeWidth: fixed(72),
            envelopeHeight: fixed(72),
            rimWidthDp: 1.5,
            onSlotsChange(slots, info) {
              slotChanges.push({ hasSlots: slots !== null, info });
            },
          },
        });
      },
      { viewport: 0, root },
    );

    const container1 = mock.core.engine.children(root)[0]!;
    const container1Children = mock.core.engine.children(container1);
    const shadowNode1 = container1Children[0]!;
    const outerPlate = container1Children[1]!;
    const rimPlate1 = container1Children[2]!;
    const innerPlate = mock.core.engine.children(outerPlate)[0]!;
    const shadowVisual1 = mock.getNodeVisual(shadowNode1)!;
    const outerVisual = mock.getNodeVisual(outerPlate)!;
    const innerVisual = mock.getNodeVisual(innerPlate)!;
    const rimVisual1 = mock.getNodeVisual(rimPlate1)!;

    expect(shadowVisual1.clip).toBe(ClipScope.None);
    expect(outerVisual.clip).toBe(ClipScope.Children);
    expect(outerVisual.hit).toBe(HitMode.IgnoreSubtree);
    expect(outerVisual.shape).toMatchObject({ kind: NodeShapeKind.SlotRRect });
    expect(innerVisual.clip).toBe(ClipScope.Content);
    expect(innerVisual.shape).toMatchObject({ kind: NodeShapeKind.SlotRRect });
    expect(innerVisual.layer?.backdrop).toBeDefined();
    expect(innerVisual.layer?.opacity).toBeDefined();
    expect(innerVisual.content?.length).toBe(1);
    expect(rimVisual1.clip).toBe(ClipScope.None);
    expect(rimVisual1.layer?.opacity).toBeDefined();
    const rimOp = rimVisual1.content?.[0];
    expect(rimOp?.op).toBe(DrawOpKind.Shape);
    if (rimOp?.op === DrawOpKind.Shape) {
      expect(rimOp.geometry).toMatchObject({ kind: NodeShapeKind.SlotRRect });
      expect(rimOp.paint).toMatchObject({ strokeWidth: 3 });
    }
    expect(slotChanges[slotChanges.length - 1]).toEqual({
      hasSlots: true,
      info: { spaceScale: 2, effectiveMode: 'liquid', dpr: 2 },
    });

    // Retry-safe disposal on unmount (both shadow shader paint and glass backdrop filter recover on retry)
    failDestroyReactive = true;
    expect(() => app1.unmount()).toThrow(/transient dynamic destroyReactive/);
    expect(destroyReactiveAttempts).toBeGreaterThanOrEqual(1);
    expect(mock.liveReactiveCount()).toBeGreaterThanOrEqual(1);
    expect(app1.scope.disposed).toBe(false);
    // onSlotsChange(null, ...) already fired in Phase 1a before Phase 2 reactive teardown
    expect(slotChanges[slotChanges.length - 1]?.hasSlots).toBe(false);

    failDestroyReactive = false;
    app1.unmount();
    const attemptsAfterRecover = destroyReactiveAttempts;
    expect(attemptsAfterRecover).toBeGreaterThanOrEqual(2);
    expect(app1.scope.disposed).toBe(true);
    expect(liveEffects.size).toBe(0);
    assertZeroLeaks(mock);

    app1.unmount();
    expect(destroyReactiveAttempts).toBe(attemptsAfterRecover);

    // 2. Dynamic 1-node mode without opacitySlot (e.g. Search morphing pill)
    const pillSlotsLog: Array<{ hasSlots: boolean; info: GlassSurfaceDynamicInfo }> = [];
    const pillMode = signal<GlassSurfaceMode>('liquid');
    const app2 = mountLimApp(
      (s) => {
        const translationSlot = createSlot(s, SlotKind.Matrix, mock.core.skia.Matrix.identity());
        const shapeRectSlot = createSlot(s, SlotKind.Vec4, [0, 0, 480, 88]);
        const radiusSlot = createSlot(s, SlotKind.Scalar, 44);
        return GlassSurface(s, {
          mode: pillMode,
          material: fixed('clear'),
          width: fixed(240),
          height: fixed(44),
          radius: fixed(22),
          light: fixed(true),
          dpr: fixed(2),
          dynamic: {
            translationSlot: translationSlot.handle,
            shapeRectSlot: shapeRectSlot.handle,
            radiusSlot: radiusSlot.handle,
            envelopeWidth: fixed(320),
            envelopeHeight: fixed(56),
            onSlotsChange(slots, info) {
              pillSlotsLog.push({ hasSlots: slots !== null, info });
            },
          },
        });
      },
      { viewport: 0, root },
    );

    const container2 = mock.core.engine.children(root)[0]!;
    const container2Children = mock.core.engine.children(container2);
    expect(mock.getNodeVisual(container2Children[0]!)?.clip).toBe(ClipScope.None);
    const singlePlate = container2Children[1]!;
    const singleRimPlate = container2Children[2]!;
    expect(mock.core.engine.children(singlePlate).length).toBe(0);
    const singleVisual = mock.getNodeVisual(singlePlate)!;
    const singleRimVisual = mock.getNodeVisual(singleRimPlate)!;
    expect(singleVisual.clip).toBe(ClipScope.Content);
    expect(singleVisual.shape).toMatchObject({ kind: NodeShapeKind.SlotRRect });
    expect(singleVisual.underlay?.[0]?.op).toBe(DrawOpKind.Backdrop);
    expect(singleVisual.content?.length).toBe(1);
    expect(singleRimVisual.clip).toBe(ClipScope.None);
    expect(singleRimVisual.content?.length).toBe(1);
    expect(pillSlotsLog[pillSlotsLog.length - 1]).toEqual({
      hasSlots: true,
      info: { spaceScale: 2, effectiveMode: 'liquid', dpr: 2 },
    });

    // Switch to performance -> spaceScale drops to 1 while liquid slots stay active
    pillMode('performance');
    flushAll();
    flushDeferredDisposals();
    expect(pillSlotsLog[pillSlotsLog.length - 1]).toEqual({
      hasSlots: true,
      info: { spaceScale: 1, effectiveMode: 'performance', dpr: 2 },
    });

    // Switch to tint -> slots become null
    pillMode('tint');
    flushAll();
    flushDeferredDisposals();
    expect(pillSlotsLog[pillSlotsLog.length - 1]).toEqual({
      hasSlots: false,
      info: { spaceScale: 1, effectiveMode: 'tint', dpr: 2 },
    });

    app2.unmount();
    flushAll();
    flushDeferredDisposals();
    expect(liveEffects.size).toBe(0);
    assertZeroLeaks(mock);
  });
});
