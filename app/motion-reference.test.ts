import { afterEach, describe, expect, test } from 'bun:test';
import { createStrictMockLimCore } from '../lim/bindings/js/signals-runtime/tests/mockLimCore';
import type { ShellState, Transition } from './layouts/Shell';
import {
  disposeTransitionHarnesses,
  createTransitionHarness as createShell,
} from './layouts/transitionHarness';
import { flushMockMappings } from './native/motionMapping';
import { transitionInputs } from './native/transition';
type Shell = ReturnType<typeof createShell>;

afterEach(disposeTransitionHarnesses);

// Chromium paused at exact animation times in reference/{size}/motion/*/trace.json.
// Numbers below are measured logical pixels and computed opacities. Keep this
// test independent of files on the capture machine and of the easing implementation.
function tablet(route: string, params: ShellState['params'] = null): ShellState {
  return {
    w: 1138,
    h: 711,
    top: 57,
    bottom: 0,
    mini: 0,
    dpr: 1,
    coarse: true,
    route,
    params,
    settings: {},
    systemDark: false,
    reduced: false,
    fullscreen: false,
    loading: false,
  };
}

const search = tablet('search');
const detail = tablet('detail', { videoId: 'BV1FIXTURE001' });
const card = [32, 419.3125, 255, 143.4375] as const;
const entry = [32, 118.59375, 674, 379.125] as const;
const expand = {
  kind: 'cover-in',
  key: 'BV1FIXTURE001',
  from: card,
  fromRadius: 16,
  toRadius: 0,
  to: entry,
  image: [640, 360],
} as const;
const shrink = {
  ...expand,
  kind: 'cover-out',
  from: entry,
  to: card,
  fromRadius: 0,
  toRadius: 16,
} as const;
const off = { kind: 'none' } as const;

function seek(ui: Shell, page: ShellState, move: Omit<Transition, 'elapsedMs'>, ms: number) {
  ui.update({ ...page, transition: { ...move, elapsedMs: ms } }, 1000 + ms);
  return ui.animation();
}

function box(actual: readonly number[] | null, expected: readonly number[]) {
  expect(actual).not.toBeNull();
  expect(actual).toHaveLength(4);
  // Bounding boxes in trace.json were rounded to four decimals after the
  // compositor applied float transforms to layout units of 1/64 CSS pixel.
  for (const [i, n] of expected.entries()) expect(actual![i]!).toBeCloseTo(n, 3);
}

function settled(ui: Shell) {
  expect(ui.animation()).toMatchObject({
    kind: 'none',
    rect: null,
    image: null,
    clip: null,
    outgoingAlpha: 0,
    incomingAlpha: 1,
    incomingDx: 0,
    outgoingDx: 0,
  });
  expect(ui.hiddenSource()).toBeNull();
  expect(ui.hiddenTarget()).toBeNull();
  expect(ui.animating()).toBeFalse();
}

describe('Vue route keys, order and depth', () => {
  test('every ordered tab pair slides toward its index, with the entering frame in front', () => {
    const tabs = ['home', 'following', 'messages', 'me'];
    for (const [i, from] of tabs.entries()) {
      for (const [j, to] of tabs.entries()) {
        if (i === j) continue;
        const ui = createShell(tablet(from), true);
        const m = seek(ui, tablet(to), { kind: 'page' }, 20);
        expect(m.back).toBeFalse();
        expect(m.incomingDx).toBeCloseTo(i < j ? 9.29569 : -9.29569, 4);
        expect(m.outgoingDx).toBeCloseTo(i < j ? -5.80288 : 5.80288, 4);
        expect(m.incomingFrameAlpha).toBeCloseTo(0.483573, 6);
        expect(m.outgoingFrameAlpha).toBe(1);
      }
    }
  });

  test('depth takes precedence over tab order, including nested plugin and room routes', () => {
    for (const [parent, child] of [
      [tablet('settings'), tablet('plugins')],
      [tablet('plugins'), tablet('plugin', { id: 'prism' })],
      [tablet('live'), tablet('live', { roomId: 123 })],
      [tablet('favorites'), tablet('space', { mid: 17 })],
      [search, detail],
      [detail, tablet('player', detail.params)],
    ] as const) {
      const ui = createShell(parent, true);
      const forward = seek(ui, child, { kind: 'page' }, 40);
      expect(forward.back).toBeFalse();
      expect(forward.incomingDx).toBeCloseTo(4.18888, 4);
      seek(ui, child, off, 160);
      const back = seek(ui, parent, { kind: 'page' }, 40);
      expect(back.back).toBeTrue();
      expect(back.incomingDx).toBeCloseTo(-4.18888, 4);
      expect(back.incomingFrameAlpha).toBe(1);
      expect(back.outgoingFrameAlpha).toBeCloseTo(0.232716, 6);
    }
    for (const child of ['search', 'history', 'favorites', 'downloads', 'settings', 'login']) {
      const back = seek(createShell(tablet(child), true), tablet('me'), { kind: 'page' }, 0);
      expect(back).toMatchObject({ back: true, incomingDx: -18 });
    }
  });

  test('siblings use the default positive direction, even for a shrinking shared cover', () => {
    const related = tablet('detail', { videoId: 'BV2' });
    for (const [from, to] of [
      [detail, related],
      [tablet('live', { roomId: 1 }), tablet('live', { roomId: 2 })],
      [tablet('space', { mid: 2 }), tablet('space', { mid: 1 })],
      [tablet('plugin', { pluginId: 'a' }), tablet('plugin', { id: 'b' })],
      [tablet('collection', { mid: 3, id: 1 }), tablet('collection', { mid: 3, id: 2 })],
    ] as const) {
      const page = seek(createShell(from, true), to, { kind: 'page' }, 0);
      expect(page).toMatchObject({ kind: 'page', back: false, incomingDx: 18 });
    }
    const ui = createShell(detail, true);
    seek(ui, related, off, 0);
    const m = seek(ui, related, { ...shrink, back: true }, 40);
    expect(m).toMatchObject({ kind: 'cover-out', back: false, outgoingFrameAlpha: 1 });
    expect(m.incomingFrameAlpha).toBeCloseTo(0.743958, 6);
  });

  test('query edits, sub-tabs, aliases and nested playback panels keep the parent frame', () => {
    for (const [from, to] of [
      [tablet('home'), tablet('home', { category: 'music' })],
      [search, tablet('search', { query: 'LIM', tab: 'live' })],
      [tablet('live'), tablet('live', { tab: 'followed' })],
      [tablet('history'), tablet('history', { tab: 'cloud' })],
      [tablet('favorites', { tab: 'cloud' }), tablet('later')],
      [tablet('space', { mid: 1 }), tablet('space', { mid: 1, tab: 'followers' })],
      [detail, tablet('detail', { ...detail.params, partId: 3, pluginId: 'prism' })],
      [tablet('player'), tablet('player', { videoId: 'BV2', pluginId: 'prism' })],
      [tablet('plugin', { id: 'a' }), tablet('plugin', { pluginId: 'a' })],
    ] as const) {
      const ui = createShell(from, true);
      seek(ui, to, { kind: 'page' }, 20);
      settled(ui);
    }
  });
});

describe('recorded page and media motion', () => {
  test('home-to-search and cover-fallback match both bodies and both frames to 159ms', () => {
    for (const [from, to, move] of [
      [tablet('home'), search, { kind: 'page' }],
      [search, detail, { kind: 'cover-fallback' }],
      [search, detail, { ...expand, image: null }],
    ] as const) {
      const ui = createShell(from, true);
      for (const [ms, dx, oldDx, alpha, oldAlpha] of [
        [0, 18, 0, 0, 1],
        [20, 9.2956905, -5.802873, 0.48357275, 0.5164273],
        [40, 4.188881, -9.207413, 0.7672844, 0.2327156],
        [80, 0.9705694, -11.352954, 0.9460795, 0.05392052],
        [120, 0.16005263, -11.893298, 0.9911082, 0.008891813],
        [159, 0.00007375755, -11.99995, 0.9999959, 0.000004097642],
      ] as const) {
        const m = seek(ui, to, move, ms);
        expect(m.kind).toBe('page');
        expect(m.incomingDx).toBeCloseTo(dx, 5);
        expect(m.outgoingDx).toBeCloseTo(oldDx, 5);
        expect(m.incomingAlpha).toBeCloseTo(alpha, 6);
        expect(m.incomingFrameAlpha).toBeCloseTo(alpha, 6);
        expect(m.outgoingAlpha).toBeCloseTo(oldAlpha, 6);
        expect(m.outgoingFrameAlpha).toBe(1);
        expect(m.image).toBeNull();
      }
      expect(seek(ui, to, move, 160).incomingAlpha).toBe(1);
      seek(ui, to, off, 160);
      settled(ui);
    }
  });

  test('1138×711 cover-in and paused cover-out keep the poster and clip in lockstep', () => {
    for (const reverse of [false, true]) {
      const ui = createShell(reverse ? detail : search, true);
      const target = reverse ? search : detail;
      const move = reverse ? shrink : expand;
      seek(ui, target, off, 0); // Rust measures the new page before supplying both anchors.
      const frame = ui.frame();
      for (const [ms, entering, frameAlpha, leaving, open, close] of [
        [0, 0, 0, 1, card, entry],
        [
          40,
          0.483573,
          0.743958,
          0.516427,
          [32, 274.4814, 456.7974, 256.9485],
          [32, 263.4249, 472.2026, 265.614],
        ],
        [
          80,
          0.767284,
          1,
          0.232716,
          [32, 189.4448, 575.2813, 323.5956],
          [32, 348.4615, 353.7188, 198.9668],
        ],
        [
          160,
          0.946079,
          1,
          0.0539205,
          [32, 130.7636, 657.0433, 369.5869],
          [32, 407.1426, 271.9566, 152.9756],
        ],
        [
          240,
          0.991108,
          1,
          0.00889181,
          [32, 119.7569, 672.3793, 378.2134],
          [32, 418.1494, 256.6206, 144.3491],
        ],
        [
          319,
          0.999999,
          1,
          0.00000102077,
          [32, 118.5941, 673.9995, 379.1248],
          [32, 419.3121, 255.0005, 143.4377],
        ],
      ] as const) {
        const m = seek(ui, target, move, ms);
        expect(m.kind).toBe(move.kind);
        expect(m.back).toBe(reverse);
        expect(m.incomingAlpha).toBeCloseTo(reverse ? 1 : entering, 6);
        expect(m.incomingFrameAlpha).toBeCloseTo(reverse ? 1 : frameAlpha, 6);
        expect(m.outgoingAlpha).toBeCloseTo(leaving, 6);
        expect(m.outgoingFrameAlpha).toBeCloseTo(reverse ? leaving : 1, 6);
        expect(m).toMatchObject({
          clip: [0, 57, 1138, 654],
          alpha: 1,
          incomingDx: 0,
          outgoingDx: 0,
        });
        box(m.rect, reverse ? close : open);
        box(m.image, reverse ? close : open);
        expect(m.radius).toBeCloseTo((16 * (entry[2] - m.rect![2])) / (entry[2] - card[2]), 5);
        expect(ui.hiddenSource()).toEqual({ rect: move.from, radius: move.fromRadius });
        expect(ui.hiddenTarget()).toEqual({ rect: move.to, radius: move.toRadius });
        expect(ui.frame()).toBe(frame);
      }
      expect(seek(ui, target, move, 320).rect).toEqual(move.to!);
      seek(ui, target, off, 320);
      settled(ui);
    }
  });

  test('1280×800 preserves the card trajectory with a centered fitted poster in both directions', () => {
    const list = { ...search, w: 1280, h: 800, top: 61, coarse: false };
    const watch = { ...list, route: 'detail', params: detail.params };
    const from = [47, 421.3125, 283, 159.1875] as const;
    const to = [32, 113, 816, 432] as const;
    const open = seek(createShell(list, false), watch, { ...expand, from, to }, 160);
    box(open.rect, [32.607, 125.4772, 794.4299, 420.9595]);
    box(open.image, [55.6357, 125.4772, 748.3724, 420.9595]);
    const close = seek(createShell(watch, false), list, { ...shrink, from: to, to: from }, 160);
    box(close.rect, [46.393, 408.8353, 304.5701, 170.2281]);
    box(close.image, [47.3642, 408.8353, 302.6277, 170.2281]);
  });

  test('portrait, landscape and ultrawide art meet the same poster at either stage boundary', () => {
    const stage = [24, 0, 738, 711] as const;
    for (const image of [
      [360, 640],
      [640, 360],
      [1000, 320],
    ] as const) {
      const open = createShell(search, true);
      const close = createShell(detail, true);
      const scale = Math.min(stage[2] / image[0], stage[3] / image[1]);
      const expected = [
        stage[0] + (stage[2] - image[0] * scale) / 2,
        (stage[3] - image[1] * scale) / 2,
        image[0] * scale,
        image[1] * scale,
      ];
      for (const ms of [0, 40, 80, 160, 240, 319.99]) {
        const m = seek(open, detail, { ...expand, image, to: stage }, ms);
        const [x, y, w, h] = m.image!;
        const r = m.rect!;
        expect(w / h).toBeCloseTo(image[0] / image[1], 6);
        expect(x + w / 2).toBeCloseTo(r[0] + r[2] / 2, 5);
        expect(y + h / 2).toBeCloseTo(r[1] + r[3] / 2, 5);
        if (ms > 319) box(m.image, expected);
      }
      box(seek(close, search, { ...shrink, image, from: stage }, 0).image, expected);
    }
  });

  test('390×844 uses the outer cover for navigation and the inner player for fullscreen', () => {
    const list = { ...search, w: 390, h: 844, top: 51, bottom: 56 };
    const watch = { ...list, route: 'detail', params: detail.params, bottom: 0 };
    const full = { ...watch, top: 0, fullscreen: true };
    const from = [14, 422.5, 120, 67.5] as const;
    const to = [0, 106.1875, 390, 219.375] as const;
    const stage = [0, 106.1875, 390, 218.375] as const;
    const screen = [0, 0, 390, 844] as const;
    const ui = createShell(list, true);
    const open = seek(ui, watch, { ...expand, from, to }, 80);
    box(open.rect, [3.2985, 180.7125, 326.3865, 183.5924]);
    expect(open.radius).toBeCloseTo((16 * (390 - 326.3865)) / 270, 4);
    const enter = { kind: 'fullscreen-in', from: stage, to: screen } as const;
    const exit = { kind: 'fullscreen-out', from: screen, to: stage } as const;
    for (const [move, target, samples] of [
      [
        enter,
        full,
        [
          [40, 54.8281, 520.9063, 0],
          [160, 5.7188, 810.2656, 0],
          [319, 0, 843.9844, 0],
        ],
      ],
      [
        exit,
        watch,
        [
          [40, 51.3438, 541.4531, 0],
          [160, 100.4531, 252.0938, 0],
          [319, 106.1719, 218.375, 0],
        ],
      ],
    ] as const) {
      for (const [ms, y, h, radius] of samples) {
        const m = seek(ui, target, move, ms);
        box(m.rect, [0, y, 390, h]);
        expect(m.radius).toBeCloseTo(radius, 5);
        expect(m.image).toBeNull();
        expect(ui.hiddenSource()).toBeNull();
        expect(ui.hiddenTarget()).toBeNull();
      }
      expect(seek(ui, target, move, 320).rect).toEqual(move.to!);
      seek(ui, target, off, 320);
      settled(ui);
    }
    const close = seek(ui, list, { ...shrink, from: to, to: from }, 80);
    box(close.rect, [10.7015, 347.975, 183.6136, 103.2826]);
    expect(close.radius).toBeCloseTo((16 * (390 - 183.6136)) / 270, 4);
  });

  test('1138×711 fullscreen interpolates all four stage lengths at 1/64px precision', () => {
    const ui = createShell(detail, true);
    const full = { ...detail, fullscreen: true, top: 0 };
    const screen = [0, 0, 1138, 711] as const;
    const enter = { kind: 'fullscreen-in', from: entry, to: screen } as const;
    const exit = { kind: 'fullscreen-out', from: screen, to: entry } as const;
    box(seek(ui, full, enter, 80).rect, [7.4375, 27.5938, 1030.0156, 633.7656]);
    box(seek(ui, full, enter, 319).rect, [0, 0, 1137.9844, 710.9844]);
    box(seek(ui, detail, exit, 80).rect, [24.5469, 90.9844, 781.9688, 456.3438]);
    box(seek(ui, detail, exit, 319).rect, [31.9844, 118.5781, 674, 379.125]);
  });
});

describe('Vue mediaTransition.ts visibility and cancellation', () => {
  test('playing detail fits the stage and preserves radius and live surface visibility', () => {
    const ui = createShell(search, true);
    const wide = [32, 113, 816, 432] as const;
    const arrive = { ...expand, to: wide, toLive: true };
    const leave = { ...shrink, from: wide, fromLive: true };
    // Opacity uses the continuous (.22,1,.36,1) curve with .3/.7 offsets.
    // Geometry alone uses the 37 sampled keyframes.
    const fade = seek(ui, detail, arrive, 80);
    expect(fade.alpha).toBeCloseTo(0.78378427, 5);
    expect(fade.radius).toBeCloseTo((16 * (wide[2] - fade.rect![2])) / (wide[2] - card[2]), 5);
    expect(ui.hiddenSource()).toEqual({ rect: card, radius: 16 });
    expect(ui.hiddenTarget()).toEqual({ rect: wide, radius: 0 });
    const start = seek(ui, search, leave, 0);
    box(start.image, [56, 113, 768, 432]);
    expect(start.alpha).toBe(0);
    expect(ui.hiddenSource()).toEqual({ rect: wide, radius: 0 });
    expect(ui.hiddenTarget()).toEqual({ rect: card, radius: 16 });
    expect(seek(ui, search, leave, 20).alpha).toBeCloseTo(0.88165478, 5);
    expect(seek(ui, search, leave, 40).alpha).toBe(1);
    const player = createShell(tablet('player'), true);
    const contained = seek(player, search, { ...shrink, from: wide }, 0);
    box(contained.image, [56, 113, 768, 432]);
    expect(player.hiddenSource()).toEqual({ rect: wide, radius: 0 });
    expect(contained.alpha).toBe(0);
  });

  test('the native rapid-navigation veto clears both masks and leaves the next page usable', () => {
    const ui = createShell(search, true);
    seek(ui, detail, expand, 40);
    expect(ui.hiddenSource()).toEqual({ rect: card, radius: 16 });
    seek(ui, search, off, 55);
    settled(ui);
    seek(ui, tablet('home'), off, 170);
    settled(ui);
    const next = seek(ui, tablet('following'), { kind: 'page' }, 0);
    expect(next).toMatchObject({ kind: 'page', back: false, incomingDx: 18 });
  });

  test('repeated layout preserves the source until fallback and drops it on completion', () => {
    const ui = createShell({ ...detail, top: 49 }, true);
    seek(ui, search, off, 0);
    const first = seek(ui, search, shrink, 20);
    expect(first.clip).toEqual([0, 49, 1138, 662]);
    seek(ui, search, off, 30);
    const measured = seek(ui, search, shrink, 40);
    expect(measured.clip).toEqual(first.clip);
    expect(measured.back).toBeTrue();
    // A restored list may lose its anchor after the scroll offset is clamped.
    seek(ui, search, off, 50);
    const fallback = seek(ui, search, { kind: 'page' }, 80);
    expect(fallback.incomingDx).toBeCloseTo(-0.97057, 5);
    expect(fallback.incomingFrameAlpha).toBe(1);
    expect(ui.hiddenTarget()).toBeNull();
    seek(ui, search, off, 160);
    seek(ui, tablet('search', { tab: 'users' }), { kind: 'page' }, 0);
    settled(ui);
  });

  test('DPR and viewport changes keep the flight, reduced motion cancels immediately', () => {
    for (const change of [{ dpr: 2.25 }, { h: 700 }, { reduced: true }]) {
      const ui = createShell(detail, true);
      seek(ui, search, shrink, 40);
      const next = { ...search, ...change };
      seek(ui, next, shrink, 80);
      if ('reduced' in change) settled(ui);
      else {
        expect(ui.animation().kind).toBe('cover-out');
        ui.step(1);
        expect(ui.animation().rect).toEqual(card);
      }
      seek(ui, { ...next, reduced: false }, off, 320);
      settled(ui);
    }
  });
});

test('cached cover advances by native slots alone, keeping layout and recorded pictures stable', async () => {
  // Count calls at the LIM boundary. No timing thresholds or native renderer
  // are required for this regression check.
  const mock = createStrictMockLimCore();
  const { engine, skia } = mock.core;
  const original = globalThis.__lim_core;
  const app = Object.getOwnPropertyDescriptor(globalThis, '__app');
  const port = Object.getOwnPropertyDescriptor(globalThis, '__miaobili');
  const unexpected = () => {
    throw new Error('Layout requested an async host operation');
  };
  Object.defineProperty(globalThis, '__miaobili', {
    configurable: true,
    value: { suggest: unexpected, unread: unexpected, readSystem: unexpected, cancel: unexpected },
  });
  let sizes = 0;
  let matrices = 0;
  globalThis.__lim_core = {
    ...mock.core,
    engine: {
      ...engine,
      setViewportSize(...args) {
        sizes++;
        return engine.setViewportSize(...args);
      },
    },
    skia: {
      ...skia,
      Matrix: {
        ...skia.Matrix,
        translate(...args) {
          matrices++;
          return skia.Matrix.translate(...args);
        },
      },
    },
  };
  try {
    const { bridge } = await import('./App');
    const root = engine.createViewport(1, { width: 1138, height: 711 }, 2.25);
    const update = (state: ShellState, ms: number) => bridge.update(1, root, state, ms, true);
    const sample = (ms: number) =>
      update(
        {
          ...detail,
          dpr: 2.25,
          compositeCover: true,
          transition: { ...expand, elapsedMs: ms },
        },
        ms,
      );
    try {
      update({ ...search, dpr: 2.25 }, 0);
      const first = sample(0);
      expect(sizes).toBe(1);
      matrices = 0;
      mock.trace.length = 0;
      const pictures = mock.livePictureCount();
      const nodes = mock.liveNodeCount();
      const children = [first.body, first.outgoing].map((node) => [...engine.children(node)]);
      let width: number = card[2];
      for (let ms = 16; ms < 320; ms += 16) {
        engine.setSlot(transitionInputs().elapsed, [ms, 0]);
        flushMockMappings();
        expect(mock.livePictureCount()).toBe(pictures);
        expect(mock.liveNodeCount()).toBe(nodes);
        for (const [i, node] of [first.body, first.outgoing].entries()) {
          expect(engine.containsNode(node)).toBeTrue();
          expect(engine.children(node)).toEqual(children[i]!);
        }
        expect(engine.getSlot(first.motionSlots.rect)[2]).toBeGreaterThan(width);
        width = engine.getSlot(first.motionSlots.rect)[2];
      }
      expect(mock.trace.filter((op) => !String(op).includes('setSlot'))).toEqual([]);
      expect(sizes).toBe(1);
      expect(matrices).toBe(0);
      update(detail, 320); // DPR changed. The viewport must be reconfigured.
      expect(sizes).toBe(2);
    } finally {
      bridge.unmount();
    }
    expect(engine.slotCount()).toBe(0);
    expect(mock.liveNodeCount()).toBe(1); // host-owned root
  } finally {
    globalThis.__lim_core = original;
    if (port) Object.defineProperty(globalThis, '__miaobili', port);
    else Reflect.deleteProperty(globalThis, '__miaobili');
    if (app) Object.defineProperty(globalThis, '__app', app);
    else Reflect.deleteProperty(globalThis, '__app');
  }
});
