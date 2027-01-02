import { hasCoverTexture } from './domain/coverMotion';
import { bindGlassFallback } from './domain/glass';
import { FocusRing } from './layouts/FocusRing';
import { RouteSheets } from './layouts/RouteSheets';
import { ActivityBar } from './layouts/ActivityBar';
import { ActionBanner } from './layouts/ActionBanner';
import { ToastLayer } from './layouts/ToastLayer';
import { SessionBanner } from './layouts/SessionBanner';
import { NavigationBar } from './layouts/NavigationBar';
import { CoverTransitionOverlay } from './layouts/CoverTransitionOverlay';
import { SearchTransitionOverlay } from './layouts/SearchTransitionOverlay';
import { MiniPlayer } from './layouts/MiniPlayer';
import { UpdateModal, type UpdateModalState } from './layouts/UpdateModal';
import { TsOverlayHost } from './layouts/TsOverlayHost';
import { PlayerDrawerHost } from './features/drawer/PlayerDrawerHost';
import {
  eraseActiveCommentComposerEmote,
  insertActiveCommentComposerEmote,
  openCommentComposer,
} from './features/discussion/CommentComposer';
import { pagination } from './composables/pagination';
import { loginEvent } from './pages/Login/login';
import { sectionEvent } from './pages/Settings/sections';
import { createOwners } from './createOwners';
import { platformEvent } from './native/platform';
import { setFeedMenuAuthenticated, syncFeedCardMenuFacts } from './features/videoCard/feedMenu';
import { keyboardEvent } from './features/commands/keyboard';
import { commandEvent } from './features/commands';
import { MainLayout } from './layouts/MainLayout';
import { colors, fill, screen } from './theme/layout';
import { resolvePalette } from './theme/tokens';
import { createAppInteractions } from './native/interactions';
import { getDrawerScrollId } from './native/scroll';
import { markObservedLayoutsDirty, syncObservedLayouts } from './native/layoutMeasure';
import { bumpMediaImageStatusRevision, hostMediaImage } from './native/mediaImage';
import { nativeLayers } from './native/attachments';
import { takePort } from './native/tasks';
import { emitUiIntent } from './native/uiIntents';
import { Capabilities } from './services/reads';
import { discoveryEvent } from './pages/Search/requests';
import { feedPlan } from './features/videoFeed/query';
import { startupEvent } from './features/playback/startup';
import type { ActionBannerProjection } from './contracts/player';
import { initializeTransitionInputs, transitionInputs } from './native/transition';
import { fireDeadline, clearDeadlines } from './native/deadline';
import {
  engine,
  hexColor4f,
  HitMode,
  skia,
  SlotKind,
  taffy,
  type LayoutRect,
  type NodeHandle,
  type SlotHandle,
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
  type Accessor,
  type Scope,
} from '@lim/signals-runtime';
import { createShell, type Shell, type ShellState } from './layouts/Shell';

const t = taffy();
const px = t.Dimension.length;
const pad = t.LengthPercentage.length;
const pass = HitMode.PassThroughSelf;

function canvasFill(dark: boolean) {
  return [
    { op: 'shape', paint: { color: hexColor4f((dark ? colors.dark : colors.light).canvas) } },
  ] as const;
}

function PageFrame(
  ui: Shell,
  capture: (node: NodeHandle) => void,
  backdropHideSlot: SlotHandle<'matrix'>,
) {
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
        transform: backdropHideSlot,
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
  const updateModalState = signal<UpdateModalState | null>(initial.updateModal ?? null);
  const actionBannerState = signal<ActionBannerProjection | null>(initial.actionBanner ?? null);
  let lastRetryConfirmSeq = 0;
  let lastPendingInputSeq = 0;
  let lastMediaImageStatusRev: number | null = null;

  function syncMediaImageStatusRevision(): void {
    const media = hostMediaImage() as
      | (NonNullable<ReturnType<typeof hostMediaImage>> & {
          readonly statusRevision?: (() => number) | undefined;
        })
      | null;
    if (media === null) return;
    if (typeof media.statusRevision === 'function') {
      const nextRev = media.statusRevision();
      if (nextRev !== lastMediaImageStatusRev) {
        lastMediaImageStatusRev = nextRev;
        bumpMediaImageStatusRevision();
      }
      return;
    }
    if (typeof media.status === 'function') {
      bumpMediaImageStatusRevision();
    }
  }

  let focus!: ReturnType<typeof FocusRing>;
  let banner!: ReturnType<typeof SessionBanner>;
  let activityBar!: ReturnType<typeof ActivityBar>;
  let toastLayer!: ReturnType<typeof ToastLayer>;
  let actionBanner!: ReturnType<typeof ActionBanner>;
  let navigationBar!: ReturnType<typeof NavigationBar>;
  let coverOverlay!: ReturnType<typeof CoverTransitionOverlay>;
  let searchTransitionOverlay!: ReturnType<typeof SearchTransitionOverlay>;
  let miniPlayer!: ReturnType<typeof MiniPlayer>;
  let updateModal!: ReturnType<typeof UpdateModal>;
  let tsOverlay!: ReturnType<typeof TsOverlayHost>;
  let sheets!: ReturnType<typeof RouteSheets>;
  let drawerMounted = false;
  let pendingToast: string | null = null;
  let captureHideSlot!: ReturnType<typeof createSlot<typeof SlotKind.Matrix>>;
  let pageBackdropHideSlot!: ReturnType<typeof createSlot<typeof SlotKind.Matrix>>;
  let transitions!: ReturnType<typeof ui.bindTransitions>;
  let updateTiming!: ReturnType<typeof initializeTransitionInputs>;
  let content: NodeHandle;
  const layers = nativeLayers();
  let page!: ReturnType<typeof MainLayout>;

  function drainPendingToast(): string | null {
    const consumed = chromeStore.consumeGlassFallbackNotice();
    if (consumed !== null) {
      pendingToast = consumed;
    }
    const out = pendingToast;
    pendingToast = null;
    return out;
  }

  function App(scope: Scope) {
    bindGlassFallback(scope, chromeStore);
    updateTiming = initializeTransitionInputs(scope);
    updateTiming(initial);
    const paletteAcc = computed(() => resolvePalette(ui.dark()));
    const unsubGlassNotice = chromeStore.onGlassFallbackNotice((notice) => {
      pendingToast = notice;
      chromeStore.dismissGlassFallbackNotice();
    });
    scope.onCleanup(() => {
      unsubGlassNotice();
      pendingToast = null;
    });
    captureHideSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
    pageBackdropHideSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
    focus = FocusRing(scope, ui.dark, ui.reduced);
    banner = SessionBanner(scope, ui, interactions.registry);
    activityBar = ActivityBar(scope, {
      loading: ui.loading,
      width: ui.width,
      top: ui.top,
      dark: ui.dark,
      reduced: ui.reduced,
    });
    toastLayer = ToastLayer(scope, {
      text: () => {
        const shellToast = ui.toast();
        if (shellToast) return shellToast;
        const fallback = chromeStore.glassFallbackNotice();
        return fallback ?? false;
      },
      width: ui.width,
      bottom: ui.bottom,
      dark: ui.dark,
      reduced: ui.reduced,
    });
    actionBanner = ActionBanner(scope, {
      banner: actionBannerState,
      width: ui.width,
      bottom: ui.bottom,
      dark: ui.dark,
      reduced: ui.reduced,
      interactions: interactions.registry,
    });
    coverOverlay = CoverTransitionOverlay(scope, {
      placeholder: computed(() => {
        const t = ui.state().transition;
        return t && (t.kind === 'cover-in' || t.kind === 'cover-out') && !hasCoverTexture(t)
          ? (ui.dark() ? colors.dark : colors.light).canvas
          : null;
      }),
      stageTexture: computed(() => {
        const t = ui.state().transition;
        return (
          !!t?.startImageSize &&
          (t.resume?.liveHandedOff === true || (t.kind === 'cover-in' && !!t.toLive))
        );
      }),
      width: ui.width,
      height: ui.height,
      palette: paletteAcc,
    });
    transitions = ui.bindTransitions(scope, transitionInputs(), coverOverlay.slots);
    navigationBar = NavigationBar(scope, {
      searchStore: selectors.stores.search,
      store: chromeStore,
      interactions: interactions.registry,
    });
    searchTransitionOverlay = SearchTransitionOverlay(scope, {
      store: chromeStore,
      navSearchHideSlot: navigationBar.searchShiftSlot,
      interactions: interactions.registry,
      searchStore: selectors.stores.search,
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
    updateModal = UpdateModal(scope, {
      state: updateModalState,
      width: ui.width,
      height: ui.height,
      safeArea: chromeStore.safeInsets,
      dark: ui.dark,
      reduced: ui.reduced,
      interactions: interactions.registry,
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
    const drawerProps: Parameters<typeof PlayerDrawerHost>[1] & {
      readonly safeArea?: Accessor<readonly [number, number, number, number]> | undefined;
    } = {
      drawer: selectors.stores.drawer,
      controls: selectors.stores.playerControls,
      downloads: selectors.stores.downloads,
      overlay: selectors.stores.overlay,
      viewportWidth: ui.width,
      viewportHeight: ui.height,
      safeArea: chromeStore.safeInsets,
      dark: ui.dark,
      reduced: ui.reduced,
      interactions: interactions.registry,
      zIndex: 86,
    };
    const drawerNode = PlayerDrawerHost(scope, drawerProps);
    drawerMounted = true;
    const readNavState = () => ({
      ...navigationBar.inspect(),
      navActive: navigationBar.active(),
      miniActive: miniPlayer.active(),
    });
    const readSearchOverlayState = () => {
      const returning = searchTransitionOverlay.active();
      const onSearch = untrack(ui.view) === 'search';
      return {
        open: onSearch || returning,
        active: searchTransitionOverlay.flying(),
        closing: returning,
      };
    };
    const readShellMotionState = () => {
      const drawerProj = drawerMounted ? untrack(selectors.stores.drawer.projection) : null;
      const searchOverlay = readSearchOverlayState();
      return {
        navInspect: navigationBar.inspect(),
        navActive: navigationBar.active(),
        miniVisible: miniPlayer.visible(),
        updateActive: updateModal.active(),
        updateClosing: updateModal.isClosing(),
        tsOverlayOpen: tsOverlay.isOpen(),
        tsOverlayKind: tsOverlay.activeKind(),
        tsOverlayActive: tsOverlay.active(),
        tsOverlayClosing: tsOverlay.isClosing(),
        drawerOpen: drawerProj?.open === true,
        drawerSplit: drawerProj?.open === true && drawerProj.split === true,
        drawerScrollId: getDrawerScrollId(),
        toastActive: toastLayer.active(),
        toastClosing: toastLayer.isClosing(),
        searchOpen: searchOverlay.open,
        searchActive: searchOverlay.active,
        searchClosing: searchOverlay.closing,
      };
    };
    interactions.setMenuKeyHandler((key) => tsOverlay.handleKey(key));
    interactions.setTsOverlayControl({
      readRoot: () => tsOverlay.modalRoot(),
      dismiss: (immediate) => {
        selectors.syncUiStores();
        return tsOverlay.dismiss(immediate);
      },
      submit: () => tsOverlay.submit(),
      openPalette: (facts) => {
        selectors.stores.overlay.openPalette(facts);
      },
      openHelp: () => {
        selectors.stores.overlay.openHelp();
      },
      openCommentComposerFixture: (name, payload) => {
        const rootId =
          typeof payload.root === 'number' || typeof payload.root === 'string'
            ? String(payload.root)
            : undefined;
        const parentId =
          typeof payload.parent === 'number' || typeof payload.parent === 'string'
            ? String(payload.parent)
            : undefined;
        const targetKey = `fixture:${payload.aid ?? 0}:${rootId ?? '0'}:${parentId ?? '0'}`;
        openCommentComposer({
          overlay: selectors.stores.overlay,
          store: selectors.stores.discussion,
          target: {
            targetKey,
            rootRpid: rootId,
            parentRpid: parentId,
            replyToName: name,
          },
          palette: paletteAcc,
          reduced: ui.reduced,
          coarse: ui.coarse,
          interactions: interactions.registry,
        });
        return true;
      },
      insertComposerEmote: (text) =>
        insertActiveCommentComposerEmote(selectors.stores.overlay, text),
      eraseComposerEmote: () => eraseActiveCommentComposerEmote(selectors.stores.overlay),
    });
    interactions.setNavInspectReader(readNavState);
    interactions.setShellMotionReader(readShellMotionState);
    interactions.setSearchOverlayReader(readSearchOverlayState);
    interactions.setPageScrollableHandler((scrollable) => {
      chromeStore.setPageScrollable(scrollable);
    });
    interactions.setClearTransitionMaskHandler(() => {
      ui.clearTransition();
    });
    interactions.setCoverOverlayHandler((keys, fallbackSize) => {
      if (keys === null) {
        coverOverlay.setPayload(null);
        return false;
      }
      const found = coverOverlay.setPayloadFromRegistry(keys, fallbackSize ?? undefined);
      // Resolve the newly mounted badge widths before the first motion sample.
      flushAll();
      syncObservedLayouts(viewport, true);
      return found;
    });
    page = MainLayout(
      scope,
      ui.dark,
      ui.reduced,
      interactions.registry,
      selectors.stores,
      coverOverlay.slots.readingAlphaSlot,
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
      const foreground = computed(() => changingPage() && ui.animation().back === leaving);
      const slots = transitions.pageTransitionSlots;
      const frameOpacity = leaving ? slots.outgoingFrameOpacity : slots.incomingFrameOpacity;
      const opacity = leaving ? slots.outgoingOpacity : slots.incomingOpacity;
      const translation = leaving ? slots.outgoingTranslation : slots.incomingTranslation;
      return LimNode(
        {
          style: slotStyle,
          visual: () =>
            foreground()
              ? {
                  hit,
                  zIndex: -1,
                  underlay: canvasFill(ui.dark()),
                  layer: { opacity: frameOpacity },
                }
              : { hit, zIndex: -2 },
        },
        LimNode(
          {
            style: slotStyle,
            visual: () => ({
              hit,
              transform: translation,
              layer: changingPage() || leaving ? { opacity: opacity } : null,
            }),
            ...(leaving ? { attach: layers.attach('outgoing') } : {}),
          },
          leaving ? null : page.nodes,
        ),
      );
    }

    return [
      PageFrame(
        ui,
        (node) => {
          content = node;
        },
        pageBackdropHideSlot.handle,
      ),
      pageLayer(true),
      pageLayer(false),
      LimNode({ style: slotStyle, visual: fixed({ hit: pass }), attach: layers.attach('chrome') }),
      LimNode(
        {
          style: slotStyle,
          visual: fixed({ hit: pass, transform: captureHideSlot.handle }),
        },
        coverOverlay.node,
        searchTransitionOverlay.node,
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
        LimNode({
          style: slotStyle,
          visual: fixed({ hit: pass }),
          attach: layers.attach('overlay'),
        }),
        drawerNode,
        updateModal.node,
        tsOverlay.node,
        actionBanner.node,
        toastLayer.node,
        focus.node,
      ),
    ];
  }

  engine().setStyle(root, { size: fill });
  selectors.setUiMounted(true);
  const app = mountLimApp(App, { viewport, root });
  flushAll();
  let measuredFrame: ReturnType<typeof ui.frame> | undefined;
  let rect: LayoutRect;

  function update(
    state: ShellState & { searchCommitted?: boolean; surfaceCovered?: boolean },
    now: number,
  ) {
    selectors.stores.playerControls.setStageDetached(false);
    selectors.stores.playerControls.setSurfaceCovered(
      state.surfaceCovered ?? state.transition?.kind === 'cover-in',
    );
    if (state.searchCommitted) selectors.stores.search.flight.settleCommitted();
    selectors.stores.search.syncRoute(
      state.route,
      state.reduced,
      state.params?.searchResults === true,
    );
    selectors.syncUiStores();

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
    const nextUpdate = state.updateModal ?? null;
    if (updateModalState() !== nextUpdate) updateModalState(nextUpdate);

    const nextBanner = state.actionBanner ?? null;
    if (actionBannerState() !== nextBanner) actionBannerState(nextBanner);

    if (state.drawerData !== undefined) {
      selectors.stores.drawer.sync(state.drawerData ?? null);
    }

    if (state.drawerDownloadsData != null) {
      selectors.stores.downloads.sync(state.drawerDownloadsData);
    }

    const retry = state.retryConfirm ?? null;
    if (retry !== null && retry.seq > lastRetryConfirmSeq) {
      lastRetryConfirmSeq = retry.seq;
      const seq = retry.seq;
      selectors.stores.overlay.openConfirm({
        title: retry.kind === 'confirm' ? '确认操作' : '操作失败',
        message: retry.message,
        confirmLabel: retry.kind === 'confirm' ? '确认' : '重试',
        cancelLabel: '取消',
        onConfirm: () => {
          emitUiIntent({ kind: 'retryMutation', seq });
        },
        onCancel: () => {
          emitUiIntent({ kind: 'retryMutation', seq, cancel: true });
        },
      });
    }

    const hostInput = state.pendingInput ?? null;
    if (hostInput !== null && hostInput.seq > lastPendingInputSeq) {
      lastPendingInputSeq = hostInput.seq;
      const seq = hostInput.seq;
      const labelMap: Record<string, { readonly title: string; readonly label: string }> = {
        'lyric.import': {
          title: '导入本地歌词文件',
          label: '请输入本地 .lrc / .txt 歌词文件路径',
        },
        'lyric.export': {
          title: '导出 LRC 歌词文件',
          label: '请输入导出的 .lrc 文件保存路径',
        },
      };
      const mapped = labelMap[hostInput.label];
      selectors.stores.overlay.openInput({
        title: mapped?.title ?? (hostInput.label || '输入路径'),
        label: mapped?.label ?? hostInput.label,
        initialValue: hostInput.initial,
        placeholder: mapped !== undefined ? '/path/to/lyrics.lrc' : '请输入文件路径…',
        confirmLabel: '确认',
        cancelLabel: '取消',
        onSubmit: (value) => {
          emitUiIntent({ kind: 'submitHostInput', seq, value });
        },
        onCancel: () => {
          emitUiIntent({ kind: 'submitHostInput', seq, cancel: true });
        },
      });
    }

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
    syncMediaImageStatusRevision();
    updateTiming(ui.update(state, now));
    flushAll();

    const frame = ui.frame();
    if (measuredFrame !== frame) {
      rect = engine().withSpatial(viewport, () => engine().layout(content));
      markObservedLayoutsDirty();
      measuredFrame = frame;
    }
    if (!ui.compositeCover()) {
      syncObservedLayouts(viewport);
    }

    const drawerProj = drawerMounted ? untrack(selectors.stores.drawer.projection) : null;

    return {
      body: page.foreground(),
      outgoing: layers.get('outgoing'),
      motion: ui.animation(),
      transitionInputs: transitionInputs(),
      focusRect: focus.rect,
      focusOutline: focus.outline,
      panelWidth: Math.min(640, rect.width),
      ...transitions,
      searchSlots: searchTransitionOverlay.slots,
      chrome: layers.get('chrome'),
      underlay: layers.get('underlay'),
      sheetSlots: sheets.slots(),

      overlay: layers.get('overlay'),
      rect,
      dark: ui.dark(),
      view: ui.view(),
      animating: false,
      navInspect: navigationBar.inspect(),
      navActive: navigationBar.active(),
      navShiftSlot: navigationBar.navShiftSlot,
      miniShiftSlot: navigationBar.miniShiftSlot,
      miniMatrixSlot: miniPlayer.miniMatrixSlot,
      miniPlaybackSlot: miniPlayer.miniPlaybackSlot,
      searchHeaderHideSlot: searchTransitionOverlay.searchHeaderHideSlot,
      captureHideSlot: captureHideSlot.handle,
      pageBackdropHideSlot: pageBackdropHideSlot.handle,
      coverOverlaySlots: coverOverlay.slots,
      searchLeavingSnapshotSlot: searchTransitionOverlay.leavingSnapshotSlot,
      miniVisible: miniPlayer.visible(),
      updateActive: updateModal.active(),
      updateClosing: updateModal.isClosing(),
      tsOverlayOpen: tsOverlay.isOpen(),
      tsOverlayKind: tsOverlay.activeKind(),
      tsOverlayActive: tsOverlay.active(),
      tsOverlayClosing: tsOverlay.isClosing(),
      tsOverlayRoot: tsOverlay.modalRoot(),
      drawerOpen: drawerProj?.open === true,
      drawerSplit: drawerProj?.open === true && drawerProj.split === true,
      drawerScrollId: getDrawerScrollId(),
      actionBannerActive: actionBanner.active(),
      actionBannerClosing: actionBanner.isClosing(),
      toastActive: toastLayer.active(),
      toastClosing: toastLayer.isClosing(),
      activityActive: activityBar.active(),
      pendingToast: drainPendingToast(),
    };
  }
  return {
    root,
    update,
    present(input: Parameters<ReturnType<typeof MainLayout>['present']>[0]) {
      selectors.syncUiStores();
      syncMediaImageStatusRevision();
      const result = page.present(input);
      syncObservedLayouts(viewport, true);
      const toastMsg = drainPendingToast();
      return toastMsg !== null ? { ...result, pendingToast: toastMsg } : result;
    },
    startTexture(
      width: number,
      height: number,
      stageAspect: string,
      stageMirror: boolean,
      stagePoster: boolean,
    ) {
      const state = ui.state();
      const t = state.transition;
      if (t?.kind !== 'cover-in') return;
      ui.update(
        {
          ...state,
          transition: {
            ...t,
            toLive: true,
            stageAspect,
            stageMirror,
            stagePoster,
            startImageSize: [width, height],
          },
        },
        0,
      );
      flushAll();
    },
    viewportChanged: ui.viewportChanged,
    focusChanged: focus.change,
    unmount() {
      selectors.stores.playerControls.reset();
      clearDeadlines();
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
  viewport,
  inspectPresentation() {
    return { ...selectors.stores.chrome.dock(), leaving: selectors.stores.search.flight.leaving() };
  },
  beginViewportChange() {
    transitionInputs().retarget();
  },
  detachStage() {
    selectors.stores.playerControls.setStageDetached(true);
    flushAll();
  },
  captureEditor() {
    selectors.stores.search.flight.captureEditor();
  },
  resource_change(args: Parameters<typeof resourceChange>) {
    return resourceChange(...args);
  },
  startTexture(width: number, height: number, aspect: string, mirror: boolean, poster: boolean) {
    app?.startTexture(width, height, aspect, mirror, poster);
  },
  focusChanged(visible: boolean) {
    app?.focusChanged(visible);
    flushAll();
  },
  fireDeadline,
  viewerTransition(
    open: boolean,
    anchor: readonly [number, number, number, number] | null,
    animate: boolean,
  ) {
    selectors.stores.imageViewer.transition(open, anchor, animate);
    flushAll();
  },
  viewerGesture(...args: Parameters<typeof selectors.stores.imageViewer.gesture>) {
    selectors.stores.imageViewer.gesture(...args);
    flushAll();
  },
  keyboard: keyboardEvent,
  platform: platformEvent,
  command: commandEvent,
  present(input: Parameters<ReturnType<typeof MainLayout>['present']>[0]) {
    if (!app) throw new Error('Missing application mount');
    if (input.snapshot?.authenticated !== undefined) {
      setFeedMenuAuthenticated(selectors.stores.overlay, input.snapshot.authenticated === true);
    }
    syncFeedCardMenuFacts(selectors.stores.overlay, input.snapshot?.tileMenuFacts);
    const ime = input.snapshot?.searchData?.imeHeight ?? 0;
    if (input.route === 'search' && ime > 0)
      return app.present({
        ...input,
        viewportHeight: Math.max(1, input.h - Math.max(ime, input.safeInsets?.bottom ?? 0)),
      });
    return app.present(input);
  },
  login: loginEvent,
  preference_page: sectionEvent,
  pagination,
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

import { chrome, isPrimary } from './layouts/Chrome';
import { chromeLayout, resolveGlassMode } from './stores/chrome';
import type { Dest } from './router/routes';

type ViewportFacts = {
  width: number;
  height: number;
  safe: readonly [number, number, number, number];
  dpr: number;
  route: Dest;
  room: boolean;
  gpu: boolean;
  glass: string | null;
  fullscreen: boolean;
  immersive: boolean;
  session: boolean;
  dormant: boolean;
  mini: boolean;
  ime: number;
  lastIme: number;
  nativeEditing: boolean;
  modal: boolean;
  inFlight: boolean;
  results: boolean;
};
export function viewport(f: ViewportFacts) {
  const mode = chrome(f.route, f.room);
  const primary = isPrimary(f.route);
  const bar = mode.bar && !f.immersive;
  const resume = mode.resume && f.dormant;
  const mini = f.mini && (f.session || resume) && mode.mini && !f.fullscreen;
  const layout = chromeLayout(f.width, f.height, f.safe, primary, mini, f.fullscreen);
  const top = (bar ? 52 : 0) + (mode.inset && !f.fullscreen ? f.safe[0] : 0);
  const ime = f.modal
    ? 0
    : f.nativeEditing && f.route === 'search' && !f.results && f.inFlight
      ? Math.max(f.ime, f.lastIme)
      : f.ime;
  const padding = layout.bottom + layout.mini;
  const liquid = resolveGlassMode(f.glass, f.gpu, f.width * f.height * f.dpr * f.dpr) === 'liquid';
  return {
    bar,
    primary,
    resume,
    mini,
    top,
    narrow: layout.narrow,
    padding,
    ime,
    focusBounds: [Math.max(top, f.safe[0]), Math.max(0, f.height - Math.max(ime, padding))],
    extensionPanelWidth: Math.min(360, Math.max(280, layout.availableWidth - 32)),
    preloadDistance: 420,
    sampleScale: liquid ? f.dpr : 0.2,
    flatBackdrop: f.glass === 'tint',
    filter: { blur: 4, alpha: 0.7, flat: 50 },

    lightCanvas: parseInt(colors.light.canvas.slice(1), 16),
    darkCanvas: parseInt(colors.dark.canvas.slice(1), 16),
  };
}
export function resourceChange(
  from: string,
  to: string,
  fromIdle: boolean,
  toIdle: boolean,
  interrupted: boolean,
  gallery: boolean,
  reduced: boolean,
  since: number | null,
) {
  const search =
    (from === 'search' && (to === 'search' || isPrimary(to))) ||
    (isPrimary(from) && to === 'search');
  const animate =
    !reduced && ((!interrupted && (since == null || since >= 120)) || gallery || search);
  return {
    animate,
    search: animate && search,
    leave: animate && fromIdle && !toIdle,
    capture: animate && from === 'search' && isPrimary(to),
    open: toIdle && isPrimary(from),
  };
}
