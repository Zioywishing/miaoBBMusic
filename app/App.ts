import { RouteSheets } from './layouts/RouteSheets';
import { ActivityBar } from './layouts/ActivityBar';
import { ToastLayer } from './layouts/ToastLayer';
import { SessionBanner } from './layouts/SessionBanner';
import { placePrompt } from './layouts/Chrome';
import { NavigationBar } from './layouts/NavigationBar';
import { MiniPlayer } from './layouts/MiniPlayer';
import { GlobalMenu, type GlobalMenuState } from './layouts/GlobalMenu';
import { UpdateModal, type UpdateModalState } from './layouts/UpdateModal';
import { LegacyOverlayHost } from './layouts/LegacyOverlayHost';
import { TsOverlayHost } from './layouts/TsOverlayHost';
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
import { setFeedMenuAuthenticated, syncFeedCardMenuFacts } from './features/videoCard/feedMenu';
import { resumePrompt } from './features/playback/resume';
import { keyboardEvent } from './features/commands/keyboard';
import { commandEvent } from './features/commands';
import { compose, nativePageComposition, resolveNativeRoute } from './router/pages';
import { MainLayout } from './layouts/MainLayout';
import { colors, fill, screen } from './theme/layout';
import { createAppInteractions } from './native/interactions';
import { markObservedLayoutsDirty, syncObservedLayouts } from './native/layoutMeasure';
import { nativeLayers } from './native/attachments';
import { takePort } from './native/tasks';
import { emitUiIntent } from './native/uiIntents';
import { Capabilities } from './services/reads';
import { discoveryEvent } from './pages/Search/requests';
import { feedPlan } from './features/videoFeed/query';
import { startupEvent } from './features/playback/startup';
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
  createSlot,
  fixed,
  flushAll,
  LimNode,
  mountLimApp,
  signal,
  untrack,
  type Scope,
} from '@lim/signals-runtime';
import {
  createShell,
  type LegacyOverlayPayload,
  type Shell,
  type ShellState,
} from './layouts/Shell';

const t = taffy();
const px = t.Dimension.length;
const pad = t.LengthPercentage.length;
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

function resolveDark(state: ShellState): boolean {
  const mode = state.settings?.themeMode ?? (state.settings?.followSystem ? 'system' : 'light');
  return mode === 'dark' || (mode === 'system' && state.systemDark);
}

function mount(viewport: number, root: NodeHandle, initial: ShellState, touch: boolean) {
  const ui = createShell(initial, touch);
  const interactions = createAppInteractions();
  const uninstallInteractions = interactions.installGlobal();
  const chromeStore = selectors.stores.chrome;
  if (initial.chrome) {
    chromeStore.sync({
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
    });
  }
  const menuState = signal<GlobalMenuState | null>(initial.menu ?? null);
  const updateModalState = signal<UpdateModalState | null>(initial.updateModal ?? null);
  const legacyOverlayState = signal<LegacyOverlayPayload | null>(initial.legacyOverlay ?? null);

  let banner!: ReturnType<typeof SessionBanner>;
  let activityBar!: ReturnType<typeof ActivityBar>;
  let toastLayer!: ReturnType<typeof ToastLayer>;
  let navigationBar!: ReturnType<typeof NavigationBar>;
  let miniPlayer!: ReturnType<typeof MiniPlayer>;
  let globalMenu!: ReturnType<typeof GlobalMenu>;
  let updateModal!: ReturnType<typeof UpdateModal>;
  let legacyOverlay!: ReturnType<typeof LegacyOverlayHost>;
  let dialog!: ReturnType<typeof Dialog>;
  let tsOverlay!: ReturnType<typeof TsOverlayHost>;
  let sheets!: ReturnType<typeof RouteSheets>;
  let incomingFrameOpacitySlot!: ReturnType<typeof createSlot<typeof SlotKind.Scalar>>;
  let incomingOpacitySlot!: ReturnType<typeof createSlot<typeof SlotKind.Scalar>>;
  let incomingTranslationSlot!: ReturnType<typeof createSlot<typeof SlotKind.Matrix>>;
  let outgoingFrameOpacitySlot!: ReturnType<typeof createSlot<typeof SlotKind.Scalar>>;
  let outgoingOpacitySlot!: ReturnType<typeof createSlot<typeof SlotKind.Scalar>>;
  let outgoingTranslationSlot!: ReturnType<typeof createSlot<typeof SlotKind.Matrix>>;
  let content: NodeHandle;
  const layers = nativeLayers();
  let page!: ReturnType<typeof MainLayout>;

  let pageTransitionSlotsDirty = false;
  function syncPageTransitionSlots(force = false): void {
    const m = untrack(ui.animation);
    const composite = untrack(ui.compositeCover);
    const changing =
      !composite && (m.kind === 'page' || m.kind === 'cover-in' || m.kind === 'cover-out');
    if (!force && !changing && !pageTransitionSlotsDirty) {
      return;
    }
    incomingFrameOpacitySlot.set(changing && !m.back ? m.incomingFrameAlpha : 1);
    incomingOpacitySlot.set(changing ? m.incomingAlpha : 1);
    incomingTranslationSlot.set(skia().Matrix.translate(changing ? m.incomingDx : 0, 0));
    outgoingFrameOpacitySlot.set(changing && m.back ? m.outgoingFrameAlpha : 1);
    outgoingOpacitySlot.set(changing ? m.outgoingAlpha : 0);
    outgoingTranslationSlot.set(skia().Matrix.translate(changing ? m.outgoingDx : 0, 0));
    pageTransitionSlotsDirty = changing;
  }

  function App(scope: Scope) {
    banner = SessionBanner(scope, ui, interactions.registry);
    activityBar = ActivityBar(scope, {
      loading: ui.loading,
      width: ui.width,
      top: ui.top,
      dark: ui.dark,
      reduced: ui.reduced,
    });
    toastLayer = ToastLayer(scope, {
      text: ui.toast,
      width: ui.width,
      bottom: ui.bottom,
      dark: ui.dark,
      reduced: ui.reduced,
    });
    incomingFrameOpacitySlot = createSlot(scope, SlotKind.Scalar, 1);
    incomingOpacitySlot = createSlot(scope, SlotKind.Scalar, 1);
    incomingTranslationSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
    outgoingFrameOpacitySlot = createSlot(scope, SlotKind.Scalar, 1);
    outgoingOpacitySlot = createSlot(scope, SlotKind.Scalar, 0);
    outgoingTranslationSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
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
      reduced: ui.reduced,
      safeArea: chromeStore.safeInsets,
      interactions: interactions.registry,
      stores: selectors.stores,
    });
    legacyOverlay = LegacyOverlayHost(scope, {
      state: legacyOverlayState,
      width: ui.width,
      height: ui.height,
      dark: ui.dark,
      reduced: ui.reduced,
      interactions: interactions.registry,
    });
    globalMenu = GlobalMenu(scope, {
      state: menuState,
      width: ui.width,
      height: ui.height,
      dark: ui.dark,
      reduced: ui.reduced,
      interactions: interactions.registry,
    });
    updateModal = UpdateModal(scope, {
      state: updateModalState,
      width: ui.width,
      height: ui.height,
      safeArea: chromeStore.safeInsets,
      dark: ui.dark,
      reduced: ui.reduced,
      interactions: interactions.registry,
    });
    dialog = Dialog(scope, {
      frame: ui.dialog,
      dark: ui.dark,
      reduced: ui.reduced,
      interactions: interactions.registry,
      onDismiss: () => emitUiIntent({ kind: 'run', command: 'ui.dismiss' }),
      labels: ['取消', '确定'],
      placeholder: '请输入',
    });
    tsOverlay = TsOverlayHost(scope, {
      store: selectors.stores.overlay,
      width: ui.width,
      height: ui.height,
      imeHeight: ui.imeHeight,
      lastImeHeight: ui.lastImeHeight,
      safeArea: computed(() => {
        const [top, right, bottom, left] = chromeStore.safeInsets();
        return { top, right, bottom, left };
      }),
      coarse: ui.coarse,
      dark: ui.dark,
      reduced: ui.reduced,
      interactions: interactions.registry,
    });
    const readNavState = () => ({
      ...navigationBar.inspect(),
      navActive: navigationBar.active(),
      miniActive: miniPlayer.active(),
    });
    const readShellMotionState = () => ({
      navInspect: navigationBar.inspect(),
      navActive: navigationBar.active(),
      miniVisible: miniPlayer.visible(),
      menuActive: globalMenu.active(),
      menuClosing: globalMenu.isClosing(),
      updateActive: updateModal.active(),
      updateClosing: updateModal.isClosing(),
      dialogActive: dialog.active(),
      dialogClosing: dialog.isClosing(),
      legacyOverlayActive: legacyOverlay.active(),
      legacyOverlayClosing: legacyOverlay.isClosing(),
      tsOverlayOpen: tsOverlay.isOpen(),
      tsOverlayKind: tsOverlay.activeKind(),
      tsOverlayActive: tsOverlay.active(),
      tsOverlayClosing: tsOverlay.isClosing(),
    });
    interactions.setMenuKeyHandler((key) => tsOverlay.handleKey(key) || globalMenu.handleKey(key));
    interactions.setTsOverlayControl({
      readRoot: () => tsOverlay.modalRoot(),
      dismiss: (immediate) => {
        selectors.syncUiStores();
        return tsOverlay.dismiss(immediate);
      },
      submit: () => tsOverlay.submit(),
    });
    interactions.setNavInspectReader(readNavState);
    interactions.setShellMotionReader(readShellMotionState);
    interactions.setPageScrollableHandler((scrollable) => {
      chromeStore.setPageScrollable(scrollable);
    });
    interactions.setClearTransitionMaskHandler(() => {
      ui.clearTransition();
      syncPageTransitionSlots(true);
    });
    page = MainLayout(
      scope,
      ui.dark,
      ui.reduced,
      selectors.pageBinding,
      interactions.registry,
      selectors.stores,
    );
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
      // Native Rust `TransitionPlayback::apply_slots()` writes these slots directly
      // during intermediate frames with zero JS re-entry; JS only seeds `t = 0` and settled state.
      const frameOpacity = leaving ? outgoingFrameOpacitySlot : incomingFrameOpacitySlot;
      const opacity = leaving ? outgoingOpacitySlot : incomingOpacitySlot;
      const translation = leaving ? outgoingTranslationSlot : incomingTranslationSlot;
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
      activityBar.node,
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
      tsOverlay.node,
      toastLayer.node,
    ];
  }

  engine().setStyle(root, { size: fill });
  selectors.setUiMounted(true);
  const app = mountLimApp(App, { viewport, root });
  flushAll();
  let measuredFrame: ReturnType<typeof ui.frame> | undefined;
  let rect: LayoutRect;

  function update(state: ShellState, now: number) {
    selectors.syncUiStores();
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
    syncPageTransitionSlots();

    // withSpatial synchronizes dirty Taffy layout. Read once after the signal
    // batch, before the host repopulates its native children for this frame.
    const frame = ui.frame();
    if (measuredFrame !== frame) {
      // PageFrame starts at (0, 0). Its child's local box also preserves
      // the non-empty axis when a window is temporarily shorter than chrome.
      rect = engine().withSpatial(viewport, () => engine().layout(content));
      markObservedLayoutsDirty();
      measuredFrame = frame;
    }
    if (!ui.compositeCover()) {
      syncObservedLayouts(viewport);
    }

    // All shell/overlay/transition animations run purely in Rust (`lim-motion` or
    // `TransitionPlayback`), so per-frame JS re-entry is strictly disabled.
    const shellAnimating = false;

    return {
      body: page.foreground(),
      outgoing: layers.get('outgoing'),
      motion: ui.animation(),
      transitionDirection: ui.transitionDirection(),
      transitionClipTop: ui.transitionClipTop(),
      pageTransitionSlots: {
        incomingFrameOpacity: incomingFrameOpacitySlot.handle,
        incomingOpacity: incomingOpacitySlot.handle,
        incomingTranslation: incomingTranslationSlot.handle,
        outgoingFrameOpacity: outgoingFrameOpacitySlot.handle,
        outgoingOpacity: outgoingOpacitySlot.handle,
        outgoingTranslation: outgoingTranslationSlot.handle,
      },
      chrome: layers.get('chrome'),
      underlay: layers.get('underlay'),
      sheetSlots: sheets.slots(),
      sheetMotionMeta: sheets.sheetMotionMeta(),
      overlay: layers.get('overlay'),
      legacyOverlay: legacyOverlay.nodeHandle(),
      dialog: dialog.current(),
      editor: placement.editor,
      rect,
      dark: ui.dark(),
      view: ui.view(),
      animating: shellAnimating,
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
      tsOverlayOpen: tsOverlay.isOpen(),
      tsOverlayKind: tsOverlay.activeKind(),
      tsOverlayActive: tsOverlay.active(),
      tsOverlayClosing: tsOverlay.isClosing(),
      tsOverlayRoot: tsOverlay.modalRoot(),
      toastActive: toastLayer.active(),
      toastClosing: toastLayer.isClosing(),
      activityActive: activityBar.active(),
    };
  }
  return {
    root,
    update,
    present(input: Parameters<ReturnType<typeof MainLayout>['present']>[0]) {
      selectors.syncUiStores();
      const result = page.present(input);
      syncObservedLayouts(viewport, true);
      return result;
    },
    viewportChanged: ui.viewportChanged,
    unmount() {
      app.unmount();
      selectors.setUiMounted(false);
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
    const native = resolveNativeRoute(state);
    if (native !== null) {
      return nativePageComposition(native, state);
    }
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
    if (address.snapshot?.authenticated !== undefined) {
      setFeedMenuAuthenticated(address.snapshot.authenticated === true);
    }
    syncFeedCardMenuFacts(address.snapshot?.tileMenuFacts);
    const page = app.present({
      ...address,
      reading,
      queueVisible: selectors.queueVisible,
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
