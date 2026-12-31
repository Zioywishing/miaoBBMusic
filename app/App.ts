import { RouteSheets } from './layouts/RouteSheets';
import { SessionBanner } from './layouts/SessionBanner';
import { placePrompt } from './layouts/Chrome';
import { NavigationBar } from './layouts/NavigationBar';
import { MiniPlayer } from './layouts/MiniPlayer';
import { GlobalMenu, type GlobalMenuState } from './layouts/GlobalMenu';
import { UpdateModal, type UpdateModalState } from './layouts/UpdateModal';
import { LegacyOverlayHost } from './layouts/LegacyOverlayHost';
import { pagination } from './composables/pagination';
import { Dialog } from './components/Dialog';
import { loginEvent } from './pages/Login/login';
import { sectionEvent } from './pages/Settings/sections';
import { createOwners } from './createOwners';
import { platformEvent } from './native/platform';
import { controlsEvent } from './features/playback/controls';
import { watchFromFacts, type WatchFacts } from './features/playback/watch';
import { drawerEvent } from './features/playback/drawer';
import { socialControls } from './features/community/controls';
import { tileMenuEvent } from './features/videoCard/menu';
import { resumePrompt } from './features/playback/resume';
import { keyboardEvent } from './features/commands/keyboard';
import { commandEvent } from './features/commands';
import { compose } from './router/pages';
import { MainLayout } from './layouts/MainLayout';
import { colors, fill, screen } from './theme/layout';
import { ensureTextFonts } from './native/fonts';
import { createAppInteractions } from './native/interactions';
import { markObservedLayoutsDirty, syncObservedLayouts } from './native/layoutMeasure';
import { nativeLayers } from './native/attachments';
import { takePort } from './native/tasks';
import { emitUiIntent } from './native/uiIntents';
import { Capabilities } from './services/reads';
import { discoveryEvent } from './pages/Search/requests';
import { feedPlan } from './features/videoFeed/query';
import { startupEvent } from './features/playback/startup';
import { createChromeStore } from './stores/chrome';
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
import {
  createShell,
  type LegacyOverlayPayload,
  type Shell,
  type ShellState,
} from './layouts/Shell';

const t = taffy();
const px = t.Dimension.length;
const pad = t.LengthPercentage.length;
const inset = t.LengthPercentageAuto.length;
const ignore = fixed({ hit: HitMode.IgnoreSubtree });
const pass = HitMode.PassThroughSelf;

function canvasFill(dark: boolean) {
  return [
    { op: 'shape', paint: { color: hexColor4f((dark ? colors.dark : colors.light).canvas) } },
  ] as const;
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
          (() => {
            ensureTextFonts();
            return LimText(scope, {
              text,
              fontSize: fixed(14),
              lineHeight: fixed(21),
              fontWeight: fixed(500),
              maxWidth: () => Math.max(1, Math.min(ui.width() - 60, 440)),
              maxLines: fixed(3),
              textAlign: fixed(TextAlign.Center),
              color: () => hexColor4f(ui.dark() ? '#0e0f12' : '#fff'),
            });
          })(),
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

function resolveDark(state: ShellState): boolean {
  const mode = state.settings?.themeMode ?? (state.settings?.followSystem ? 'system' : 'light');
  return mode === 'dark' || (mode === 'system' && state.systemDark);
}

function mount(viewport: number, root: NodeHandle, initial: ShellState, touch: boolean) {
  const ui = createShell(initial, touch);
  const interactions = createAppInteractions();
  const uninstallInteractions = interactions.installGlobal();
  const toast = Toast(ui);
  const chromeStore = createChromeStore(
    initial.chrome
      ? {
          width: initial.w,
          height: initial.h,
          dpr: initial.dpr,
          safeTop: initial.chrome.safeTop,
          safeRight: initial.safeRight ?? 0,
          safeBottom: initial.chrome.safeBottom,
          safeLeft: initial.safeLeft ?? 0,
          dark: resolveDark(initial),
          reduced: initial.reduced,
          gpu: initial.chrome.gpu,
          glassMode: initial.chrome.glassMode,
          route: initial.route,
          fromRoute: initial.chrome.fromRoute ?? null,
          fullscreen: initial.fullscreen,
          unread: initial.chrome.unread,
          pageScrollable: initial.chrome.pageScrollable,
          mini: initial.chrome.mini,
          nowMs: 0,
        }
      : undefined,
  );
  const menuState = signal<GlobalMenuState | null>(initial.menu ?? null);
  const updateModalState = signal<UpdateModalState | null>(initial.updateModal ?? null);
  const legacyOverlayState = signal<LegacyOverlayPayload | null>(initial.legacyOverlay ?? null);
  let currentNow = 0;

  let banner!: ReturnType<typeof SessionBanner>;
  let navigationBar!: ReturnType<typeof NavigationBar>;
  let miniPlayer!: ReturnType<typeof MiniPlayer>;
  let globalMenu!: ReturnType<typeof GlobalMenu>;
  let updateModal!: ReturnType<typeof UpdateModal>;
  let legacyOverlay!: ReturnType<typeof LegacyOverlayHost>;
  let dialog!: ReturnType<typeof Dialog>;
  let sheets!: ReturnType<typeof RouteSheets>;
  let content: NodeHandle;
  const layers = nativeLayers();
  let page!: ReturnType<typeof MainLayout>;

  function App(scope: Scope) {
    banner = SessionBanner(scope, ui, interactions.registry);
    navigationBar = NavigationBar(scope, {
      store: chromeStore,
      interactions: interactions.registry,
    });
    miniPlayer = MiniPlayer(scope, {
      store: chromeStore,
      interactions: interactions.registry,
      navMiniShiftSlot: navigationBar.miniShiftSlot,
    });
    sheets = RouteSheets(scope, {
      dark: ui.dark,
      interactions: interactions.registry,
    });
    legacyOverlay = LegacyOverlayHost(scope, {
      state: legacyOverlayState,
      width: ui.width,
      height: ui.height,
      dark: ui.dark,
      reduced: ui.reduced,
      interactions: interactions.registry,
      nowMs: () => currentNow,
    });
    globalMenu = GlobalMenu(scope, {
      state: menuState,
      width: ui.width,
      height: ui.height,
      dark: ui.dark,
      reduced: ui.reduced,
      interactions: interactions.registry,
      nowMs: () => currentNow,
    });
    const readNavState = () => ({
      ...navigationBar.inspect(),
      navActive: navigationBar.active(),
      miniActive: miniPlayer.active(),
    });
    interactions.setMenuKeyHandler((key) => globalMenu.handleKey(key));
    interactions.setNavInspectReader(readNavState);
    interactions.setPageScrollableHandler((scrollable) => {
      chromeStore.setPageScrollable(scrollable);
    });
    updateModal = UpdateModal(scope, {
      state: updateModalState,
      width: ui.width,
      height: ui.height,
      safeArea: chromeStore.safeInsets,
      dark: ui.dark,
      reduced: ui.reduced,
      interactions: interactions.registry,
      nowMs: () => currentNow,
    });
    dialog = Dialog(scope, {
      frame: ui.dialog,
      dark: ui.dark,
      reduced: ui.reduced,
      interactions: interactions.registry,
      nowMs: () => currentNow,
      onDismiss: () => emitUiIntent({ kind: 'run', command: 'ui.dismiss' }),
      labels: ['取消', '确定'],
      placeholder: '请输入',
    });
    page = MainLayout(scope, ui.dark, ui.reduced, selectors.pageBinding, interactions.registry);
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
        LimNode(
          {
            style: slotStyle,
            visual: () => ({
              hit,
              shape: shape(),
              clip: hidden() ? 'Children' : 'None',
              transform: translation.handle,
              layer: changingPage() || leaving ? { opacity: opacity.handle } : null,
            }),
            ...(leaving ? { attach: layers.attach('outgoing') } : {}),
          },
          leaving ? null : page.nodes,
        ),
      );
    }

    // Only the current page has live sections. Outgoing is a frozen picture.
    // Composite cover attaches inside `chrome` right beneath `navigationBar` so
    // the sliding dock stays live above cached cover transitions with zero snapshots.
    return [
      PageFrame(ui, (node) => {
        content = node;
      }),
      pageLayer(true),
      pageLayer(false),
      LimNode({ style: slotStyle, visual: fixed({ hit: pass }), attach: layers.attach('chrome') }),
      navigationBar.node,
      banner.node,
      Activity(ui),
      LimNode({
        style: slotStyle,
        visual: fixed({ hit: pass }),
        attach: layers.attach('underlay'),
      }),
      miniPlayer.node,
      sheets.node,
      LimNode({ style: slotStyle, visual: fixed({ hit: pass }), attach: layers.attach('overlay') }),
      legacyOverlay.node,
      globalMenu.node,
      updateModal.node,
      dialog.node,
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
    currentNow = now;
    // Only publish a new dialog identity in the engine owner phase. Command
    // delivery has no native engine lease and must never trigger a mount.
    const placement = placePrompt(
      state.prompt,
      state.w,
      state.coarse === true,
      selectors.dialogPresentation(),
    );
    if (placement.dialog) state.dialog = placement.dialog;
    else delete state.dialog;

    if (state.chrome) {
      chromeStore.sync({
        width: state.w,
        height: state.h,
        dpr: state.dpr,
        safeTop: state.chrome.safeTop,
        safeRight: state.safeRight ?? 0,
        safeBottom: state.chrome.safeBottom,
        safeLeft: state.safeLeft ?? 0,
        dark: resolveDark(state),
        reduced: state.reduced,
        gpu: state.chrome.gpu,
        glassMode: state.chrome.glassMode,
        route: state.route,
        fromRoute: state.chrome.fromRoute ?? null,
        fullscreen: state.fullscreen,
        unread: state.chrome.unread,
        pageScrollable: state.chrome.pageScrollable,
        mini: state.chrome.mini,
        nowMs: now,
      });
    }
    const nextMenu = state.menu ?? null;
    if (menuState() !== nextMenu) menuState(nextMenu);
    const nextUpdate = state.updateModal ?? null;
    if (updateModalState() !== nextUpdate) updateModalState(nextUpdate);
    const nextLegacy = state.legacyOverlay ?? null;
    if (legacyOverlayState() !== nextLegacy) legacyOverlayState(nextLegacy);

    sheets.present(
      state.w,
      state.h,
      !!state.coarse,
      state.sheets,
      state.sheetElapsedMs,
      state.viewerAnchored,
      state.reduced,
    );
    banner.present(state, selectors.expiration(), now);
    ui.update(state, now);

    // Step active TS animations without writing unused slots during cached cover ticks.
    if (state.chrome) {
      if (navigationBar.active()) navigationBar.sample(now);
      if (miniPlayer.active()) miniPlayer.sample(now);
    }
    if (!ui.compositeCover()) {
      if (banner.active()) banner.sample(now);
      if (globalMenu.active()) globalMenu.sample(now);
      if (updateModal.active()) updateModal.sample(now);
      if (dialog.active()) dialog.sample(now);
      if (legacyOverlay.active()) legacyOverlay.sample(now);
    }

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
      if (measuredFrame !== frame) markObservedLayoutsDirty();
      measuredFrame = frame;
    }
    if (!ui.compositeCover()) {
      syncObservedLayouts(viewport);
    }
    measuredToast = message;
    const anyAnimating =
      ui.animating() ||
      navigationBar.active() ||
      miniPlayer.active() ||
      banner.active() ||
      globalMenu.active() ||
      updateModal.active() ||
      dialog.active() ||
      legacyOverlay.active();

    return {
      body: page.foreground(),
      outgoing: layers.get('outgoing'),
      motion: ui.animation(),
      chrome: layers.get('chrome'),
      underlay: layers.get('underlay'),
      sheets: sheets.bindings(),
      sheetSlots: sheets.slots(),
      overlay: layers.get('overlay'),
      legacyOverlay: legacyOverlay.nodeHandle(),
      dialog: dialog.current(),
      editor: placement.editor,
      rect,
      dark: ui.dark(),
      view: ui.view(),
      animating: anyAnimating,
      navInspect: navigationBar.inspect(),
      navActive: navigationBar.active(),
      navShiftSlot: navigationBar.navShiftSlot,
      miniShiftSlot: navigationBar.miniShiftSlot,
      miniMatrixSlot: miniPlayer.miniMatrixSlot,
      miniVisible: miniPlayer.visible(),
      menuActive: globalMenu.active(),
      menuClosing: globalMenu.isClosing(),
      updateActive: updateModal.active(),
      updateClosing: updateModal.isClosing(),
      dialogActive: dialog.active(),
      dialogClosing: dialog.isClosing(),
      legacyOverlayActive: legacyOverlay.active(),
      legacyOverlayClosing: legacyOverlay.isClosing(),
    };
  }
  return {
    root,
    update,
    present(input: Parameters<ReturnType<typeof MainLayout>['present']>[0]) {
      const result = page.present(input);
      syncObservedLayouts(viewport, true);
      return result;
    },
    viewportChanged: ui.viewportChanged,
    unmount() {
      app.unmount();
      uninstallInteractions();
    },
  };
}

let app: ReturnType<typeof mount> | undefined;
const { selectors, ...owners } = createOwners(new Capabilities(takePort()));
export const bridge = {
  ...owners,
  keyboard: keyboardEvent,
  platform: platformEvent,
  controls: controlsEvent,
  watch: (facts: WatchFacts) => watchFromFacts(facts, selectors.reading()),
  drawer: drawerEvent,
  social_controls: socialControls,
  resume: resumePrompt,
  command: commandEvent,
  composition(state: ShellState) {
    const binding = selectors.pageBinding();
    binding?.receive?.(state.snapshot);
    return compose({ ...state, ...binding?.project(), queueVisible: selectors.queueVisible });
  },
  present(input: Parameters<ReturnType<typeof MainLayout>['present']>[0] & { video?: WatchFacts }) {
    if (!app) throw new Error('Missing application mount');
    const { video, ...address } = input;
    const model = video && selectors.presentation();
    const summary = video && selectors.queue();
    const media =
      video &&
      watchFromFacts(
        {
          ...video,
          selected: model?.selected ?? video.selected,
          expanded: model?.expanded ?? video.expanded,
          description: model?.description ?? video.description,
          summaryClosed: model?.summaryClosed ?? video.summaryClosed,
          queue: {
            ...video.queue,
            ...summary,
            selected: model?.queue ?? video.queue.selected,
            editing: model?.editing ?? video.queue.editing,
          },
        },
        selectors.reading(),
      );
    const reading = media && {
      active: media.active,
      loaded: !media.loading,
      failed: media.error !== null,
      tabs: media.tabs.length > 0,
      thread: media.discussion.thread,
      compose: media.discussion.compose,
    };
    const unreadCounts = address.route === 'messages' ? selectors.unread() : null;
    const unsupportedNotice = address.route === 'messages' && selectors.notice() === 'unsupported';
    const prefValues = address.route === 'settings' ? selectors.preferenceValues() : undefined;
    let snapshot = address.snapshot;
    if (snapshot) {
      if (address.route === 'messages' && snapshot.messagesData) {
        const prev = snapshot.messagesData;
        const nextCounts = unreadCounts
          ? {
              reply: unreadCounts.reply ?? prev.counts.reply,
              at: unreadCounts.at ?? prev.counts.at,
              like: unreadCounts.like ?? prev.counts.like,
              system: unreadCounts.system ?? prev.counts.system,
            }
          : prev.counts;
        snapshot = {
          ...snapshot,
          messagesData: {
            ...prev,
            counts: nextCounts,
            unsupportedNotice: prev.unsupportedNotice || unsupportedNotice,
          },
        };
      } else if (address.route === 'settings' && snapshot.settingsData && prefValues) {
        const merged: Record<string, string | number | boolean | null> = {
          ...snapshot.settingsData.values,
        };
        for (const [k, v] of Object.entries(prefValues)) {
          if (
            typeof v === 'string' ||
            typeof v === 'number' ||
            typeof v === 'boolean' ||
            v === null
          ) {
            merged[k] = v;
          }
        }
        if (address.forceDark) merged.themeMode = 'dark';
        snapshot = {
          ...snapshot,
          settingsData: {
            ...snapshot.settingsData,
            values: merged,
          },
        };
      } else if (address.route === 'downloads' && snapshot.downloadsData) {
        const queueVisible = selectors.queueVisible();
        if (snapshot.downloadsData.queueVisible !== queueVisible) {
          snapshot = {
            ...snapshot,
            downloadsData: {
              ...snapshot.downloadsData,
              queueVisible,
            },
          };
        }
      } else if (address.route === 'favorites' && snapshot.favoritesData) {
        const queueVisible = selectors.queueVisible();
        if (snapshot.favoritesData.queueVisible !== queueVisible) {
          snapshot = {
            ...snapshot,
            favoritesData: {
              ...snapshot.favoritesData,
              queueVisible,
            },
          };
        }
      } else if (address.route === 'later' && snapshot.watchLaterData) {
        const queueVisible = selectors.queueVisible();
        if (snapshot.watchLaterData.queueVisible !== queueVisible) {
          snapshot = {
            ...snapshot,
            watchLaterData: {
              ...snapshot.watchLaterData,
              queueVisible,
            },
          };
        }
      } else if (address.route === 'search' && snapshot.searchData) {
        const prev = snapshot.searchData;
        const suggestVisible = selectors.suggestVisible(Number(address.generation));
        const openOverride = selectors.searchOpen();
        const nextShowSuggestions = prev.showSuggestions && suggestVisible;
        const nextFiltersOpen =
          openOverride !== undefined
            ? openOverride && prev.filterRows.length > 0
            : prev.filtersOpen;
        if (nextShowSuggestions !== prev.showSuggestions || nextFiltersOpen !== prev.filtersOpen) {
          snapshot = {
            ...snapshot,
            searchData: {
              ...prev,
              showSuggestions: nextShowSuggestions,
              filtersOpen: nextFiltersOpen,
            },
          };
        }
      }
    }
    const page = app.present({
      ...address,
      ...(snapshot !== undefined ? { snapshot } : {}),
      reading,
      inbox:
        address.route === 'messages'
          ? { counts: unreadCounts, unsupported: unsupportedNotice }
          : undefined,
      searchOpen: selectors.searchOpen(),
      queueVisible: selectors.queueVisible,
      preferenceValues: prefValues,
    });
    return { ...page, media };
  },
  login: loginEvent,
  preference_page: sectionEvent,
  pagination,
  tile_menu: tileMenuEvent,
  discovery: discoveryEvent,
  feed: feedPlan,
  startup: startupEvent,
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
