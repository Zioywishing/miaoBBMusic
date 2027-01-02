import { afterEach, expect, test } from 'bun:test';
import type { ImageHandle } from '@lim/ui-core';
import { COVER_STOPS, easeCurve } from '../theme/motion';
import { disposeTransitionHarnesses, createTransitionHarness } from './transitionHarness';
import type { ShellState, Transition } from './Shell';
import type { Rect } from './coverMotion';

afterEach(disposeTransitionHarnesses);

const list: ShellState = {
  route: 'home',
  params: null,
  w: 1280,
  h: 800,
  top: 61,
  bottom: 0,
  mini: 0,
  dpr: 2.25,
  systemDark: false,
  fullscreen: false,
  settings: {},
  loading: false,
  reduced: false,
};
const detail = { ...list, route: 'detail' };
const card: Rect = [47, 421.3125, 283, 159.1875],
  stage: Rect = [32, 113, 816, 432];
const enter: Transition = {
  kind: 'cover-in',
  from: card,
  to: stage,
  fromRadius: 16,
  toRadius: 0,
  image: [640, 360],
  coverImageSize: [640, 360],
  elapsedMs: 0,
  key: 'video',
};
const leave: Transition = {
  ...enter,
  kind: 'cover-out',
  from: stage,
  to: card,
  fromRadius: 0,
  toRadius: 16,
};
function near(actual: Rect | null, target: Rect) {
  expect(actual).not.toBeNull();
  target.forEach((v, i) =>
    expect(Math.abs(actual![i]! - v)).toBeLessThanOrEqual(Math.max(1e-5, Math.abs(v) * 2 ** -22)),
  );
}

test('37-stop cover, original card crop, static roots, final active frame and release', () => {
  const ui = createTransitionHarness(list, false);
  ui.update({ ...detail, transition: enter, compositeCover: true }, 0);
  expect(COVER_STOPS).toHaveLength(37);
  expect(ui.animation().rect).toEqual(card);
  expect(ui.eng.getSlot(ui.slots.decorMatrixSlot)).toEqual([1, 0, 47, 0, 1, 421.3125, 0, 0, 1]);
  expect(ui.eng.getSlot(ui.out.composite)).toEqual([1, 0]);
  let last = -1;
  for (const [time, progress] of COVER_STOPS) {
    expect(time).toBeGreaterThan(last);
    last = time;
    ui.step(time);
    const a = ui.animation();
    expect(a.rect![2]).toBeCloseTo(card[2] + progress * (stage[2] - card[2]), 5);
    expect(a.radius).toBeCloseTo(16 * (1 - progress), 5);
    expect(ui.eng.getSlot(ui.slots.frameRectSlot)).toEqual(a.rect!);
    expect(ui.eng.getSlot(ui.roots.incomingOpacity)).toBe(1);
    expect(ui.eng.getSlot(ui.roots.outgoingOpacity)).toBe(0);
    const [old, bg] = ui.eng.getSlot(ui.out.composite);
    expect(old).toBeCloseTo(a.outgoingAlpha * (1 - a.incomingFrameAlpha), 6);
    expect((1 - old) * (1 - bg)).toBeCloseTo(a.incomingAlpha * a.incomingFrameAlpha, 6);
  }
  expect(ui.animation()).toMatchObject({
    rect: stage,
    image: [56, 113, 768, 432],
    decorAlpha: 0,
    radius: 0,
  });
  expect(ui.animating()).toBeTrue();
  expect(ui.hiddenTarget()).not.toBeNull();
  ui.update(detail, 320);
  expect(ui.hiddenTarget()).toBeNull();
  expect(ui.animating()).toBeFalse();
  expect(ui.eng.getSlot(ui.slots.frameAlphaSlot)).toBe(0);
});

test('reversing a pressed cover captures the exact image crop, clip, radius, decor and page weights', () => {
  const ui = createTransitionHarness(list, false);
  ui.update({ ...detail, transition: { ...enter, fromScale: 0.984, elapsedMs: 40 } }, 40);
  const resume = ui.animation();
  ui.update({ ...list, transition: { ...leave, resume } }, 40);
  const a = ui.animation();
  expect(a).toMatchObject({
    rect: resume.rect,
    image: resume.image,
    clip: resume.clip,
    radius: resume.radius,
    decorAlpha: resume.decorAlpha,
    decorScale: resume.decorScale,
    incomingAlpha: resume.outgoingAlpha,
    outgoingAlpha: resume.incomingAlpha,
    outgoingFrameAlpha: resume.incomingFrameAlpha,
  });
  ui.step(0.25);
  const b = ui.animation();
  expect(b.incomingAlpha).toBeCloseTo(0.88746506, 5);
  expect(b.outgoingAlpha).toBeCloseTo(0.112534925, 5);
  expect(b.incomingFrameAlpha).toBe(1);
  expect(b.outgoingFrameAlpha).toBeCloseTo(0.17313065, 5);
  expect(b.radius).toBeCloseTo(14.153188, 5);
  expect(b.decorAlpha).toBeCloseTo(0.7407407, 5);
  expect(b.decorScale).toBeCloseTo(0.9969273, 5);
  near(b.rect, [45.574436, 386.4833, 342.92737, 189.8329]);
  near(b.image, [48.297756, 386.4833, 337.4807, 189.8329]);
  ui.step(1);
  expect(ui.animation()).toMatchObject({ rect: card, radius: 16, decorAlpha: 1 });
});

test('portrait live frame preserves fit, fill, fixed aspects, mirror and texture order on interruption', () => {
  for (const aspect of ['fit', 'fill', '4:3', '16:9']) {
    const ui = createTransitionHarness(list, false);
    const { eng, slots } = ui;
    const live = Object.freeze({ __limBrand: 'ImageHandle' }) as ImageHandle;
    const art = Object.freeze({ __limBrand: 'ImageHandle' }) as ImageHandle;
    eng.setSlot(slots.startImageSlot, art);
    eng.setSlot(slots.coverImageSlot, live);
    const config = {
      stageAspect: aspect,
      stageMirror: true,
      startImageSize: [360, 640] as const,
      coverImageSize: [640, 360] as const,
    };
    ui.update({ ...detail, transition: { ...enter, ...config, toLive: true } }, 0);
    for (const ms of [80, 240]) {
      ui.step(ms / 320);
      const [x, y, w, h] = ui.animation().rect!;
      const m = eng.getSlot(slots.coverMatrixSlot);
      const ratio = aspect === '4:3' ? 4 / 3 : aspect === '16:9' ? 16 / 9 : 360 / 640;
      const width = (aspect === 'fill' ? Math.max : Math.min)(w, h * ratio);
      expect(m[0]).toBeCloseTo(-width, 5);
      expect(m[2]).toBeCloseTo(x + (w + width) / 2, 5);
      expect(m[4]).toBeCloseTo(width / ratio, 5);
      expect(m[5]).toBeCloseTo(y + (h - width / ratio) / 2, 5);
      expect(eng.getSlot(slots.coverAlphaSlot)).toBe(1);
      expect(eng.getSlot(slots.startAlphaSlot)).toBeCloseTo(ui.animation().alpha, 6);
    }
    ui.step(0.25);
    const resume = { ...ui.animation(), liveHandedOff: true };
    const matrix = eng.getSlot(slots.coverMatrixSlot);
    expect(resume.startAlpha).toBeCloseTo(0.78378427, 5);
    ui.update({ ...list, transition: { ...leave, ...config, resume, fromLive: true } }, 80);
    expect(eng.getSlot(slots.startImageSlot)).toBe(art);
    expect(eng.getSlot(slots.coverImageSlot)).toBe(live);
    expect(eng.getSlot(slots.coverMatrixSlot)).toEqual(matrix);
    expect(ui.animation().startAlpha).toBe(resume.startAlpha);
    expect(ui.animation().coverAlpha).toBe(1);
    ui.step(120 / 320);
    expect(ui.animation()).toMatchObject({ startAlpha: 1, coverAlpha: 0 });
  }
});

test('fullscreen uses 1/64dp interior lengths and exact endpoints, reading opacity follows the same clock', () => {
  const start: Rect = [0, 106.1875, 390, 218.375],
    end: Rect = [0, 0, 390, 844];
  for (const back of [false, true]) {
    const ui = createTransitionHarness(detail, true);
    const move: Transition = {
      kind: back ? 'fullscreen-out' : 'fullscreen-in',
      from: back ? end : start,
      to: back ? start : end,
      elapsedMs: 0,
    };
    ui.update({ ...detail, fullscreen: !back, transition: move }, 0);
    for (const [ms, y, h] of back
      ? ([
          [40, 51.34375, 541.453125],
          [160, 100.453125, 252.09375],
          [319, 106.171875, 218.375],
        ] as const)
      : ([
          [40, 54.828125, 520.90625],
          [160, 5.71875, 810.265625],
          [319, 0, 843.984375],
        ] as const)) {
      ui.step(ms / 320);
      expect(ui.eng.getSlot(ui.inputs.fullscreenRect)).toEqual([0, y, 390, h]);
      const p = easeCurve(ms / 320);
      expect(ui.eng.getSlot(ui.inputs.fullscreenState)).toEqual([p, 0, 1, Number(!back)]);
      expect(ui.eng.getSlot(ui.slots.readingAlphaSlot)).toBeCloseTo(back ? p : 1 - p, 6);
    }
    ui.step(1);
    expect(ui.animation().rect).toEqual(move.to!);
    ui.clearTransition();
    expect(ui.eng.getSlot(ui.inputs.fullscreenState)[2]).toBe(0);
    expect(ui.eng.getSlot(ui.slots.readingAlphaSlot)).toBe(1);
  }
  const ui = createTransitionHarness(detail, true);
  const unrounded: Rect = [0.0123, 0.0333, 390.047, 844.066];
  const move: Transition = {
    kind: 'fullscreen-in',
    from: start,
    to: unrounded,
    fromRadius: 4,
    toRadius: 0,
    elapsedMs: 40,
  };
  ui.update({ ...detail, transition: move }, 40);
  expect(ui.animation().radius).toBeCloseTo(2.065709, 5);
  ui.step(319 / 320);
  expect(ui.animation().radius).toBeCloseTo(0.000004083243, 7);
  ui.step(1);
  expect(ui.animation().rect).toEqual(unrounded);
});

test('resize rebases current display without resetting time or endpoint visibility', () => {
  for (const kind of ['cover-in', 'fullscreen-in'] as const) {
    const ui = createTransitionHarness(list, false);
    ui.update({ ...detail, transition: { ...enter, kind, elapsedMs: 64 } }, 64);
    const old = ui.animation();
    const target: Rect = [16.005, 64.02, 760.9, 439.1];
    ui.update({ ...detail, w: 980, transition: { ...enter, kind, to: target, elapsedMs: 64 } }, 64);
    expect(ui.animation()).toEqual(old);
    ui.step(1);
    expect(ui.animation().rect).toEqual(target);
    ui.update({ ...detail, reduced: true, transition: enter }, 320);
    expect(ui.animating()).toBeFalse();
    expect(ui.hiddenTarget()).toBeNull();
  }
});

test('fullscreen exit keeps the actual pose through the intermediate resize measurement', () => {
  const ui = createTransitionHarness(detail, false);
  const move: Transition = {
    kind: 'fullscreen-out',
    elapsedMs: 0,
    from: [0, 0, 1280, 800],
    to: stage,
    toRadius: 12,
  };
  ui.update({ ...detail, transition: move }, 0);
  ui.step(0.375);
  const pose = ui.animation();
  const resized = { ...detail, w: 800, h: 1280 };
  ui.update({ ...resized, transition: { kind: 'none', elapsedMs: 0 } }, 120);
  expect(ui.animation()).toEqual(pose);
  const to: Rect = [0, 89.125, 800, 450];
  ui.update({ ...resized, transition: { ...move, to, elapsedMs: 120 } }, 120);
  expect(ui.animation()).toEqual(pose);
  ui.step(0.625);
  expect(ui.animation().rect![2]).toBeLessThan(pose.rect![2]);
  expect(ui.animation().fullscreenProgress).toBeCloseTo(easeCurve(0.625), 6);
  ui.step(1);
  expect(ui.animation().rect).toEqual(to);
  expect(ui.animation().radius).toBe(12);
  expect(ui.eng.getSlot(ui.inputs.fullscreenState)).toEqual([1, 12, 1, 0]);
  ui.clearTransition();
  expect(ui.eng.getSlot(ui.inputs.fullscreenState)[2]).toBe(0);
});

test('late video arrival and decoder size changes use the original artwork fade at 96ms', () => {
  const ui = createTransitionHarness(list, false);
  ui.update({ ...detail, transition: enter }, 0);
  ui.step(96 / 320);
  const before = ui.animation();
  expect(before.alpha).toBe(1);
  const reference = createTransitionHarness(list, false);
  reference.update({ ...detail, transition: { ...enter, elapsedMs: 96, toLive: true } }, 96);
  for (const size of [
    [640, 360],
    [854, 480],
  ] as const) {
    ui.update(
      {
        ...ui.state(),
        transition: { ...enter, toLive: true, startImageSize: size, elapsedMs: 96 },
      },
      96,
    );
    const frame = ui.animation();
    expect(frame.rect).toEqual(before.rect);
    expect(frame.alpha).toBe(reference.animation().alpha);
    expect(frame.alpha).toBeLessThan(1);
    expect(frame.startAlpha).toBe(frame.alpha);
    expect(frame.coverAlpha).toBe(1);
    expect(ui.eng.getSlot(ui.slots.frameAlphaSlot)).toBe(1);
    const matrix = ui.eng.getSlot(ui.slots.coverMatrixSlot);
    expect(matrix[0]).toBeGreaterThan(0);
    expect(matrix[4]).toBeGreaterThan(0);
  }
});

test('fullscreen reversal preserves both stage and reading-area opacity through a second reversal', () => {
  const ui = createTransitionHarness(detail, false);
  const screen: Rect = [0, 0, 1280, 800];
  const open: Transition = {
    kind: 'fullscreen-in',
    elapsedMs: 0,
    from: stage,
    to: screen,
    fromRadius: 16,
  };
  const close: Transition = {
    kind: 'fullscreen-out',
    elapsedMs: 0,
    from: screen,
    to: stage,
    toRadius: 16,
  };
  const pose = () => ({
    rect: ui.animation().rect,
    radius: ui.animation().radius,
    alpha: ui.eng.getSlot(ui.slots.readingAlphaSlot),
  });
  ui.update({ ...detail, fullscreen: true, transition: open }, 0);
  for (const move of [close, open]) {
    ui.step(0.15);
    const before = pose();
    ui.update({ ...detail, fullscreen: move === open, transition: move }, 0);
    expect(pose()).toEqual(before);
    ui.step(0.1);
    if (move === close) expect(pose().alpha).toBeGreaterThan(before.alpha);
    else expect(pose().alpha).toBeLessThan(before.alpha);
  }
  ui.step(1);
  expect(pose()).toEqual({ rect: screen, radius: 0, alpha: 0 });
});

test('tablet artwork and stage match the recorded float rectangles and corner radii in both directions', () => {
  const from: Rect = [32, 419.3125, 255, 143.4375],
    to: Rect = [32, 118.59375, 674, 379.125];
  const tablet = { ...list, w: 1138, h: 711, top: 57 };
  const video = { ...tablet, route: 'detail' };
  const forward = createTransitionHarness(tablet, false);
  const reverse = createTransitionHarness(video, false);
  forward.update({ ...video, transition: { ...enter, from, to } }, 0);
  reverse.update({ ...tablet, transition: { ...leave, from: to, to: from } }, 0);
  for (const [ms, radius, a, b] of [
    [40, 8.294134, [32, 274.48135, 456.79736, 256.94852], [32, 263.4249, 472.20264, 265.61398]],
    [80, 3.7696915, [32, 189.44481, 575.2812, 323.59567], [32, 348.46146, 353.7188, 198.96683]],
    [160, 0.6475087, [32, 130.76363, 657.0434, 369.58688], [32, 407.14264, 271.95663, 152.9756]],
    [240, 0.06188543, [32, 119.75688, 672.3794, 378.2134], [32, 418.14938, 256.62064, 144.3491]],
    [
      319,
      0.000018796568,
      [32, 118.5941, 673.9995, 379.12473],
      [32, 419.31213, 255.0005, 143.43777],
    ],
  ] as const) {
    for (const [ui, expected, r] of [
      [forward, a, radius],
      [reverse, b, 16 - radius],
    ] as const) {
      ui.step(ms / 320);
      const frame = ui.animation();
      near(frame.rect, expected);
      near(frame.image, expected);
      expect(Math.abs(frame.radius - r)).toBeLessThan(1e-5);
      expect(frame.clip).toEqual([0, 57, 1138, 654]);
      expect(frame.alpha).toBe(1);
    }
  }
  for (const ui of [forward, reverse]) {
    ui.step(1);
    expect(ui.animating()).toBeTrue();
    ui.clearTransition();
    expect(ui.animation().kind).toBe('none');
  }
});

test('intrinsic image dimensions do not draw an empty black frame or obscure the target at release', () => {
  const ui = createTransitionHarness(list, false);
  const move = { ...enter, coverImageSize: null };
  for (const elapsedMs of [0, 240, 320]) {
    ui.update({ ...detail, transition: { ...move, elapsedMs } }, elapsedMs);
    expect(ui.eng.getSlot(ui.slots.frameAlphaSlot)).toBe(0);
    expect(ui.eng.getSlot(ui.slots.placeholderAlphaSlot)).toBe(elapsedMs < 320 ? 1 : 0);
    expect(ui.animation().kind).toBe('cover-in');
    if (elapsedMs < 320) expect(ui.hiddenTarget()?.rect).toEqual(stage);
    else expect(ui.hiddenTarget()).toBeNull();
  }
  ui.clearTransition();
  ui.update({ ...detail, transition: move }, 0);
  ui.update({ ...detail, transition: enter }, 0);
  expect(ui.eng.getSlot(ui.slots.frameAlphaSlot)).toBe(1);
});

test('rotating a portrait stage at 160ms preserves every 1/64dp coordinate without a second truncation', () => {
  const portrait = { ...detail, w: 390, h: 844 };
  const ui = createTransitionHarness(portrait, false);
  const move: Transition = {
    kind: 'fullscreen-in',
    from: [0, 106.1875, 390, 219.375],
    to: [0, 0, 390, 844],
    elapsedMs: 0,
  };
  ui.update({ ...portrait, fullscreen: true, transition: move }, 0);
  ui.step(0.5);
  const pose = ui.animation();
  expect(pose.rect![3]).toBe(810.3125);
  const rotated = {
    ...portrait,
    fullscreen: true,
    w: 844,
    h: 390,
    transition: { ...move, to: [0, 0, 844, 390] as const, elapsedMs: 160 },
  };
  for (let i = 0; i < 3; i++) {
    ui.update(rotated, 160);
    expect(ui.animation()).toEqual(pose);
  }
  ui.step(1);
  expect(ui.animation().rect).toEqual(rotated.transition.to);
});
