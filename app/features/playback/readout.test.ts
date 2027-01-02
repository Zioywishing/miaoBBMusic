import { expect, test } from 'bun:test';
import {
  SlotKind,
  type SlotHandle,
  type NodeHandle,
  type ReactivePictureHandle,
} from '@lim/ui-core';
import {
  createSlot,
  signal,
  mountLimApp,
  flushAll,
  flushDeferredDisposals,
} from '@lim/signals-runtime';
import { DragPhase, resetA11yRegistry, type LimTextGlobal } from '@lim/signals-widgets';
import { createStrictMockLimCore } from '../../../lim/bindings/js/signals-runtime/tests/mockLimCore';
import { createAppInteractions } from '../../native/interactions';
import { flushMockMappings } from '../../native/motionMapping';
import type { LimMediaImageGlobal } from '../../native/mediaImage';
import { createPlayerControlsStore } from '../../stores/player/controls';
import type { PlayerStageProjection } from '../../contracts/player';
import { GestureReadout } from './PlaybackTime';
import { PlayerTimeline } from './PlayerTimeline';
function baseStage(overrides: Partial<PlayerStageProjection> = {}): PlayerStageProjection {
  return {
    active: true,
    live: false,
    videoReady: true,
    paused: false,
    ended: false,
    loading: false,
    error: null,
    audioOnly: false,
    audioFocus: false,
    fullscreen: false,
    pip: false,
    pipSupported: true,
    locked: false,
    controlsVisible: true,
    drawerOpen: false,
    drawerSection: '',
    boostActive: false,
    gesturesEnabled: true,
    title: 'MiaoBili Live Session',
    posterAsset: 'm:1',
    aspectRatio: 'fit',
    mirrorHorizontal: false,
    positionMs: 30_000,
    durationMs: 120_000,
    bufferedMs: 60_000,
    scrubMs: null,
    scrubThumbAsset: '',
    speed: 1,
    volume: 0.8,
    muted: false,
    canNext: true,
    canPrev: true,
    showDanmaku: true,
    danmakuEnabled: true,
    showSubtitles: true,
    subtitlesEnabled: false,
    sleepLabel: '',
    sleepEndOfTrack: false,
    loopA: null,
    loopB: null,
    loopCount: 0,
    chapters: [
      { fromMs: 0, title: '开场' },
      { fromMs: 60_000, title: '副歌' },
    ],
    autoNext: null,
    liveOnline: true,
    liveQuality: 0,
    liveQualityLabel: '',
    liveQualities: [],
    liveLineIndex: 0,
    liveLines: [],
    liveNotice: null,
    coarse: false,
    reduced: false,
    safeTop: 0,
    safeRight: 0,
    safeBottom: 0,
    safeLeft: 0,
    ...overrides,
  };
}

function mount(mode: 'seek' | 'volume' | 'timeline', cover = false) {
  const mock = createStrictMockLimCore(),
    eng = mock.core.engine;
  const g = globalThis as Record<string, unknown>;
  const saved = Object.fromEntries(
    ['__lim_core', '__lim_text', '__lim_media_image'].map((k) => [k, g[k]]),
  );
  g['__lim_core'] = mock.core;
  let id = 0;
  const picture = () => mock.core.skia.recordPicture([]) as unknown as ReactivePictureHandle;
  const paragraph = () => ({ id: ++id, picture: picture(), width: 7, height: 20 });
  g['__lim_text'] = {
    bindParagraph: paragraph,
    updateParagraph: paragraph,
    destroyParagraph() {},
  } satisfies LimTextGlobal;
  const assets = new Map<number, string>();
  g['__lim_media_image'] = {
    bind(_, key) {
      assets.set(++id, key);
      return { id, picture: picture() };
    },
    update(i, key) {
      assets.set(i, key);
      return true;
    },
    unbind(i) {
      return assets.delete(i);
    },
  } satisfies LimMediaImageGlobal;
  const root = eng.createViewport(0, { width: 400, height: 200 }, 1);
  const stage = signal(
    baseStage({ chapters: cover ? [{ fromMs: 0, title: 'Intro', coverAsset: 'm:chapter' }] : [] }),
  );
  const interactions = createAppInteractions();
  const controls = createPlayerControlsStore();
  controls.sync(stage());
  controls.beginScrub(0);
  let gesture!: SlotHandle<'vec4'>, clock!: SlotHandle<'vec4'>;
  const app = mountLimApp(
    (scope) => {
      gesture = createSlot(scope, SlotKind.Vec4, [0, 60000, 30000, 0]).handle;
      clock = createSlot(scope, SlotKind.Vec4, [0, 120000, 0, -1]).handle;
      return mode !== 'timeline'
        ? GestureReadout(scope, gesture, clock, () => ({ mode }), stage)
        : PlayerTimeline(scope, {
            stage,
            controls,
            width: () => 400,
            interactions: interactions.registry,
            reduced: () => true,
            onAction() {},
          });
    },
    { viewport: 0, root },
  );
  const body = eng.children(root)[0]!;
  const x = (n: NodeHandle) => {
    const slot = mock.getNodeVisual(n)?.transform as SlotHandle<'matrix'> | undefined;
    return slot ? eng.getSlot(slot)[2] : 0;
  };
  const width = (n: NodeHandle) => {
    const dim = mock.getNodeStyle(n)?.size?.width;
    if (!dim || !('value' in dim) || typeof dim.value !== 'number')
      throw new Error('Missing mock width');
    return dim.value;
  };
  return {
    mock,
    interactions,
    stage,
    assets,
    eng,
    gesture,
    clock,
    body,
    x,
    width,
    dispose() {
      app.unmount();
      flushDeferredDisposals();
      resetA11yRegistry();
      Object.assign(g, saved);
    },
  };
}

test('seek HUD reserves duration width and centers the visible time, total and signed delta as one run', () => {
  const h = mount('seek');
  try {
    const { eng, mock, body, x, width } = h;
    const row = eng.children(body)[0]!;
    const hour = 3600000;
    const check = (span: number) => {
      const edges: number[] = [];
      function visit(n: NodeHandle, left: number) {
        const visual = mock.getNodeVisual(n);
        const opacity = visual?.layer?.opacity as SlotHandle<'scalar'> | undefined;
        if (opacity && eng.getSlot(opacity) === 0) return;
        left += x(n);
        if (visual?.transform && opacity) {
          edges.push(left, left + width(n));
          return;
        }
        for (const child of eng.children(n)) visit(child, left);
      }
      visit(row, 0);
      expect(Math.max(...edges) - Math.min(...edges)).toBe(span);
      expect(Math.max(...edges) + Math.min(...edges)).toBe(width(row));
    };
    const punctuation = 12 + 8 + 10 + 4;
    check(3 * 32 + punctuation);
    h.stage({ ...h.stage(), durationMs: 100 * hour });
    eng.setSlot(h.clock, [0, 100 * hour, 0, -1]);
    flushAll();
    flushMockMappings();
    expect(width(row)).toBe(3 * 57 + punctuation);
    const before = mock.trace.length;
    for (const [ms, w] of [
      [0, 32],
      [hour, 43],
      [10 * hour, 50],
      [100 * hour, 57],
    ] as const) {
      eng.setSlot(h.gesture, [0, ms, -ms, 0]);
      flushMockMappings();
      check(2 * w + 57 + punctuation);
    }
    expect(
      mock.trace.slice(before).filter((s) => /setStyle|setVisual|recordPicture/.test(s)),
    ).toEqual([]);
  } finally {
    h.dispose();
  }
});
test('measured timestamp bubble leaves a safe margin at both ends', () => {
  const h = mount('timeline');
  try {
    const bubble = h.eng.children(h.body)[1]!;
    expect(h.x(bubble)).toBe(8);
    h.interactions.bridge.dispatchNodeDrag(h.eng.children(h.body)[0]!, 400, 22, DragPhase.Down);
    flushAll();
    flushMockMappings();
    expect(h.x(bubble) + h.eng.layout(bubble).width).toBe(392);
  } finally {
    h.dispose();
  }
});
test('chapter cover switches to scrub asset and back during the same drag', () => {
  const h = mount('timeline', true);
  try {
    expect([...h.assets.values()]).toEqual(['m:chapter']);
    for (const asset of ['m:preview', '']) {
      h.stage({ ...h.stage(), scrubThumbAsset: asset });
      flushAll();
      flushDeferredDisposals();
      expect([...h.assets.values()]).toEqual([asset || 'm:chapter']);
    }
  } finally {
    h.dispose();
  }
});
test('scrub timestamp adapts to duration changes and centers short values in the reserved width', () => {
  const h = mount('timeline');
  try {
    const { eng, body, width, x } = h;
    const bubble = eng.children(body)[1]!;
    const card = eng.children(bubble).slice(-1)[0]!;
    const row = eng.children(card).slice(-1)[0]!;
    const stamp = eng.children(row)[0]!;
    expect(width(stamp)).toBe(32);
    h.stage({ ...h.stage(), durationMs: 360000000 });
    flushAll();
    flushMockMappings();
    expect(width(stamp)).toBe(57);
    expect(x(eng.children(stamp)[0]!)).toBe(12.5);
  } finally {
    h.dispose();
  }
});
test('volume digits and percent move together as the value crosses 10 and 100', () => {
  const h = mount('volume');
  try {
    const { eng, body, x, width } = h;
    const box = eng.children(body)[1]!;
    const active = eng.children(box)[1]!;
    const run = eng.children(active)[0]!;
    for (const [v, digits] of [
      [0.09, 1],
      [0.1, 2],
      [1, 3],
    ] as const) {
      eng.setSlot(h.gesture, [0, v, 0, 0]);
      flushMockMappings();
      expect(x(run)).toBe((width(box) - 7 * digits - 12) / 2);
    }
  } finally {
    h.dispose();
  }
});
test('chapter title shares thumbnail width with the duration-sized timestamp and gap', () => {
  const h = mount('timeline', true);
  try {
    const { eng, body, width } = h;
    const card = eng.children(eng.children(body)[1]!).slice(-1)[0]!;
    const row = eng.children(card).slice(-1)[0]!;
    const [time, title] = eng.children(row);
    for (const durationMs of [120000, 360000000]) {
      h.stage({ ...h.stage(), durationMs });
      flushAll();
      expect(width(time!) + 4 + width(title!)).toBe(128);
    }
  } finally {
    h.dispose();
  }
});
