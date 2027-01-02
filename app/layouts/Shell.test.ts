import { afterEach, describe, expect, test } from 'bun:test';
import {
  HitMode,
  SlotKind,
  type LimCoreGlobal,
  type Matrix3,
  type ReactivePictureHandle,
  type SlotHandle,
  type TaffyStyleFull,
} from '@lim/ui-core';
import {
  createScope,
  effect,
  flushAll,
  flushDeferredDisposals,
  mountLimApp,
  signal,
} from '@lim/signals-runtime';
import type { LimTextGlobal, ParagraphSpec } from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { createAppInteractions } from '../native/interactions';
import {
  clearMotionSettledListeners,
  createMatrixTweenController,
  createScalarTweenController,
  createVec4TweenController,
  resetMockTweens,
  stepMockTweens,
  type LimMotionGlobal,
  type MatrixTweenStartOptions,
  type ScalarTweenStartOptions,
  type Vec4TweenStartOptions,
} from '../native/motion';
import { easeCurve } from '../theme/motion';
import { ActivityBar } from './ActivityBar';
import {
  disposeTransitionHarnesses,
  createTransitionHarness as createShell,
} from './transitionHarness';
import { motion, type ShellState, type Transition } from './Shell';

interface TestGlobals {
  __lim_core?: LimCoreGlobal | undefined;
  __lim_motion?: LimMotionGlobal | undefined;
  __lim_text?: LimTextGlobal | undefined;
}

const g = globalThis as unknown as TestGlobals;

function setupMockCore(width = 1280, height = 800) {
  const mock = createStrictMockLimCore();
  g.__lim_core = mock.core;
  const root = mock.core.engine.createViewport(0, { width, height }, 2);
  return { mock, root };
}

function assertZeroLeaks(mock: ReturnType<typeof createStrictMockLimCore>) {
  expect(mock.core.engine.slotCount()).toBe(0);
  expect(mock.liveEffectCount()).toBe(0);
  expect(mock.liveReactiveCount()).toBe(0);
  expect(mock.livePictureCount()).toBe(0);
}

afterEach(() => {
  disposeTransitionHarnesses();
  resetMockTweens();
  clearMotionSettledListeners();
  g.__lim_motion = undefined;
  g.__lim_text = undefined;
  g.__lim_core = undefined;
});

function state(overrides: Partial<ShellState> = {}): ShellState {
  return {
    w: 1280,
    h: 800,
    dpr: 1,
    top: 61,
    bottom: 0,
    mini: 0,
    route: 'home',
    params: null,
    settings: {},
    systemDark: false,
    fullscreen: false,
    reduced: false,
    loading: false,
    ...overrides,
  };
}

describe('native route selection', () => {
  test('dispatches each route and unknown names through signals', () => {
    const ui = createShell(state(), false);
    const routes = {
      home: ['home'],
      ranking: ['ranking'],
      search: ['search'],
      watch: ['detail', 'player'],
      library: ['favorites', 'history', 'downloads', 'me', 'messages', 'later'],
      settings: ['login', 'settings', 'plugins', 'plugin'],
      social: [
        'following',
        'dynamic',
        'article',
        'live',
        'space',
        'collection',
        'comments',
        'groups',
      ],
      generic: ['other', 'constructor'],
    };
    for (const [view, names] of Object.entries(routes)) {
      for (const route of names) {
        ui.update(state({ route }), 0);
        expect(view).toBe(ui.view());
      }
    }
  });

  test('route keys include plugin and article IDs but ignore editor changes', () => {
    for (const route of ['plugin', 'article']) {
      const ui = createShell(state({ route, params: { id: 'a' } }), false);
      ui.update(state({ route, params: { id: 'a', draft: 'new' } }), 10);
      expect(ui.animating()).toBeFalse();
      ui.update(
        state({ route, params: { id: 'b' }, transition: { kind: 'page', elapsedMs: 0 } }),
        20,
      );
      expect(ui.animating()).toBeTrue();
    }
  });

  test('theme follows the existing setting and legacy followSystem fallback', () => {
    const ui = createShell(state(), false);
    const visited: boolean[] = [];
    const scope = createScope();
    effect(scope, () => {
      visited.push(ui.dark());
    });
    ui.update(state({ settings: { followSystem: true }, systemDark: true }), 1);
    ui.update(state({ settings: { themeMode: 'light', followSystem: true }, systemDark: true }), 2);
    ui.update(state({ settings: { themeMode: 'dark' } }), 3);
    ui.update(state({ settings: { themeMode: 'system' } }), 4);
    ui.update(state({ settings: { themeMode: 'system' }, systemDark: true }), 5);
    expect(visited).toEqual([false, true, false, true, false, true]);
    scope.dispose();
  });
});

describe('PageFrame', () => {
  test('reference desktop, Android tablet, phone and mini player in logical units', () => {
    const ui = createShell(state(), false);
    expect(ui.frame()).toMatchObject({ side: 32, left: 124, top: 93, bottom: 0, limit: 1248 });
    ui.update(state({ w: 1138, h: 711, dpr: 2, top: 57, coarse: true }), 1);
    expect(ui.frame()).toMatchObject({ side: 24, left: 108, top: 81, bottom: 0 });
    const phone = state({ w: 390, h: 844, dpr: 3, top: 51, bottom: 56, mini: 56 });
    ui.update(phone, 2);
    expect(ui.frame()).toMatchObject({ side: 16, left: 16, top: 67, bottom: 56 });
    ui.update({ ...phone, route: 'detail', bottom: 0, mini: 0 }, 3);
    expect(ui.frame()).toMatchObject({ side: 0, left: 0, top: 51, bottom: 0 });
    ui.update({ ...phone, w: 600, route: 'live', params: { roomId: '123' }, mini: 0 }, 4);
    expect(ui.frame()).toMatchObject({ side: 0, left: 0, top: 51, bottom: 56 });
    ui.update({ ...phone, route: 'player', fullscreen: true, top: 0, bottom: 0, mini: 0 }, 5);
    expect(ui.frame()).toMatchObject({ side: 0, top: 0, bottom: 0, limit: 390 });
  });

  test('watch frame uses the full viewport on both sides of the layout breakpoint', () => {
    const ui = createShell(state({ route: 'detail', w: 999 }), false);
    expect(ui.frame()).toMatchObject({ side: 0, top: 61, bottom: 0, limit: 999 });
    ui.update(state({ route: 'player', w: 1000 }), 1);
    expect(ui.frame()).toMatchObject({ side: 0, top: 61, bottom: 0, limit: 1000 });
    ui.update(state({ route: 'detail', w: 750, bottom: 20 }), 2);
    expect(ui.frame()).toMatchObject({ side: 0, top: 61, bottom: 20 });
  });

  test('source changes keep consistent wide width without triggering navigation', () => {
    for (const route of ['history', 'favorites']) {
      const ui = createShell(state({ route }), false);
      expect(ui.frame().limit).toBe(1248);
      ui.update(state({ route, params: { tab: 'cloud' } }), 1);
      expect(ui.frame().limit).toBe(1248);
      expect(ui.animating()).toBeFalse();
      ui.update(state({ route, params: { tab: 'local' } }), 2);
      expect(ui.frame().limit).toBe(1248);
    }
    expect(createShell(state({ route: 'later' }), true).frame().limit).toBe(1248);
    expect(createShell(state({ route: 'settings' }), true).frame().limit).toBe(832);
  });

  test('unrelated loading and toast updates keep Taffy styles stable with zero JS shell clock', () => {
    const ui = createShell(state(), false);
    const frame = ui.frame();
    ui.update(state({ loading: true, toast: '  下载中  ' }), 240);
    expect(ui.frame()).toBe(frame);
    expect(ui.loading()).toBeTrue();
    expect(ui.toast()).toBe('下载中');
    // ActivityBar & ToastLayer run purely on native lim-motion slots; Shell never drives a JS clock for them.
    expect(ui.animating()).toBeFalse();
    expect('loadingVisible' in ui).toBeFalse();
    expect('toastDisplay' in ui).toBeFalse();

    ui.update(state({ fullscreen: true, loading: true, toast: '   ' }), 300);
    expect(ui.loading()).toBeFalse();
    expect(ui.toast()).toBeFalse();
    expect(ui.animating()).toBeFalse();
  });

  test('clearTransition resets active cover masks/animation synchronously and exposes direction/clipTop', () => {
    const ui = createShell(state({ route: 'home', top: 49 }), false);
    const detail = state({ route: 'detail', top: 61, params: { videoId: 'BV1' } });
    const card = [47, 421.3125, 283, 159.1875] as const;
    const entry = [32, 113, 816, 432] as const;
    ui.update(
      {
        ...detail,
        compositeCover: true,
        transition: {
          kind: 'cover-in',
          key: 'BV1',
          from: card,
          to: entry,
          fromRadius: 16,
          toRadius: 0,
          image: [640, 360],
          elapsedMs: 40,
        },
      },
      40,
    );
    expect(ui.animating()).toBeTrue();
    expect(ui.compositeCover()).toBeTrue();
    expect(ui.hiddenSource()).toEqual({ rect: card, radius: 16 });
    expect(ui.hiddenTarget()).toEqual({ rect: entry, radius: 0 });
    expect(ui.transitionDirection()).toBe(1);
    expect(ui.transitionClipTop()).toBe(49);

    ui.clearTransition();
    expect(ui.animating()).toBeFalse();
    expect(ui.compositeCover()).toBeFalse();
    expect(ui.animation().kind).toBe('none');
    expect(ui.animation().incomingAlpha).toBe(1);
    expect(ui.animation().outgoingAlpha).toBe(0);
    expect(ui.hiddenSource()).toBeNull();
    expect(ui.hiddenTarget()).toBeNull();

    // Reverse tab transition (me -> home) stays foreground (back=false) with direction = -1.
    const tabUi = createShell(state({ route: 'me' }), false);
    tabUi.update(state({ route: 'home', transition: { kind: 'page', elapsedMs: 0 } }), 10);
    expect(tabUi.animation().back).toBeFalse();
    expect(tabUi.transitionDirection()).toBe(-1);
  });
});

describe('ActivityBar (native lim-motion)', () => {
  test('enforces 120ms debounce, 120ms ease fade, 960ms linear loop, fade interruption, width re-anchor, and reducedMotion snap', () => {
    const { mock, root } = setupMockCore(1000, 800);
    const loading = signal(false);
    const width = signal(1000);
    const top = signal(61);
    const dark = signal(false);
    const reduced = signal(false);

    let bar!: ReturnType<typeof ActivityBar>;
    const app = mountLimApp(
      (s) => {
        bar = ActivityBar(s, { loading, width, top, dark, reduced });
        return bar.node;
      },
      { viewport: 0, root },
    );
    flushAll();

    expect(mock.core.engine.children(root)).toHaveLength(0);
    expect(bar.active()).toBeFalse();

    // Short load (< 120 ms) cancels silently inside debounce window with zero flash.
    loading(true);
    flushAll();
    expect(bar.active()).toBeTrue();
    expect(mock.core.engine.children(root)).toHaveLength(1);
    const barNode0 = mock.core.engine.children(root)[0]!;
    const alphaSlot0 = mock.getNodeVisual(barNode0)?.layer?.opacity as SlotHandle<'scalar'>;
    expect(mock.core.engine.getSlot(alphaSlot0)).toBe(0);
    stepMockTweens(0.11);
    expect(mock.core.engine.getSlot(alphaSlot0)).toBe(0);
    loading(false);
    flushAll();
    expect(bar.active()).toBeFalse();
    expect(mock.core.engine.children(root)).toHaveLength(0);

    // Full cycle: 120 ms debounce -> 120 ms ease fade-in -> 960 ms continuous linear sweep.
    loading(true);
    flushAll();
    const barNode = mock.core.engine.children(root)[0]!;
    const alphaSlot = mock.getNodeVisual(barNode)?.layer?.opacity as SlotHandle<'scalar'>;
    const offsetSlot = mock.getNodeVisual(barNode)?.transform as SlotHandle<'matrix'>;

    // During 120 ms debounce: alpha stays 0, tx stays -0.3 * w = -300.
    stepMockTweens(0.06);
    expect(mock.core.engine.getSlot(alphaSlot)).toBe(0);
    expect((mock.core.engine.getSlot(offsetSlot) as Matrix3)[2]).toBeCloseTo(-300, 4);

    // At 120 ms exact: debounce ends, fade starts from 0, slide starts at phase 0.
    stepMockTweens(0.06);
    expect(mock.core.engine.getSlot(alphaSlot)).toBe(0);
    expect((mock.core.engine.getSlot(offsetSlot) as Matrix3)[2]).toBeCloseTo(-300, 4);

    // At 180 ms (60 ms into fade): alpha mid-ease, slide moving linearly.
    stepMockTweens(0.06);
    const alphaMid = mock.core.engine.getSlot(alphaSlot) as number;
    expect(alphaMid).toBeCloseTo(easeCurve(0.5), 5);
    expect((mock.core.engine.getSlot(offsetSlot) as Matrix3)[2]).toBeCloseTo(
      1000 * (1.3 * (0.06 / 0.96) - 0.3),
      4,
    );

    // At 360 ms (240 ms after debounce): alpha settled at 1, phase = 240 / 960 = 0.25 -> tx = 25.
    stepMockTweens(0.18);
    expect(mock.core.engine.getSlot(alphaSlot)).toBe(1);
    expect((mock.core.engine.getSlot(offsetSlot) as Matrix3)[2]).toBeCloseTo(25, 4);

    // Width changes while visible: smoothly preserves fractional progress without jumping back to -0.3*w.
    width(500);
    flushAll();
    expect((mock.core.engine.getSlot(offsetSlot) as Matrix3)[2]).toBeCloseTo(12.5, 4);
    // Finish remaining 75% of 960 ms cycle (720 ms) -> wraps cleanly into full 500 dp loop.
    stepMockTweens(0.72);
    expect((mock.core.engine.getSlot(offsetSlot) as Matrix3)[2]).toBeCloseTo(-150, 4);
    stepMockTweens(0.48);
    expect((mock.core.engine.getSlot(offsetSlot) as Matrix3)[2]).toBeCloseTo(175, 4);

    // Fade-out interrupted mid-flight resumes alpha -> 1 immediately with delaySecs: 0.
    loading(false);
    flushAll();
    stepMockTweens(0.06);
    const fadeOutMid = mock.core.engine.getSlot(alphaSlot) as number;
    expect(fadeOutMid).toBeGreaterThan(0);
    expect(fadeOutMid).toBeLessThan(1);
    const txBeforeResume = (mock.core.engine.getSlot(offsetSlot) as Matrix3)[2];

    loading(true);
    flushAll();
    stepMockTweens(0.06);
    expect(mock.core.engine.getSlot(alphaSlot) as number).toBeGreaterThan(fadeOutMid);
    expect((mock.core.engine.getSlot(offsetSlot) as Matrix3)[2]).not.toBeCloseTo(txBeforeResume, 1);
    stepMockTweens(0.06);
    expect(mock.core.engine.getSlot(alphaSlot)).toBe(1);

    // Normal fade-out settles via onSettled and unmounts node + cancels slide loop.
    loading(false);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(1);
    stepMockTweens(0.12);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(0);
    expect(bar.active()).toBeFalse();

    // Reduced motion snaps straight to alpha=1, tx=0, width=100% with 0 active controllers.
    reduced(true);
    loading(true);
    flushAll();
    expect(bar.active()).toBeFalse();
    expect(mock.core.engine.children(root)).toHaveLength(1);
    const reducedNode = mock.core.engine.children(root)[0]!;
    const reducedStyle = mock.getNodeStyle(reducedNode) as TaffyStyleFull;
    expect(reducedStyle.size.width).toMatchObject({ tag: 'percent', value: 1 });
    expect(mock.core.engine.getSlot(alphaSlot)).toBe(1);
    expect((mock.core.engine.getSlot(offsetSlot) as Matrix3)[2]).toBe(0);

    loading(false);
    flushAll();
    expect(bar.active()).toBeFalse();
    expect(mock.core.engine.children(root)).toHaveLength(0);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });

  test('motion.ts passes delaySecs and repeat through to native __lim_motion', () => {
    const { mock } = setupMockCore(1280, 800);
    const scalarCalls: (ScalarTweenStartOptions | undefined)[] = [];
    const vec4Calls: (Vec4TweenStartOptions | undefined)[] = [];
    const matrixCalls: (MatrixTweenStartOptions | undefined)[] = [];
    let nextId = 1;
    let nextRunId = 1;

    g.__lim_motion = {
      createSpring: () => nextId++,
      setSpringTarget: () => {},
      snapSpring: () => {},
      impulseSpring: () => {},
      destroySpring: () => {},
      createLiquidLens: () => nextId++,
      setLensTarget: () => {},
      snapLens: () => {},
      impulseLens: () => {},
      destroyLiquidLens: () => {},
      createHero: () => nextId++,
      setHeroState: () => {},
      impulseHero: () => {},
      destroyHero: () => {},
      createElastic: () => nextId++,
      setElasticTarget: () => {},
      impulseElastic: () => {},
      snapElastic: () => {},
      destroyElastic: () => {},
      createClock: () => nextId++,
      setClockRunning: () => {},
      destroyClock: () => {},
      createScalarTween: () => nextId++,
      createVec4Tween: () => nextId++,
      createMatrixTween: () => nextId++,
      startScalarTween: (_id, _target, opts) => {
        scalarCalls.push(opts);
        return nextRunId++;
      },
      startVec4Tween: (_id, _target, opts) => {
        vec4Calls.push(opts);
        return nextRunId++;
      },
      startMatrixTween: (_id, _target, opts) => {
        matrixCalls.push(opts);
        return nextRunId++;
      },
      snapScalarTween: () => {},
      snapVec4Tween: () => {},
      snapMatrixTween: () => {},
      setMatrixTweenPivot: () => {},
      cancelTween: () => {},
      destroyTween: () => {},
      isActive: () => true,
      hasActiveAnimations: () => true,
    };

    const scope = createScope();
    const sSlot = mock.core.engine.createSlot(SlotKind.Scalar, 0);
    const vSlot = mock.core.engine.createSlot(SlotKind.Vec4, [0, 0, 0, 0]);
    const mSlot = mock.core.engine.createSlot(SlotKind.Matrix, mock.core.skia.Matrix.identity());

    const sCtrl = createScalarTweenController(scope, sSlot);
    const vCtrl = createVec4TweenController(scope, vSlot);
    const mCtrl = createMatrixTweenController(scope, mSlot);

    sCtrl.start(1, { from: 0, delaySecs: 0.12, durationSecs: 0.12, curve: 'ease', repeat: 'none' });
    vCtrl.start([1, 2, 3, 4], { delaySecs: 0.05, durationSecs: 0.5, repeat: 'loop' });
    mCtrl.start([1, 1, 1000, 0], {
      from: [1, 1, -300, 0],
      delaySecs: 0.12,
      durationSecs: 0.96,
      curve: 'linear',
      repeat: 'loop',
    });

    expect(scalarCalls[0]).toMatchObject({ delaySecs: 0.12, repeat: 'none' });
    expect(vec4Calls[0]).toMatchObject({ delaySecs: 0.05, repeat: 'loop' });
    expect(matrixCalls[0]).toMatchObject({ delaySecs: 0.12, repeat: 'loop' });

    scope.dispose();
    mock.core.engine.destroySlot(sSlot);
    mock.core.engine.destroySlot(vSlot);
    mock.core.engine.destroySlot(mSlot);
    assertZeroLeaks(mock);
  });
});

describe('ToastLayer (native lim-motion)', () => {
  test('animates 120ms ease fade + 8dp shift, freezes exit text until onSettled, and honors reducedMotion', async () => {
    const { mock, root } = setupMockCore(1280, 800);
    const specs: ParagraphSpec[] = [];
    let paraId = 1;
    g.__lim_text = {
      bindParagraph(_node, spec) {
        specs.push(spec);
        return {
          id: paraId++,
          picture: mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle,
          width: 80,
          height: 21,
        };
      },
      updateParagraph(_id, _node, spec) {
        specs.push(spec);
        return {
          picture: mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle,
          width: 80,
          height: 21,
        };
      },
      destroyParagraph() {},
    };

    const text = signal<string | false>(false);
    const width = signal(1280);
    const bottom = signal(24);
    const dark = signal(false);
    const reduced = signal(false);

    const { ToastLayer } = await import('./ToastLayer');
    let toast!: ReturnType<typeof ToastLayer>;
    const app = mountLimApp(
      (s) => {
        toast = ToastLayer(s, { text, width, bottom, dark, reduced });
        return toast.node;
      },
      { viewport: 0, root },
    );
    flushAll();

    expect(mock.core.engine.children(root)).toHaveLength(0);
    expect(toast.active()).toBeFalse();
    expect(toast.isClosing()).toBeFalse();

    // Show toast -> mounts with exact visual tokens and starts 120 ms enter.
    text('下载中');
    flushAll();
    expect(toast.active()).toBeTrue();
    expect(toast.isClosing()).toBeFalse();
    const wrapper = mock.core.engine.children(root)[0]!;
    const card = mock.core.engine.children(wrapper)[0]!;
    const cardVisual = mock.getNodeVisual(card)!;
    const cardStyle = mock.getNodeStyle(card) as TaffyStyleFull;
    expect(cardVisual.shape).toEqual({ kind: 'SelfRRect', radius: 10 });
    expect(cardVisual.hit).toBe(HitMode.IgnoreSubtree);
    expect(cardStyle.padding.left).toMatchObject({ value: 16 });
    expect(cardStyle.padding.top).toMatchObject({ value: 10 });
    expect(specs[0]).toMatchObject({
      text: '下载中',
      fontSize: 14,
      lineHeight: 1.5,
      weight: 500,
      maxWidth: 440,
      maxLines: 3,
      align: 'center',
    });

    const alphaSlot = cardVisual.layer?.opacity as SlotHandle<'scalar'>;
    const shiftSlot = cardVisual.transform as SlotHandle<'matrix'>;
    expect(mock.core.engine.getSlot(alphaSlot)).toBe(0);
    expect((mock.core.engine.getSlot(shiftSlot) as Matrix3)[5]).toBe(8);

    // Mid-enter (60 ms): alpha = ease(0.5), dy = 8 * (1 - ease(0.5)).
    stepMockTweens(0.06);
    const pMid = easeCurve(0.5);
    expect(mock.core.engine.getSlot(alphaSlot) as number).toBeCloseTo(pMid, 5);
    expect((mock.core.engine.getSlot(shiftSlot) as Matrix3)[5]).toBeCloseTo(8 * (1 - pMid), 5);

    // Settled (120 ms): alpha = 1, dy = 0, inactive.
    stepMockTweens(0.06);
    expect(mock.core.engine.getSlot(alphaSlot)).toBe(1);
    expect((mock.core.engine.getSlot(shiftSlot) as Matrix3)[5]).toBe(0);
    expect(toast.active()).toBeFalse();

    // Clear text -> freezes displayText during 120 ms exit.
    text(false);
    flushAll();
    expect(toast.isClosing()).toBeTrue();
    expect(toast.active()).toBeTrue();
    expect(mock.core.engine.children(root)).toHaveLength(1);

    stepMockTweens(0.06);
    expect(mock.core.engine.getSlot(alphaSlot) as number).toBeCloseTo(1 - pMid, 5);
    expect((mock.core.engine.getSlot(shiftSlot) as Matrix3)[5]).toBeCloseTo(8 * pMid, 5);
    expect(mock.core.engine.children(root)).toHaveLength(1);

    // Re-show mid-exit -> resumes smoothly and cancels unmount.
    text('已恢复');
    flushAll();
    expect(toast.isClosing()).toBeFalse();
    expect(toast.active()).toBeTrue();
    stepMockTweens(0.12);
    flushAll();
    expect(mock.core.engine.children(root)).toHaveLength(1);
    expect(mock.core.engine.getSlot(alphaSlot)).toBe(1);

    // Complete exit -> unmounts once via onSettled.
    text(false);
    flushAll();
    stepMockTweens(0.12);
    flushAll();
    expect(toast.isClosing()).toBeFalse();
    expect(toast.active()).toBeFalse();
    expect(mock.core.engine.children(root)).toHaveLength(0);

    // Same-frame t=0 open + immediate clear closes immediately without artificial 0.01 alpha flash (P1-08).
    text('闪现测试');
    flushAll();
    text(false);
    flushAll();
    expect(toast.isClosing()).toBeFalse();
    expect(toast.active()).toBeFalse();
    expect(mock.core.engine.children(root)).toHaveLength(0);

    // Mid-enter open + clear smoothly fades out from current non-zero alpha via onSettled.
    text('中途取消');
    flushAll();
    stepMockTweens(0.06);
    text(false);
    flushAll();
    expect(toast.isClosing()).toBeTrue();
    expect(mock.core.engine.children(root)).toHaveLength(1);
    stepMockTweens(0.12);
    flushAll();
    expect(toast.isClosing()).toBeFalse();
    expect(toast.active()).toBeFalse();
    expect(mock.core.engine.children(root)).toHaveLength(0);

    // Reduced motion snaps synchronously with 0 active controllers.
    reduced(true);
    text('瞬间提示');
    flushAll();
    expect(toast.active()).toBeFalse();
    expect(mock.core.engine.children(root)).toHaveLength(1);
    expect(mock.core.engine.getSlot(alphaSlot)).toBe(1);
    expect((mock.core.engine.getSlot(shiftSlot) as Matrix3)[5]).toBe(0);

    text(false);
    flushAll();
    expect(toast.active()).toBeFalse();
    expect(toast.isClosing()).toBeFalse();
    expect(mock.core.engine.children(root)).toHaveLength(0);

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });
});

describe('RouteSheets sheetMotionMeta', () => {
  test('reports active enter/leave gallery flags and viewport dimensions for native mappings', async () => {
    const { mock, root } = setupMockCore(390, 844);
    const interactions = createAppInteractions();
    const { RouteSheets } = await import('./RouteSheets');
    let sheets!: ReturnType<typeof RouteSheets>;
    const app = mountLimApp(
      (s) => {
        sheets = RouteSheets(s, { dark: () => false, interactions: interactions.registry });
        return sheets.node;
      },
      { viewport: 0, root },
    );
    flushAll();

    expect(sheets.sheetMotionMeta()).toEqual({
      hasEnter: false,
      enterGallery: false,
      hasLeave: false,
      leaveGallery: false,
      viewerAnchored: false,
      width: 0,
      height: 0,
    });

    sheets.present(
      390,
      844,
      true,
      [
        { id: '1', widget: 'relations', own: true, phase: 'parent' },
        { id: '2', widget: 'lightbox', own: false, phase: 'enter' },
        { id: '3', widget: 'relations', own: false, phase: 'leave' },
      ],
      0,
      true,
      false,
    );
    flushAll();

    expect(sheets.sheetMotionMeta()).toEqual({
      hasEnter: true,
      enterGallery: true,
      hasLeave: true,
      leaveGallery: false,
      viewerAnchored: true,
      width: 390,
      height: 844,
    });

    sheets.present(390, 844, true, [], 0, false, false);
    flushAll();
    expect(sheets.sheetMotionMeta()).toEqual({
      hasEnter: false,
      enterGallery: false,
      hasLeave: false,
      leaveGallery: false,
      viewerAnchored: false,
      width: 390,
      height: 844,
    });

    app.unmount();
    flushDeferredDisposals();
    assertZeroLeaks(mock);
  });
});

describe('navigation', () => {
  test('omitted page requests start once and explicit pages release at the shared deadline', () => {
    const ui = createShell(state(), false);
    const resized = state({ w: 1280, h: 800, dpr: 2, route: 'history' });
    ui.update(resized, 10);
    const detail = { ...resized, route: 'detail' };
    ui.update(detail, 20);
    expect(ui.animation()).toMatchObject({
      kind: 'page',
      incomingDx: motion.distance,
      outgoingAlpha: 1,
    });
    ui.update(detail, 40);
    expect(ui.animation().incomingDx).toBeCloseTo(9.2957, 3);
    ui.update(detail, 180);
    expect(ui.animating()).toBeFalse();
    ui.update({ ...resized, transition: { kind: 'page', elapsedMs: 20 } }, 200);
    expect(ui.animation().back).toBeTrue();
    ui.step(1);
    expect(ui.animation()).toMatchObject({ kind: 'page', incomingAlpha: 1, outgoingAlpha: 0 });
    ui.update({ ...resized, transition: { kind: 'page', elapsedMs: 160 } }, 340);
    expect(ui.animation()).toMatchObject({ kind: 'none', incomingAlpha: 1, outgoingAlpha: 0 });
    ui.update({ ...detail, transition: { kind: 'none', elapsedMs: 0 } }, 350);
    expect(ui.animating()).toBeFalse();
  });
  test('moves in route order, settles by the shared deadline and reverses on back', () => {
    const ui = createShell(state(), false);
    const search = state({ route: 'search' });
    ui.update({ ...search, transition: { kind: 'page', elapsedMs: 0 } }, 10);
    expect(ui.animation().incomingDx).toBe(motion.distance);
    ui.step(0.5);
    expect(ui.animation().incomingDx).toBeGreaterThan(0);
    expect(ui.animation().incomingDx).toBeLessThan(motion.distance / 2);
    ui.update(search, 10 + motion.duration);
    expect(ui.animating()).toBeFalse();
    ui.update(state({ transition: { kind: 'page', elapsedMs: 0 } }), 20 + motion.duration);
    expect(ui.animation().incomingDx).toBe(-motion.distance);
  });

  test('rapid back, resize, fullscreen and reduced motion cancel the transform', () => {
    for (const change of [{ route: 'home' }, { h: 720 }, { fullscreen: true }, { reduced: true }]) {
      const ui = createShell(state(), true);
      const detail = state({ route: 'detail', params: { videoId: 'BV1' } });
      ui.update({ ...detail, transition: { kind: 'page', elapsedMs: 0 } }, 0);
      expect(ui.animating()).toBeTrue();
      ui.update({ ...detail, ...change }, 30);
      expect(ui.animation().incomingDx).toBe(0);
      expect(ui.animating()).toBeFalse();
    }
  });
});

// Measured trace.json samples kept here so a checkout without the local
// reference screenshots can still verify both transforms and the fades.
describe('reference motion', () => {
  const card = [47, 421.3125, 283, 159.1875] as const;
  const entry = [32, 113, 816, 432] as const;
  const shared: Transition = {
    kind: 'cover-in',
    key: 'BV1',
    from: card,
    fromRadius: 16,
    toRadius: 0,
    to: entry,
    image: [640, 360],
    coverImageSize: [640, 360],
    elapsedMs: 40,
  };
  const watch = state({ route: 'detail', params: { videoId: 'BV1' } });

  function near(actual: readonly number[] | null, expected: readonly number[]) {
    expect(actual).not.toBeNull();
    expected.forEach((n, i) => expect(actual![i]!).toBeCloseTo(n, 3));
  }

  test('160ms page crossfade translates both native roots and swaps their order on back', () => {
    const ui = createShell(state(), false);
    ui.update(state({ route: 'search', transition: { kind: 'page', elapsedMs: 20 } }), 500);
    const a = ui.animation();
    near(
      [a.incomingDx, a.outgoingDx, a.incomingAlpha, a.outgoingAlpha],
      [9.2957, -5.8029, 0.483573, 0.516427],
    );
    expect(a.incomingFrameAlpha).toBe(a.incomingAlpha);
    expect(a.outgoingFrameAlpha).toBe(1);
    ui.update(state({ transition: { kind: 'page', elapsedMs: 20, back: true } }), 510);
    const b = ui.animation();
    expect(b.back).toBeTrue();
    near([b.incomingDx, b.outgoingDx], [-9.2957, 5.8029]);
    expect(b.incomingFrameAlpha).toBe(1);
    expect(b.outgoingFrameAlpha).toBe(b.outgoingAlpha);
  });

  test('missing or clipped artwork falls back to ordinary motion, then a measured second pass can promote it', () => {
    const ui = createShell(state({ route: 'search' }), false);
    for (const bad of [
      { image: null },
      { image: [640, 0] },
      { from: [10, 0, 80, 60] },
      { to: null },
      { to: [1280, 70, 20, 30] },
    ] as const) {
      ui.update({ ...watch, transition: { ...shared, ...bad } }, 100);
      const a = ui.animation();
      expect(a.kind).toBe('page');
      near([a.incomingDx, a.outgoingDx], [4.1889, -9.2074]);
      expect(a.rect).toBeNull();
      expect(a.image).toBeNull();
      expect(ui.hiddenSource()).toBeNull();
      expect(ui.hiddenTarget()).toBeNull();
    }
    ui.update({ ...watch, transition: shared }, 100);
    const a = ui.animation();
    expect(a.kind).toBe('cover-in');
    expect(ui.hiddenSource()).toEqual({ rect: card, radius: 16 });
    expect(ui.hiddenTarget()).toEqual({ rect: entry, radius: 0 });
    expect(a.incomingDx).toBe(0);
    expect(a.outgoingDx).toBe(0);
    near(a.rect, [39.7757, 272.8241, 539.7017, 290.5785]);
    near(a.image, [51.3345, 272.8241, 516.584, 290.5785]);
    near([a.incomingAlpha, a.incomingFrameAlpha, a.outgoingAlpha], [0.483573, 0.743958, 0.516427]);
    expect(a.clip).toEqual([0, 61, 1280, 739]);
    expect(a.radius).toBeCloseTo((16 * (816 - 539.7017)) / (816 - 283), 4);
    ui.update({ ...watch, transition: { ...shared, elapsedMs: 240 } }, 101);
    near(ui.animation().rect, [32.058, 114.1925, 813.9385, 430.9448]);
    ui.update({ ...watch, transition: { ...shared, elapsedMs: 320 } }, 102);
    expect(ui.animating()).toBeTrue();
    expect(ui.animation().rect).toEqual(entry);
    expect(ui.hiddenTarget()).toEqual({ rect: entry, radius: 0 });
    ui.update(watch, 103);
    expect(ui.animating()).toBeFalse();
    expect(ui.animation().rect).toBeNull();
    expect(ui.hiddenSource()).toBeNull();
    expect(ui.hiddenTarget()).toBeNull();
  });

  test('press scaling only affects the moving poster and a reversal retains its exact crop', () => {
    const ui = createShell(state(), false);
    const enter = { ...shared, fromScale: 0.984, elapsedMs: 0 };
    ui.update({ ...watch, transition: enter }, 0);
    expect(ui.hiddenSource()).toEqual({ rect: card, radius: 16 });
    expect(ui.animation().radius).toBeCloseTo(16 * 0.984, 5);
    expect(ui.animation().rect![2]).toBeCloseTo(card[2] * 0.984, 5);
    ui.update({ ...watch, transition: { ...enter, elapsedMs: 40 } }, 40);
    const resume = ui.animation();
    const leave: Transition = {
      ...shared,
      kind: 'cover-out',
      from: entry,
      to: card,
      fromRadius: 0,
      toRadius: 16,
      resume,
      elapsedMs: 0,
    };
    ui.update(state({ transition: leave }), 40);
    const reversed = ui.animation();
    expect(reversed).toMatchObject({
      rect: resume.rect,
      image: resume.image,
      radius: resume.radius,
      incomingAlpha: resume.outgoingAlpha,
      outgoingAlpha: resume.incomingAlpha,
      outgoingFrameAlpha: resume.incomingFrameAlpha,
    });
    expect(ui.hiddenSource()).toEqual({ rect: entry, radius: 0 });
    ui.update(state({ transition: { ...leave, elapsedMs: 319.99 } }), 360);
    expect(ui.animation().radius).toBeCloseTo(16, 4);
    near(ui.animation().rect, card);
  });

  test('card badges match both endpoints, fade smoothly and carry their opacity through back', () => {
    const ui = createShell(state(), false);
    const enter = (elapsedMs: number) => {
      ui.update({ ...watch, transition: { ...shared, elapsedMs } }, elapsedMs);
      return ui.animation();
    };
    expect(enter(0).decorAlpha).toBe(1);
    expect(enter(1).decorAlpha).toBeGreaterThan(0.999);
    const resume = enter(motion.micro / 2);
    expect(resume.decorAlpha).toBeCloseTo(0.5, 6);
    const leave: Transition = {
      ...shared,
      kind: 'cover-out',
      from: entry,
      to: card,
      fromRadius: 0,
      toRadius: 16,
      elapsedMs: 0,
      resume,
    };
    ui.update(state({ transition: leave }), 60);
    expect(ui.animation().decorAlpha).toBe(resume.decorAlpha);
    expect(enter(motion.micro).decorAlpha).toBe(0);
    expect(enter(319).decorAlpha).toBe(0);
    for (const [ms, opacity] of [
      [0, 0],
      [200, 0],
      [260, 0.5],
      [319.99, 1],
    ] as const) {
      ui.update(state({ transition: { ...leave, resume: null, elapsedMs: ms } }), 320 + ms);
      expect(ui.animation().decorAlpha).toBeCloseTo(opacity, 6);
    }
    ui.update(state({ transition: { ...leave, resume: null, elapsedMs: 320 } }), 640);
    expect(ui.hiddenTarget()).toEqual({ rect: card, radius: 16 });
    expect(ui.animation().decorAlpha).toBe(1);
    ui.clearTransition();
    expect(ui.hiddenTarget()).toBeNull();
  });

  test('live endpoints share the moving clip during the poster crossfade', () => {
    const ui = createShell(state(), false);
    ui.update({ ...watch, transition: { ...shared, toLive: true, elapsedMs: 240 } }, 240);
    expect(ui.hiddenSource()).toEqual({ rect: card, radius: 16 });
    expect(ui.hiddenTarget()).toEqual({ rect: entry, radius: 0 });
    expect(ui.animation().alpha).toBeLessThan(0.05);
    const reverse = {
      ...shared,
      kind: 'cover-out',
      from: entry,
      to: card,
      fromRadius: 0,
      toRadius: 16,
      fromLive: true,
    } as const;
    ui.update(state({ transition: { ...reverse, elapsedMs: 0 } }), 340);
    expect(ui.hiddenSource()).toEqual({ rect: entry, radius: 0 });
    expect(ui.hiddenTarget()).toEqual({ rect: card, radius: 16 });
    expect(ui.animation().alpha).toBe(0);
  });

  test('return keeps the destination opaque and recedes to a visible card', () => {
    const ui = createShell(watch, false);
    const reverse = {
      ...shared,
      kind: 'cover-out',
      from: entry,
      to: card,
      fromRadius: 0,
      toRadius: 16,
      elapsedMs: 80,
    } as const;
    ui.update(state({ route: 'search', transition: reverse }), 80);
    const a = ui.animation();
    expect(a.back).toBeTrue();
    near(a.rect, [43.4659, 348.6723, 408.5779, 223.4637]);
    near(a.image, [49.1205, 348.6723, 397.2688, 223.4637]);
    near(
      [a.incomingAlpha, a.incomingFrameAlpha, a.outgoingAlpha, a.outgoingFrameAlpha],
      [1, 1, 0.232716, 0.232716],
    );
    ui.update(state({ route: 'search', transition: { ...reverse, to: [47, 801, 283, 159] } }), 88);
    expect(ui.animation().kind).toBe('page');
    expect(ui.animation().incomingDx).toBeLessThan(0);
    expect(ui.animation().outgoingDx).toBeGreaterThan(0);
  });

  test('phone cover includes the border, fullscreen uses the inner stage and restores its radius', () => {
    const phone = state({ w: 390, h: 844, top: 51, route: 'detail' });
    const ui = createShell(phone, true);
    const preview = [14, 422.5, 120, 67.5] as const;
    const hero = [0, 106.1875, 390, 219.375] as const;
    const stage = [0, 106.1875, 390, 218.375] as const;
    const screen = [0, 0, 390, 844] as const;
    ui.update({ ...phone, transition: { ...shared, from: preview, to: hero, fromRadius: 12 } }, 40);
    near(ui.animation().rect, [7.2574, 270.1586, 250.0365, 140.6455]);
    expect(ui.animation().radius).toBeCloseTo((12 * (390 - 250.0365)) / 270, 4);
    ui.update(
      {
        ...phone,
        fullscreen: true,
        top: 0,
        transition: { kind: 'fullscreen-in', elapsedMs: 40, from: stage, to: screen },
      },
      50,
    );
    near(ui.animation().rect, [0, 54.8281, 390, 520.9063]);
    expect(ui.animation().radius).toBe(0);
    expect(ui.animation().image).toBeNull();
    ui.update(
      { ...phone, transition: { kind: 'fullscreen-out', elapsedMs: 160, from: screen, to: stage } },
      100,
    );
    near(ui.animation().rect, [0, 100.4531, 390, 252.0938]);
    expect(ui.animation().radius).toBe(0);
    ui.update(
      {
        ...phone,
        route: 'search',
        transition: {
          ...shared,
          kind: 'cover-out',
          from: hero,
          to: preview,
          fromRadius: 0,
          toRadius: 12,
        },
      },
      200,
    );
    expect(ui.animation().radius).toBeCloseTo((12 * (250.0365 - 120)) / 270, 4);
  });

  test('resize rebases geometry and reduced motion releases both layers', () => {
    for (const change of [{ w: 1000 }, { reduced: true }]) {
      const ui = createShell(watch, false);
      ui.update({ ...watch, transition: shared }, 40);
      expect(ui.animating()).toBeTrue();
      ui.update({ ...watch, ...change, transition: { ...shared, elapsedMs: 80 } }, 80);
      if ('w' in change) {
        expect(ui.animating()).toBeTrue();
        expect(ui.animation().rect![2]).toBeGreaterThan(card[2]);
        ui.step(1);
        expect(ui.animation().rect).toEqual(entry);
      }
      ui.update({ ...watch, ...change, reduced: false }, 90);
      expect(ui.animation()).toMatchObject({
        kind: 'none',
        rect: null,
        clip: null,
        incomingAlpha: 1,
        outgoingAlpha: 0,
      });
      expect(ui.animating()).toBeFalse();
    }
  });
});
