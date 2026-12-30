import { describe, expect, test } from 'bun:test';
import { createScope, effect } from '@lim/signals-runtime';
import { createShell, motion, type ShellState, type Transition } from './Shell';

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
      ui.update(state({ route, params: { id: 'b' } }), 20);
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

  test('unrelated updates leave Taffy styles stable and animate toast and debounced loading bar', () => {
    const ui = createShell(state(), false);
    const frame = ui.frame();
    // Loading starts at t=240: debounced for 120 ms, toast starts 120 ms enter.
    ui.update(state({ loading: true, toast: '下载中' }), 240);
    expect(ui.frame()).toBe(frame);
    expect(ui.toast()).toBe('下载中');
    expect(ui.toastDisplay()).toBe('下载中');
    expect(ui.toastAlpha()).toBe(0);
    expect(ui.toastDy()).toBe(8);
    expect(ui.loadingVisible()).toBeFalse();
    expect(ui.loadingPhase()).toBe(0);
    expect(ui.animating()).toBeTrue();
    // At t=300 (60 ms): toast mid-enter; loading still within 120 ms debounce.
    ui.update(state({ loading: true, toast: '下载中' }), 300);
    expect(ui.toastAlpha()).toBeGreaterThan(0);
    expect(ui.toastAlpha()).toBeLessThan(1);
    expect(ui.toastDy()).toBeGreaterThan(0);
    expect(ui.loadingVisible()).toBeFalse();
    // At t=360 (120 ms): toast settled; loading bar appears at phase 0 and starts fading in.
    ui.update(state({ loading: true, toast: '下载中' }), 360);
    expect(ui.toastAlpha()).toBe(1);
    expect(ui.toastDy()).toBe(0);
    expect(ui.loadingVisible()).toBeTrue();
    expect(ui.loadingPhase()).toBe(0);
    expect(ui.loadingAlpha()).toBe(0);
    // At t=600 (240 ms after bar origin 360): phase anchored to bar start = 240 / 960 = 0.25.
    ui.update(state({ loading: true, toast: '下载中' }), 600);
    expect(ui.loadingPhase()).toBe(0.25);
    expect(ui.loadingAlpha()).toBe(1);
    // Clearing loading & toast fades both out over 120 ms.
    ui.update(state({ loading: false }), 600);
    expect(ui.loadingVisible()).toBeTrue();
    expect(ui.toastDisplay()).toBe('下载中');
    expect(ui.animating()).toBeTrue();
    ui.update(state({ loading: false }), 660);
    expect(ui.loadingAlpha()).toBeGreaterThan(0);
    expect(ui.loadingAlpha()).toBeLessThan(1);
    expect(ui.toastAlpha()).toBeGreaterThan(0);
    expect(ui.toastAlpha()).toBeLessThan(1);
    ui.update(state({ loading: false }), 720);
    expect(ui.loadingVisible()).toBeFalse();
    expect(ui.toastDisplay()).toBeFalse();
    expect(ui.animating()).toBeFalse();
    // Reduced motion settles immediately.
    ui.update(state({ loading: true, reduced: true }), 750);
    expect(ui.loading()).toBeTrue();
    expect(ui.loadingVisible()).toBeTrue();
    expect(ui.loadingAlpha()).toBe(1);
    expect(ui.animating()).toBeFalse();
    expect(ui.toast()).toBeFalse();
    ui.update(state({ fullscreen: true, loading: true, reduced: true }), 760);
    expect(ui.loading()).toBeFalse();
    expect(ui.loadingVisible()).toBeFalse();
  });

  test('short local loads under 120 ms never flash the loading bar', () => {
    const ui = createShell(state(), false);
    ui.update(state({ loading: true }), 100);
    expect(ui.loadingVisible()).toBeFalse();
    ui.update(state({ loading: true }), 200);
    expect(ui.loadingVisible()).toBeFalse();
    ui.update(state({ loading: false }), 210);
    expect(ui.loadingVisible()).toBeFalse();
    expect(ui.loadingAlpha()).toBe(0);
    expect(ui.animating()).toBeFalse();
  });
});

describe('navigation', () => {
  test('moves in route order, settles by the shared deadline and reverses on back', () => {
    const ui = createShell(state(), false);
    const search = state({ route: 'search' });
    ui.update(search, 10);
    expect(ui.shift()).toBe(motion.distance);
    ui.update({ ...search, params: { query: 'LIM' } }, 10 + motion.duration / 2);
    expect(ui.shift()).toBeGreaterThan(0);
    expect(ui.shift()).toBeLessThan(motion.distance / 2);
    ui.update(search, 10 + motion.duration);
    expect(ui.animating()).toBeFalse();
    ui.update(state(), 20 + motion.duration);
    expect(ui.shift()).toBe(-motion.distance);
  });

  test('rapid back, resize, fullscreen and reduced motion cancel the transform', () => {
    for (const change of [{ route: 'home' }, { h: 720 }, { fullscreen: true }, { reduced: true }]) {
      const ui = createShell(state(), true);
      const detail = state({ route: 'detail', params: { videoId: 'BV1' } });
      ui.update(detail, 0);
      expect(ui.animating()).toBeTrue();
      ui.update({ ...detail, ...change }, 30);
      expect(ui.shift()).toBe(0);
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
    expect(ui.animation().radius).toBeCloseTo(2.06571, 4);
    expect(ui.animation().image).toBeNull();
    ui.update(
      { ...phone, transition: { kind: 'fullscreen-out', elapsedMs: 160, from: screen, to: stage } },
      100,
    );
    near(ui.animation().rect, [0, 100.4531, 390, 252.0938]);
    expect(ui.animation().radius).toBeCloseTo(3.78432, 4);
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

  test('resize and reduced motion cancel pending layers even if the old clock continues', () => {
    for (const change of [{ w: 1000 }, { reduced: true }]) {
      const ui = createShell(watch, false);
      ui.update({ ...watch, transition: shared }, 40);
      expect(ui.animating()).toBeTrue();
      ui.update({ ...watch, ...change, transition: { ...shared, elapsedMs: 80 } }, 80);
      ui.update(
        { ...watch, ...change, reduced: false, transition: { ...shared, elapsedMs: 90 } },
        90,
      );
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
