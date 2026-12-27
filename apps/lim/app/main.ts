import {
  engine,
  hexColor4f,
  HitMode,
  skia,
  SlotKind,
  taffy,
  type LayoutRect,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
} from '@lim/ui-core';
import {
  computed,
  createDerivedSlot,
  fixed,
  flushAll,
  LimNode,
  mountLimApp,
  Show,
  signal,
  type Scope,
} from '@lim/signals-runtime';
import { LimText, TextAlign } from '@lim/signals-widgets';
import { createShell, type Shell, type ShellState } from './shell';

const t = taffy();
const px = t.Dimension.length;
const pad = t.LengthPercentage.length;
const inset = t.LengthPercentageAuto.length;
const fill = { width: t.Dimension.percent(1), height: t.Dimension.percent(1) };
const screen: TaffyStyle = {
  position: t.Position.Absolute,
  inset: { left: inset(0), top: inset(0) },
  size: fill,
};
const ignore = fixed({ hit: HitMode.IgnoreSubtree });
const pass = HitMode.PassThroughSelf;

function canvasFill(dark: boolean) {
  return [{ op: 'shape', paint: { color: hexColor4f(dark ? '#0e0f12' : '#f0f0e7') } }] as const;
}

function PageFrame(ui: Shell, capture: (node: NodeHandle) => void) {
  return LimNode(
    {
      style: () => {
        const { left, side, top, bottom } = ui.frame();
        return {
          ...screen,
          flexDirection: t.FlexDirection.Column,
          alignItems: t.AlignItems.Center,
          padding: { left: pad(left), right: pad(side), top: pad(top), bottom: pad(bottom) },
        };
      },
      visual: () => ({
        hit: HitMode.IgnoreSubtree,
        zIndex: -3,
        underlay: canvasFill(ui.dark()),
      }),
    },
    LimNode({
      style: () => ({ size: fill, maxSize: { width: px(ui.frame().limit) } }),
      onMountNode: capture,
    }),
  );
}

// Rust draws its own page-specific placeholders. This also signals background
// loads that leave existing content on screen, without intercepting input.
function Activity(ui: Shell) {
  return Show({
    when: ui.loading,
    children: (scope) => {
      const offset = createDerivedSlot(scope, SlotKind.Matrix, () =>
        skia().Matrix.translate(ui.reduced() ? 0 : ui.width() * (1.3 * ui.loadingPhase() - 0.3), 0),
      );
      return LimNode({
        style: () => ({
          position: t.Position.Absolute,
          inset: { left: inset(0), top: inset(ui.top()) },
          size: { width: t.Dimension.percent(ui.reduced() ? 1 : 0.3), height: px(2) },
        }),
        visual: () => ({
          transform: offset.handle,
          hit: HitMode.IgnoreSubtree,
          content: [
            { op: 'shape', paint: { color: hexColor4f(ui.dark() ? '#edeef0' : '#181a1f') } },
          ],
        }),
      });
    },
  });
}

function Toast(ui: Shell) {
  const size = signal({ width: 0, height: 0 });
  let card: NodeHandle | undefined;
  const node = Show({
    when: ui.toast,
    children: (scope, text) =>
      LimNode(
        {
          style: () => ({
            ...screen,
            flexDirection: t.FlexDirection.Column,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.End,
            padding: { bottom: pad(ui.bottom() + 20) },
          }),
          visual: ignore,
        },
        LimNode(
          {
            onMountNode: (handle) => {
              card = handle;
            },
            onUnmountNode: () => {
              card = undefined;
            },
            style: fixed({
              padding: { left: pad(16), right: pad(16), top: pad(10), bottom: pad(10) },
            }),
            visual: () => ({
              hit: HitMode.IgnoreSubtree,
              shape: { kind: 'RRect', rect: { x: 0, y: 0, ...size() }, radius: 10 },
              underlay: [
                {
                  op: 'shape',
                  paint: { color: hexColor4f(ui.dark() ? '#edeef0' : '#181a1f'), antiAlias: true },
                },
              ],
            }),
          },
          LimText(scope, {
            text,
            fontSize: fixed(14),
            lineHeight: fixed(21),
            fontWeight: fixed(500),
            maxWidth: () => Math.max(1, Math.min(ui.width() - 60, 440)),
            maxLines: fixed(3),
            textAlign: fixed(TextAlign.Center),
            color: () => hexColor4f(ui.dark() ? '#0e0f12' : '#fff'),
          }),
        ),
      ),
  });
  // Size the rounded background from SkParagraph's actual wrapped layout.
  function measure() {
    if (!card) return;
    const { width, height } = engine().layout(card);
    size({ width, height });
  }
  return { node, measure };
}

function mount(viewport: number, root: NodeHandle, initial: ShellState, touch: boolean) {
  const ui = createShell(initial, touch);
  const toast = Toast(ui);
  let content: NodeHandle;
  let body: NodeHandle;
  let outgoing: NodeHandle;
  let chrome: NodeHandle;
  let overlay: NodeHandle;

  function App(scope: Scope) {
    const slotStyle = computed<TaffyStyle>(() => ({
      ...screen,
      size: { width: px(ui.width()), height: px(ui.height()) },
    }));
    const changingPage = computed(() => {
      if (ui.compositeCover()) return false;
      const { kind } = ui.animation();
      return kind === 'page' || kind === 'cover-in' || kind === 'cover-out';
    });

    // Each page has independent frame and body opacity in the traces. Only
    // the foreground frame paints a canvas over the other page. Keep native
    // parents stable, including through back navigation and fullscreen.
    function pageLayer(leaving: boolean, capture: (node: NodeHandle) => void) {
      const hit = leaving ? HitMode.IgnoreSubtree : pass;
      const hidden = leaving ? ui.hiddenSource : ui.hiddenTarget;
      const shape = computed<NodeShape>(() => {
        const hole = hidden();
        if (!hole) return { kind: 'SelfBox' };
        const [x, y, width, height] = hole;
        // Mask just the static endpoint without altering any native child
        // or permanently cutting a hole in the fallback page picture.
        return {
          kind: 'Path',
          fillType: 'evenOdd',
          commands: [
            { op: 'addRect', rect: { x: 0, y: 0, width: ui.width(), height: ui.height() } },
            { op: 'addRect', rect: { x, y, width, height } },
          ],
        };
      });
      const foreground = computed(() => changingPage() && ui.animation().back === leaving);
      // The host blends cached covers directly. Keep both native pages
      // stationary and avoid writing unused opacity slots on those ticks.
      const frameOpacity = createDerivedSlot(scope, SlotKind.Scalar, () => {
        if (!foreground()) return 1;
        return leaving ? ui.animation().outgoingFrameAlpha : ui.animation().incomingFrameAlpha;
      });
      const opacity = createDerivedSlot(scope, SlotKind.Scalar, () => {
        if (!changingPage()) return leaving ? 0 : 1;
        return leaving ? ui.animation().outgoingAlpha : ui.animation().incomingAlpha;
      });
      const dx = leaving ? computed(() => ui.animation().outgoingDx) : ui.shift;
      const translation = createDerivedSlot(scope, SlotKind.Matrix, () =>
        skia().Matrix.translate(dx(), 0),
      );
      return LimNode(
        {
          style: slotStyle,
          visual: () =>
            foreground()
              ? {
                  hit,
                  zIndex: -1,
                  underlay: canvasFill(ui.dark()),
                  layer: { opacity: frameOpacity.handle },
                }
              : { hit, zIndex: -2 },
        },
        LimNode({
          style: slotStyle,
          visual: () => ({
            hit,
            shape: shape(),
            clip: hidden() ? 'Children' : 'None',
            transform: translation.handle,
            layer: changingPage() || leaving ? { opacity: opacity.handle } : null,
          }),
          onMountNode: capture,
        }),
      );
    }

    // Only the host owns descendants of outgoing, body, chrome and overlay.
    return [
      PageFrame(ui, (node) => {
        content = node;
      }),
      pageLayer(true, (node) => {
        outgoing = node;
      }),
      pageLayer(false, (node) => {
        body = node;
      }),
      LimNode({
        style: slotStyle,
        visual: fixed({ hit: pass }),
        onMountNode: (node) => {
          chrome = node;
        },
      }),
      Activity(ui),
      LimNode({
        style: slotStyle,
        visual: fixed({ hit: pass }),
        onMountNode: (node) => {
          overlay = node;
        },
      }),
      toast.node,
    ];
  }

  engine().setStyle(root, { size: fill });
  const app = mountLimApp(App, { viewport, root });
  flushAll();
  let measuredFrame: ReturnType<typeof ui.frame> | undefined;
  let measuredToast: string | false = false;
  let rect: LayoutRect;

  function update(state: ShellState, now: number) {
    ui.update(state, now);
    // withSpatial synchronizes dirty Taffy layout. Read once after the signal
    // batch, before the host repopulates its native children for this frame.
    const frame = ui.frame();
    const message = ui.toast();
    if (measuredFrame !== frame || (message && measuredToast !== message)) {
      // PageFrame starts at (0, 0). Its child's local box also preserves
      // the non-empty axis when a window is temporarily shorter than chrome.
      rect = engine().withSpatial(viewport, () => engine().layout(content));
      toast.measure();
      measuredFrame = frame;
    }
    measuredToast = message;
    return {
      body,
      outgoing,
      motion: ui.animation(),
      chrome,
      overlay,
      rect,
      dark: ui.dark(),
      view: ui.view(),
      animating: ui.animating(),
    };
  }
  return { root, update, viewportChanged: ui.viewportChanged, unmount: app.unmount };
}

let app: ReturnType<typeof mount> | undefined;
export const bridge = {
  update(viewport: number, root: NodeHandle, state: ShellState, now: number, touch: boolean) {
    if (app && !engine().sameNode(root, app.root))
      throw new Error('Unmount before replacing the viewport root');
    if (!app || app.viewportChanged(state))
      engine().setViewportSize(viewport, { width: state.w, height: state.h }, state.dpr);
    app ??= mount(viewport, root, state, touch);
    return app.update(state, now);
  },
  unmount() {
    app?.unmount();
    app = undefined;
    flushAll();
  },
};
Object.assign(globalThis, { __app: bridge });
