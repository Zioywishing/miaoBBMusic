import { platformEvent } from './application/platform';
import { controlsEvent } from './player/controls';
import { watchEvent } from './player/watch';
import { drawerEvent } from './player/drawer';
import { composerEvent } from './social/composer';
import { socialControls } from './social/controls';
import { documentsEvent } from './features/documents';
import { tileMenuEvent } from './features/tileMenu';
import { preferenceControls as preferences } from './features/preferences';
import { tracksEvent } from './player/tracks';
import { downloadsEvent } from './downloads';
import { resumePrompt } from './player/resume';
import { keyboardEvent } from './application/keyboard';
import { commandEvent } from './application/commands';
import { pluginsEvent } from './plugins';
import { socialEvent } from './social';
import { libraryEvent } from './library';
import { compose } from './views/composition';
import { nativeLayers } from './views/attachments';
import { takePort } from './native/tasks';
import { createEvents } from './application/events';
import { discoveryEvent } from './features/discovery';
import { queueEvent } from './player/queue';
import { startupEvent } from './player/startup';
import { createRouter } from './router';
import { createWrites } from './application/writes';
import { updateEvent } from './features/update';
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
    when: () => ui.loading() || ui.loadingVisible(),
    children: (scope) => {
      const offset = createDerivedSlot(scope, SlotKind.Matrix, () =>
        skia().Matrix.translate(ui.reduced() ? 0 : ui.width() * (1.3 * ui.loadingPhase() - 0.3), 0),
      );
      const opacity = createDerivedSlot(scope, SlotKind.Scalar, () => ui.loadingAlpha());
      return LimNode({
        style: () => ({
          position: t.Position.Absolute,
          inset: { left: inset(0), top: inset(ui.top()) },
          size: { width: t.Dimension.percent(ui.reduced() ? 1 : 0.3), height: px(2) },
        }),
        visual: () => ({
          transform: offset.handle,
          layer: { opacity: opacity.handle },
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
    when: ui.toastDisplay,
    children: (scope, text) => {
      const shift = createDerivedSlot(scope, SlotKind.Matrix, () =>
        skia().Matrix.translate(0, ui.toastDy()),
      );
      const opacity = createDerivedSlot(scope, SlotKind.Scalar, () => ui.toastAlpha());
      return LimNode(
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
              size({ width: 0, height: 0 });
            },
            style: fixed({
              padding: { left: pad(16), right: pad(16), top: pad(10), bottom: pad(10) },
            }),
            visual: () => {
              const s = size();
              return {
                hit: HitMode.IgnoreSubtree,
                transform: shift.handle,
                layer: { opacity: opacity.handle },
                shape:
                  s.width > 0 && s.height > 0
                    ? { kind: 'RRect', rect: { x: 0, y: 0, ...s }, radius: 10 }
                    : { kind: 'SelfBox' },
                underlay: [
                  {
                    op: 'shape',
                    paint: {
                      color: hexColor4f(ui.dark() ? '#edeef0' : '#181a1f'),
                      antiAlias: true,
                    },
                  },
                ],
              };
            },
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
      );
    },
  });
  // Size the rounded background from SkParagraph's actual wrapped layout.
  // Read layout inside `withSpatial` (read-only phase) and commit the signal
  // update afterwards so UiEngine is never mutated during `SpatialQuery`.
  function readLayout() {
    if (!card) return undefined;
    const { width, height } = engine().layout(card);
    return { width, height };
  }
  function applyLayout(box: { width: number; height: number } | undefined) {
    if (!box) return false;
    const prev = size();
    if (prev.width === box.width && prev.height === box.height) return false;
    size(box);
    return true;
  }
  return { node, readLayout, applyLayout };
}

function mount(viewport: number, root: NodeHandle, initial: ShellState, touch: boolean) {
  const ui = createShell(initial, touch);
  const toast = Toast(ui);
  let content: NodeHandle;
  const layers = nativeLayers();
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
    function pageLayer(leaving: boolean) {
      const hit = leaving ? HitMode.IgnoreSubtree : pass;
      const hidden = leaving ? ui.hiddenSource : ui.hiddenTarget;
      const shape = computed<NodeShape>(() => {
        const hole = hidden();
        if (!hole) return { kind: 'SelfBox' };
        const [x, y, width, height] = hole.rect;
        // Cover a full physical pixel of antialiasing on the page copy
        // only. The moving shape keeps the measured radius and bounds.
        const bleed = hole.radius > 0 ? ui.pixelSize() : 0;
        const rect = {
          x: x - bleed,
          y: y - bleed,
          width: width + 2 * bleed,
          height: height + 2 * bleed,
        };
        // Mask just the static endpoint without altering any native child
        // or permanently cutting a hole in the fallback page picture.
        return {
          kind: 'Path',
          fillType: 'evenOdd',
          commands: [
            { op: 'addRect', rect: { x: 0, y: 0, width: ui.width(), height: ui.height() } },
            hole.radius > 0
              ? { op: 'addRRect', rect, radius: hole.radius + bleed }
              : { op: 'addRect', rect },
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
          attach: layers.attach(leaving ? 'outgoing' : 'body'),
        }),
      );
    }

    // Only the host owns descendants of outgoing, body, chrome and overlay.
    return [
      PageFrame(ui, (node) => {
        content = node;
      }),
      pageLayer(true),
      pageLayer(false),
      LimNode({ style: slotStyle, visual: fixed({ hit: pass }), attach: layers.attach('chrome') }),
      Activity(ui),
      LimNode({ style: slotStyle, visual: fixed({ hit: pass }), attach: layers.attach('overlay') }),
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
    const message = ui.toastDisplay();
    let toastBox: { width: number; height: number } | undefined;
    if (measuredFrame !== frame || (message && measuredToast !== message)) {
      // PageFrame starts at (0, 0). Its child's local box also preserves
      // the non-empty axis when a window is temporarily shorter than chrome.
      rect = engine().withSpatial(viewport, () => {
        const measured = engine().layout(content);
        toastBox = toast.readLayout();
        return measured;
      });
      if (toast.applyLayout(toastBox)) flushAll();
      measuredFrame = frame;
    }
    measuredToast = message;
    return {
      body: layers.get('body'),
      outgoing: layers.get('outgoing'),

      motion: ui.animation(),
      chrome: layers.get('chrome'),
      overlay: layers.get('overlay'),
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
  ...createEvents(takePort()),
  keyboard: keyboardEvent,
  platform: platformEvent,
  controls: controlsEvent,
  watch: watchEvent,
  drawer: drawerEvent,
  composer: composerEvent,
  social_controls: socialControls,
  resume: resumePrompt,
  command: commandEvent,
  composition: compose,
  library: libraryEvent,
  downloads: downloadsEvent,
  preferences,
  documents: documentsEvent,
  tile_menu: tileMenuEvent,
  tracks: tracksEvent,
  social: socialEvent,
  plugins: pluginsEvent,
  discovery: discoveryEvent,
  queue: queueEvent,
  startup: startupEvent,
  navigation: createRouter(),
  writes: createWrites(),
  updater: updateEvent,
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
