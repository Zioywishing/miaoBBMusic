import { engine, skia, SlotKind, type SlotHandle } from '@lim/ui-core';
import {
  batch,
  computed,
  createSlot,
  signal,
  untrack,
  type Accessor,
  type Scope,
} from '@lim/signals-runtime';
import type { TextInputPresentation } from '../components/TextInput';
import { isPrimary } from './chrome';
import { EMPTY_RECT, lerpBox, remaining, type Rect } from './coverMotion';
import { mapGlassPlate, type GlassBackdropSlots } from '../native/glass';
import { createScalarTweenController } from '../native/motion';
import { bindMotionMapping, type MotionValue } from '../native/motionMapping';
import { tryTransitionInputs } from '../native/transition';
import { DURATION } from '../theme/motion';

export const SEARCH_BAR_IDLE_GAP = 12;
const NAV_ICON_SIZE = 25;
const BAR_ICON_SIZE = 20;
export type ReturningSearchMode = 'idle' | 'results';

export interface ReturningSearchProjection {
  readonly rect: readonly [number, number, number, number];
  readonly leavingRect?: readonly [number, number, number, number] | null | undefined;
  readonly light: boolean;
  readonly query: string;
  readonly mode: ReturningSearchMode;
  readonly draft: string;
  readonly showSubmit: boolean;
  readonly placeholder?: string | undefined;
  readonly editor?: TextInputPresentation | undefined;
}

type Destination = 'nav' | ReturningSearchMode;
interface Endpoint {
  kind: Destination | 'interrupted';
  rect: Rect;
  iconSize: number;
  iconInset: number;
  tone: number;
  background: number;
  body: number;
  chrome: number;
  bodyY: number;
  text: number;
}
function endpoint(kind: Destination, rect: Rect, iconSize: number): Endpoint {
  const nav = kind === 'nav';
  return {
    kind,
    rect,
    iconSize,
    iconInset: nav ? rect[2] / 2 : 16 + iconSize / 2,
    tone: nav ? 0 : 1,
    background: kind === 'idle' ? 1 : 0,
    body: nav ? 0 : 1,
    chrome: nav ? 0 : 1,
    bodyY: 0,
    text: nav ? 0 : 1,
  };
}

interface Flight {
  initial: Rect;
  from: Endpoint;
  target: Endpoint;
  start: number;
}
function allocate(scope: Scope) {
  const box = () => createSlot(scope, SlotKind.Vec4, EMPTY_RECT).handle;
  return {
    overlayHide: createSlot(scope, SlotKind.Matrix, skia().Matrix.identity()).handle,
    clock: tryTransitionInputs()?.search ?? createSlot(scope, SlotKind.Scalar, 1).handle,
    rect: box(),
    dest: box(),
    initial: box(),
    visual: box(),
    alpha: box(),
    progress: createSlot(scope, SlotKind.Scalar, 1).handle,
    bodyShift: createSlot(scope, SlotKind.Matrix, skia().Matrix.identity()).handle,
    bodyAlpha: createSlot(scope, SlotKind.Scalar, 1).handle,
    textShift: createSlot(scope, SlotKind.Matrix, skia().Matrix.identity()).handle,
    chromeShift: createSlot(scope, SlotKind.Matrix, skia().Matrix.identity()).handle,
    background: createSlot(scope, SlotKind.Scalar, 0).handle,
    blurOpacity: createSlot(scope, SlotKind.Scalar, 0).handle,
    textAlpha: createSlot(scope, SlotKind.Scalar, 1).handle,
    offsets: createSlot(scope, SlotKind.Vec2, [0, 0]).handle,
  };
}
export type SearchSlots = ReturnType<typeof allocate>;

export function createSearchFlight() {
  const anchors = new Map<Destination, Endpoint>();
  const request = signal<Flight | null>(null);
  const navRect = signal<Rect | null>(null);
  const resting = signal<Endpoint | null>(null);
  const leaving = signal<ReturningSearchProjection | null>(null);
  const outputs = signal<SearchSlots | null>(null);
  let clock: ReturnType<typeof createScalarTweenController> | undefined;
  type EditorFrame = TextInputPresentation & { readonly showSubmit: boolean };
  let readEditor: (() => EditorFrame) | undefined;
  let capturedEditor: EditorFrame | undefined;

  // Navigation can dispatch host blur before the next route update. Read both
  // the editor slots and its companion button while they still match the frame.
  function captureEditor() {
    capturedEditor = readEditor?.();
  }

  function bindEditor(read: () => EditorFrame) {
    readEditor = read;
    return () => {
      if (readEditor === read) readEditor = undefined;
    };
  }

  let route: string | undefined;
  let destination: Destination | null = null;
  let pending: Endpoint | null = null;

  function displayed(): Endpoint | null {
    const state = untrack(outputs);
    const run = untrack(request);
    if (!state || !run) return pending ?? untrack(resting);
    const eng = engine();
    const [tone, iconSize] = eng.getSlot(state.visual);
    const [background, body, chrome] = eng.getSlot(state.alpha);
    const [iconInset, bodyY] = eng.getSlot(state.offsets);
    return {
      kind: 'interrupted',
      rect: eng.getSlot(state.rect),
      tone,
      iconSize,
      iconInset,
      background,
      body,
      chrome,
      bodyY,
      text: eng.getSlot(state.textAlpha),
    };
  }

  function settle(target: Endpoint | null) {
    pending = null;
    batch(() => {
      resting(target);
      request(null);
      leaving(null);
    });
  }

  function begin(target: Endpoint) {
    const from = pending;
    if (!from || !clock) return;
    pending = null;
    request({ initial: from.rect, from, target, start: 0 });
    clock.start(1, { from: 0, durationSecs: DURATION.search / 1000, curve: 'linear' });
  }

  // Only the host knows when the terminal sample has actually been presented.
  function settleCommitted(): boolean {
    const run = untrack(request);
    const state = untrack(outputs);
    if (!run || !state || engine().getSlot(state.clock) !== 1) return false;
    settle(run.target);
    return true;
  }

  function measure(
    kind: Destination,
    rect: Rect,
    iconSize = kind === 'nav' ? NAV_ICON_SIZE : BAR_ICON_SIZE,
  ) {
    if (!(rect[2] > 0 && rect[3] > 0 && iconSize > 0) || !rect.every(Number.isFinite)) return;
    const next = endpoint(kind, rect, iconSize);
    anchors.set(kind, next);
    if (kind === 'nav') {
      const dock = untrack(navRect);
      if (!dock || !rect.every((v, i) => dock[i] === v)) navRect(rect);
    }
    if (kind !== destination) return;
    const old = untrack(request);
    if (pending) {
      begin(next);
      return;
    }
    const previous = old?.target ?? untrack(resting);
    if (
      previous?.kind === kind &&
      previous.iconSize === iconSize &&
      rect.every((v, i) => previous.rect[i] === v)
    )
      return;
    if (!old || !clock) {
      resting(next);
      return;
    }
    const start = clock.current();

    const from = displayed()!;
    const capture = untrack(leaving);
    batch(() => {
      if (capture) leaving({ ...capture, rect });
      request({ ...old, from, target: next, start });
    });
  }

  function syncRoute(
    next: string,
    reduced: boolean,
    results: boolean,
    query: string,
    draft: string,
    showSubmit: boolean,
  ) {
    const target =
      next === 'search' ? (results ? 'results' : 'idle') : isPrimary(next) ? 'nav' : null;
    if (route === next && target === destination && !reduced) return;
    const frame = capturedEditor;
    capturedEditor = undefined;
    const previous = destination;
    const source = displayed();
    route = next;
    destination = target;
    const anchor = target ? (anchors.get(target) ?? null) : null;
    if (reduced || !source || !previous || !target || previous === target) {
      clock?.snap(1);
      settle(anchor);
      return;
    }
    const closing = target === 'nav';
    const bar = anchors.get(previous);
    if (closing && (!anchor || !bar || previous === 'nav')) {
      settle(anchor);
      return;
    }
    const from = { ...source };
    if (closing && previous === 'results' && source.kind !== 'interrupted') from.background = 1;
    if (!closing && source.kind !== 'interrupted') {
      from.body = 0;
      from.chrome = 0;
      from.text = 0;
    }
    batch(() => {
      pending = from;
      request(null);
      if (closing) {
        const editor = frame ?? readEditor?.();
        leaving({
          mode: previous as ReturningSearchMode,
          rect: anchor!.rect,
          leavingRect: bar!.rect,
          query,
          editor,
          draft: editor?.text ?? draft,
          showSubmit: editor?.showSubmit ?? showSubmit,
          light: false,
        });
        begin(anchor!);
      } else {
        leaving(null);
        // A new search page must publish its own layout generation before takeoff.
        anchors.delete(target);
        resting(null);
      }
    });
  }

  function mount(scope: Scope) {
    const slots = allocate(scope);
    const input = slots.clock;
    clock = createScalarTweenController(scope, input, { initial: 1, curve: 'linear' });
    outputs(slots);
    const activeTarget = destination && anchors.get(destination);
    if (activeTarget && pending) begin(activeTarget);
    scope.onCleanup(() => {
      capturedEditor = undefined;
      clock = undefined;
      route = undefined;
      destination = null;
      anchors.clear();
      navRect(null);
      outputs(null);
      settle(null);
    });
    bindMotionMapping(scope, (m) => {
      const run = request();
      const t = m.read(input);
      const end = run?.target ?? resting();
      const to = end ?? endpoint('nav', EMPTY_RECT, NAV_ICON_SIZE);
      const from = run?.from ?? to;
      const returning = !!run && to.kind === 'nav';
      const start = run?.start ?? 0;
      const q = remaining(m, t, start);
      const progress = run ? m.curve(t, 'cover') : 1;
      const p = start > 0 ? remaining(m, progress, m.curve(start, 'cover')) : progress;
      m.write(slots.progress, progress);
      m.write(slots.initial, ...(run?.initial ?? to.rect));
      const rect = lerpBox(m, from.rect, to.rect, p);
      const [x, y, , h] = rect;
      const [tx, ty, , th] = to.rect;
      const smooth = (v: MotionValue) => m.curve(v, 'smooth');
      const delayed = (delay: number) => smooth(m.div(m.sub(q, delay), 1 - delay));
      const body = m.lerp(
        from.body,
        to.body,
        returning ? smooth(m.div(q, 0.6)) : from.kind === 'nav' ? delayed(0.12) : smooth(q),
      );
      const chrome = m.lerp(
        from.chrome,
        to.chrome,
        returning ? smooth(m.div(q, 0.7)) : delayed(0.18),
      );
      const bg = m.lerp(from.background, to.background, smooth(q));
      const sh = from.rect[3];
      const distance = from.rect[1] + sh - ty - th;
      const lag = Math.min(48, Math.abs(distance) * 0.25);
      const bodyY = returning
        ? m.lerp(from.bodyY, 16, p)
        : m.mul(
            m.add(from.kind === 'interrupted' ? from.bodyY : distance, m.mul(lag, p)),
            m.sub(1, p),
          );
      const text = m.lerp(from.text, to.text, returning ? smooth(m.div(q, 0.6)) : delayed(0.18));
      m.write(slots.rect, ...rect);
      m.write(slots.dest, ...to.rect);
      const active = run ? 1 : 0;
      const tone = m.lerp(from.tone, to.tone, p);
      m.write(slots.blurOpacity, m.sub(1, tone));
      m.write(
        slots.visual,
        tone,
        m.lerp(from.iconSize, to.iconSize, p),
        active,
        returning ? active : 0,
      );
      const scale = m.lerp(0.82, 1, chrome);
      m.write(slots.alpha, bg, body, chrome, scale);
      const snapshot = leaving();
      const [bx, by, bw, bh] = snapshot?.leavingRect ?? to.rect;
      const idle = (snapshot?.mode ?? to.kind) === 'idle';
      const px = idle ? bx + bw + SEARCH_BAR_IDLE_GAP + bh / 2 : bx - 28;
      const py = by + bh / 2;
      const cy = m.add(y, m.mul(h, 0.5));
      const offset = (pivot: number, d: MotionValue) =>
        m.add(m.mul(pivot, m.sub(1, scale)), m.clamp(d, -14, 14));
      m.write(slots.textShift, 1, 0, m.sub(x, tx), 0, 1, m.sub(cy, ty + th / 2));
      if (run)
        m.write(
          slots.chromeShift,
          scale,
          0,
          offset(px, idle ? m.sub(m.add(x, rect[2]), bx + bw) : m.sub(x, bx)),
          0,
          scale,
          offset(py, m.sub(cy, py)),
        );
      else m.write(slots.chromeShift, 1, 0, 0, 0, 1, 0);

      m.write(slots.bodyShift, 1, 0, 0, 0, 1, bodyY);
      m.write(slots.bodyAlpha, body);
      m.write(slots.background, bg);
      m.write(slots.textAlpha, text);
      m.write(slots.offsets, m.lerp(from.iconInset, to.iconInset, p), bodyY);
    });
    return slots;
  }
  return {
    mount,
    settleCommitted,
    bindEditor,
    captureEditor,
    measure,
    syncRoute,
    outputs,
    navRect: () => navRect(),
    leaving,
    active: computed(() => !!request()),
    source: computed(() => request()?.from.kind ?? null),
  };
}

export type SearchFlight = ReturnType<typeof createSearchFlight>;
export interface SearchGlassFlightSlots {
  readonly searchShift: SlotHandle<'matrix'>;
  readonly searchIconShift: SlotHandle<'matrix'>;
  readonly searchTextShift: SlotHandle<'matrix'>;
  readonly searchBodyShift: SlotHandle<'matrix'>;
  readonly searchBodyAlpha: SlotHandle<'scalar'>;
  /** Optional 120Hz scalar slot driving Search exit backdrop opacity (`1 -> 0` in flight, `1` idle). */
  readonly searchBgAlpha?: SlotHandle<'scalar'> | null | undefined;
  readonly searchChromeShift: SlotHandle<'matrix'>;
  readonly searchChromeAlpha: SlotHandle<'scalar'>;
  readonly pillTranslation: SlotHandle<'matrix'>;
  readonly pillShapeRect: SlotHandle<'vec4'>;
  /** Optional 120Hz matrix slot smoothly scaling `<SearchMagnifier>` between `25dp <-> 20dp` around icon center. */
  readonly iconScale?: SlotHandle<'matrix'> | null | undefined;
  /** Optional 120Hz scalar slot (`0` = nav search button tone, `1` = search bar tone; open `0->1`, close `1->0`). */
  readonly toneAlpha?: SlotHandle<'scalar'> | null | undefined;
  readonly overlayHide?: SlotHandle<'matrix'> | null | undefined;
  readonly navSearchHide?: SlotHandle<'matrix'> | null | undefined;
  readonly glassSlots?: GlassBackdropSlots | null | undefined;
}

export interface SearchGlassFlightSpec {
  readonly role: 'active' | 'returning';
  readonly mode: ReturningSearchMode;
  readonly destRect: readonly [number, number, number, number];
  readonly dpr: number;
  readonly spaceScale: number;
  readonly light: boolean;
  /** Light glass flag of the NavigationBar search button (`toneAlpha = 0`, defaults to `light`). */
  readonly navLight?: boolean | undefined;
  /** Light glass flag of the Search bar (`toneAlpha = 1`, defaults to `light`). */
  readonly searchLight?: boolean | undefined;
  /** Base layout size of `<SearchMagnifier>` in dp (defaults to `20` for `'active'`, `25` for `'returning'`). */
  readonly iconBaseSize?: number | undefined;
  /** Keep SVG stroke and shadow in a common source space across both hosts. */
  readonly glyphSize?: number | undefined;
  readonly performance: boolean;
}

/** Each mounted pill consumes the same world-space state and owns only local transforms. */
export function bindSearchGlassFlight(
  scope: Scope,
  flight: SearchFlight,
  slots: SearchGlassFlightSlots,
  readSpec: Accessor<SearchGlassFlightSpec>,
  glass: Accessor<GlassBackdropSlots | null>,
) {
  bindMotionMapping(scope, (m) => {
    const spec = readSpec();
    const { destRect: dest, spaceScale: s } = spec;
    const returning = spec.role === 'returning';
    const [dx, dy, dw, dh] = dest;
    const state = flight.outputs();
    const active = flight.active() && state;
    const base = spec.iconBaseSize ?? (returning ? NAV_ICON_SIZE : BAR_ICON_SIZE);
    const [x, y, w, h] = active
      ? ([0, 1, 2, 3].map((i) => m.read(active.rect, i)) as [
          MotionValue,
          MotionValue,
          MotionValue,
          MotionValue,
        ])
      : dest;
    const tone = active ? m.read(active.visual, 0) : returning ? 0 : 1;
    const size = active ? m.read(active.visual, 1) : base;
    const inset = returning ? dw / 2 : 16 + base / 2;
    const iconInset = active ? m.read(active.offsets, 0) : inset;
    // Both hosts place the icon from the same world-space center. Quantize
    // before subtracting either parent to avoid distinct f32 round trips.
    const center = (v: MotionValue) => m.div(m.round(m.mul(v, 256)), 256);
    const iconX = center(m.add(x, iconInset));
    const iconY = center(m.add(y, m.mul(h, 0.5)));
    const deltaX = m.sub(x, dx);
    const chrome = active ? m.read(active.alpha, 2) : 1;
    m.write(slots.searchShift, m.div(w, dw), 0, deltaX, 0, m.div(h, dh), m.sub(y, dy));
    m.write(slots.searchIconShift, 1, 0, m.sub(iconX, dx + inset), 0, 1, m.sub(iconY, dy + dh / 2));

    m.write(slots.searchChromeAlpha, chrome);
    if (slots.searchBgAlpha) m.write(slots.searchBgAlpha, active ? m.read(active.alpha, 0) : 1);
    if (slots.toneAlpha) m.write(slots.toneAlpha, tone);
    if (slots.iconScale) {
      const k = m.div(size, spec.glyphSize ?? base),
        a = m.mul(0.5, m.sub(base, size));
      m.write(slots.iconScale, k, 0, a, 0, k, a);
    }
    const snap = (v: MotionValue) => (s === 1 ? center(v) : m.div(m.round(m.mul(v, s)), s));
    m.write(slots.pillTranslation, 1 / s, 0, m.sub(snap(x), dx), 0, 1 / s, m.sub(snap(y), dy));
    m.write(slots.pillShapeRect, 0, 0, m.mul(w, s), m.mul(h, s));
    const plate = glass();
    if (plate)
      mapGlassPlate(
        m,
        plate,
        [x, y, w, h],
        m.lerp(Number(spec.navLight), Number(spec.searchLight), tone),
        spec.performance,
      );
  });
}
