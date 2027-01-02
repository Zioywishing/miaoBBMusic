import { stageHasSplitDrawer } from '../../features/playback/stageSafeArea';
/**
 * Pure TS Signals Live room view (`LiveRoomView`).
 *
 * Responsive layout aligned with `docs/ui-guidelines.md`:
 * - Fullscreen: ONLY `PlayerStageView` (`radius = 0`) filling the full viewport.
 * - Wide (`w > 750`): left `PlayerStageView` + right `LiveChatPanel` (`368 dp` for
 *   `750 < w < 1280`, `416 dp` for `w >= 1280`), with themed top safe-area inset.
 * - Narrow (`w <= 750`): top `16:9` `PlayerStageView` (height <= `52%` viewport, black
 *   top safe-area filler when `safeTop > 0`) + bottom `LiveChatPanel` (`primaryScroll`).
 */

import {
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { ClipScope, HitMode, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Column,
  RetryState,
  Row,
  Skeleton,
  type GlassSurfaceMode,
  type TextInputInstance,
  type VirtualListController,
} from '../../components';
import type { DrawerSectionId } from '../../contracts/drawer';
import type { LiveRoomDetailProjection } from '../../contracts/live';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { PlayerStageProjection } from '../../contracts/player';
import type { WindowSafeInsets } from '../../contracts/window';
import { PlayerStageView } from '../../features/playback/PlayerStageView';
import {
  computeLocalStageSafeArea,
  narrowStageGrid,
  narrowStageHeight,
  splitDrawerReserve,
  readingRailWidth,
  LIVE_COLUMN_GAP,
  observePlayerRect,
  stageGridRow,
  type StageRect,
} from '../../features/playback/stageSafeArea';
import { emitUiIntent, type PlayerActionIntent } from '../../native/uiIntents';
import type { LiveStore } from '../../stores/live';
import type { TsOverlayStore } from '../../stores/overlay';
import type { PlayerControlsStore } from '../../stores/player/controls';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';
import { sanitizeNonNegative } from '../../utils/collections';
import { LiveChatPanel } from './chatPanel';

export interface LiveRoomLayout {
  readonly mode: 'fullscreen' | 'wide' | 'narrow';
  readonly wide: boolean;
  readonly safeTopFill: number;
  readonly stageWidth: number;
  readonly stageHeight: number;
  readonly stageRect: StageRect;
  readonly chatWidth: number;
  readonly chatHeight: number;
}

export function computeLiveRoomLayout(
  width: number,
  height: number,
  safeTop: number,
  fullscreen: boolean,
  drawerSplit = false,
): LiveRoomLayout {
  const safeW = Math.max(1, sanitizeNonNegative(width, 1));
  const safeH = Math.max(1, sanitizeNonNegative(height, 1));
  const topInset = sanitizeNonNegative(safeTop, 0);
  const wide = safeW > NARROW_BREAKPOINT;

  if (fullscreen) {
    const splitReserve = splitDrawerReserve(safeW, drawerSplit);
    const stageWidth = Math.max(240, safeW - splitReserve);
    return {
      mode: 'fullscreen',
      wide,
      safeTopFill: 0,
      stageWidth,
      stageHeight: safeH,
      stageRect: { x: 0, y: 0, width: stageWidth, height: safeH },
      chatWidth: 0,
      chatHeight: 0,
    };
  }
  const availableH = Math.max(1, safeH - topInset);
  if (wide) {
    const chatWidth = readingRailWidth(safeW);
    const stageWidth = Math.max(1, safeW - chatWidth - LIVE_COLUMN_GAP);
    return {
      mode: 'wide',
      wide: true,
      safeTopFill: topInset,
      stageWidth,
      stageHeight: availableH,
      stageRect: { x: 0, y: topInset, width: stageWidth, height: availableH },
      chatWidth,
      chatHeight: availableH,
    };
  }
  const stageHeight = narrowStageHeight(safeW, availableH);
  return {
    mode: 'narrow',
    wide: false,
    safeTopFill: topInset,
    stageWidth: safeW,
    stageHeight,
    stageRect: { x: 0, y: topInset, width: safeW, height: stageHeight },
    chatWidth: safeW,
    chatHeight: Math.max(1, availableH - stageHeight),
  };
}

export interface LiveRoomViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly safeTop: Accessor<number>;
  readonly safeRight: Accessor<number>;
  readonly safeBottom: Accessor<number>;
  readonly safeLeft: Accessor<number>;
  readonly safeInsets?: Accessor<WindowSafeInsets> | undefined;
  readonly dpr?: Accessor<number> | undefined;
  readonly glassMode?: Accessor<GlassSurfaceMode> | undefined;
  readonly coarse?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly store: LiveStore;
  readonly controls: PlayerControlsStore;
  readonly overlay: TsOverlayStore;
  readonly onChatListController?: ((ctrl: VirtualListController) => void) | undefined;
  readonly onChatInputController?: ((ctrl: TextInputInstance) => void) | undefined;
}

const DEFAULT_STAGE_BASE: Omit<
  PlayerStageProjection,
  | 'loading'
  | 'fullscreen'
  | 'title'
  | 'posterAsset'
  | 'liveOnline'
  | 'coarse'
  | 'reduced'
  | 'safeTop'
  | 'safeRight'
  | 'safeBottom'
  | 'safeLeft'
> = {
  active: false,
  live: true,
  videoReady: false,
  paused: false,
  ended: false,
  error: null,
  audioOnly: false,
  audioFocus: false,
  pip: false,
  pipSupported: false,
  locked: false,
  controlsVisible: true,
  drawerOpen: false,
  drawerSection: '',
  boostActive: false,
  gesturesEnabled: false,
  aspectRatio: 'fit',
  mirrorHorizontal: false,
  positionMs: 0,
  durationMs: 0,
  bufferedMs: 0,
  scrubMs: null,
  scrubThumbAsset: '',
  speed: 1,
  volume: 1,
  muted: false,
  canNext: false,
  canPrev: false,
  showDanmaku: true,
  danmakuEnabled: true,
  showSubtitles: false,
  subtitlesEnabled: false,
  sleepLabel: '',
  sleepEndOfTrack: false,
  loopA: null,
  loopB: null,
  loopCount: 0,
  chapters: [],
  autoNext: null,
  liveQuality: 0,
  liveQualityLabel: '',
  liveQualities: [],
  liveLineIndex: 0,
  liveLines: [],
  liveNotice: null,
};

function renderChatSkeleton(
  scope: Scope,
  layout: Accessor<LiveRoomLayout>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const softColor = computed(() => color4f(palette().soft));
  return Column(
    scope,
    {
      width: () => layout().chatWidth,
      height: () => layout().chatHeight,
      gap: 12,
      padding: 16,
      shrink: 0,
      visual: () => ({
        hit: HitMode.IgnoreSubtree,
        underlay: [{ op: 'shape', paint: { color: color4f(palette().surface), antiAlias: true } }],
      }),
    },
    Row(
      scope,
      { align: 'center', gap: 10 },
      Skeleton(scope, { width: fixed(40), height: fixed(40), radius: fixed(20), color: softColor }),
      Column(
        scope,
        { gap: 6, grow: 1 },
        Skeleton(scope, {
          width: fixed(140),
          height: fixed(14),
          radius: fixed(6),
          color: softColor,
        }),
        Skeleton(scope, {
          width: fixed(96),
          height: fixed(12),
          radius: fixed(6),
          color: softColor,
        }),
      ),
    ),
    Skeleton(scope, {
      width: fixed('100%'),
      height: fixed(16),
      radius: fixed(6),
      color: softColor,
    }),
    Skeleton(scope, {
      width: fixed('100%'),
      height: fixed(16),
      radius: fixed(6),
      color: softColor,
    }),
    Skeleton(scope, {
      width: fixed('100%'),
      height: fixed(44),
      radius: fixed(RADIUS.pill),
      color: softColor,
    }),
  );
}

export function LiveRoomView(scope: Scope, props: LiveRoomViewProps): LimChild {
  const t = taffy();
  const rawSafeInsets = computed<WindowSafeInsets>(() => {
    if (props.safeInsets !== undefined) {
      return props.safeInsets();
    }
    return {
      top: sanitizeNonNegative(props.safeTop()),
      right: sanitizeNonNegative(props.safeRight()),
      bottom: sanitizeNonNegative(props.safeBottom()),
      left: sanitizeNonNegative(props.safeLeft()),
    };
  });
  const layout = computed(() =>
    computeLiveRoomLayout(
      props.width(),
      props.height(),
      rawSafeInsets().top,
      props.store.fullscreen(),
      stageHasSplitDrawer(props.store.stage()),
    ),
  );
  const isFullscreen = computed(() => layout().mode === 'fullscreen');
  const stageWidth = computed(() => layout().stageWidth);
  const stageHeight = computed(() => layout().stageHeight);
  const chatWidth = computed(() => layout().chatWidth);
  const chatHeight = computed(() => layout().chatHeight);
  const localStageSafeArea = computed<WindowSafeInsets>(() => {
    const cur = layout();
    const stageRect: StageRect = {
      x: 0,
      y: cur.mode === 'narrow' ? cur.safeTopFill : cur.mode === 'wide' ? cur.safeTopFill : 0,
      width: cur.stageWidth,
      height: cur.stageHeight,
    };
    return computeLocalStageSafeArea(stageRect, props.width(), props.height(), rawSafeInsets());
  });
  const room = props.store.room;
  const initialFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'initial' ? f : null;
  });

  const stageProjection = computed<PlayerStageProjection>(() => {
    const projected = props.store.stage();
    const cur = room();
    if (projected !== null) {
      if (cur !== null && projected.liveOnline !== cur.isLive) {
        return { ...projected, live: true, liveOnline: cur.isLive };
      }
      return projected;
    }
    const safe = rawSafeInsets();
    return {
      ...DEFAULT_STAGE_BASE,
      loading: cur === null,
      fullscreen: props.store.fullscreen(),
      title: cur?.title ?? '',
      posterAsset: cur?.coverAsset ?? '',
      liveOnline: cur?.isLive ?? false,
      coarse: props.coarse !== undefined ? props.coarse() : props.store.coarse(),
      reduced: props.reduced(),
      safeTop: safe.top,
      safeRight: safe.right,
      safeBottom: safe.bottom,
      safeLeft: safe.left,
    };
  });

  const handleOpenDrawer = (
    section: DrawerSectionId,
    anchor?: readonly [number, number, number, number] | null,
  ): void => {
    emitUiIntent({
      kind: 'playerAction',
      op: 'openDrawer',
      section,
      ...(anchor !== undefined ? { anchor } : {}),
    });
  };
  const handleAuthorClick = (): void => {
    const uid = untrack(room)?.uid.trim() ?? '';
    if (uid.length > 0 && uid !== '0') props.store.openAuthor(uid);
  };
  const handleStageAction = (intent: PlayerActionIntent): void => {
    switch (intent.op) {
      case 'setQuality':
        props.store.selectQuality(intent.quality);
        return;
      case 'setLine':
        props.store.selectLine(intent.index);
        return;
      case 'toggleDanmaku':
        props.store.toggleDanmaku();
        return;
      case 'retry':
        props.store.refresh();
        return;
      default:
        emitUiIntent(intent);
    }
  };

  // UNIQUE STABLE PlayerStageView mounted ONCE — NEVER destroyed/recreated on fullscreen or breakpoint changes!
  const stageNode = PlayerStageView(scope, {
    stage: stageProjection,
    controls: props.controls,
    palette: props.palette,
    interactions: props.interactions,
    reduced: props.reduced,
    width: stageWidth,
    height: stageHeight,
    windowWidth: props.width,
    localSafeArea: localStageSafeArea,
    ...(props.dpr !== undefined ? { dpr: props.dpr } : {}),
    ...(props.glassMode !== undefined ? { glassMode: props.glassMode } : {}),
    radius: fixed(0),
    mediaKey: () => room()?.roomId ?? '',
    onBack: () => props.store.back(),
    onOpenDrawer: handleOpenDrawer,
    onRetry: () => props.store.refresh(),
    onAuthorClick: handleAuthorClick,
    onAction: handleStageAction,
  });

  const renderChat = (chatScope: Scope, roomAcc: Accessor<LiveRoomDetailProjection>): LimChild =>
    LiveChatPanel(chatScope, {
      room: roomAcc,
      width: chatWidth,
      height: chatHeight,
      safeBottom: () => rawSafeInsets().bottom,
      primaryScroll: true,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
      store: props.store,
      overlay: props.overlay,
      onListController: props.onChatListController,
      onInputController: props.onChatInputController,
    });

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        position: t.Position.Relative,
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Column,
        flexShrink: 0,
        size: {
          width: t.Dimension.length(props.width()),
          height: t.Dimension.length(props.height()),
        },
      })),
      visual: () => ({
        hit: HitMode.PassThroughSelf,
        underlay: [
          {
            op: 'shape',
            paint: {
              color: color4f(isFullscreen() ? '#000000' : props.palette().bg),
              antiAlias: true,
            },
          },
        ],
      }),
    },
    // Main layout container: Taffy Grid in wide non-fullscreen (`w > 750`), three Grid rows in narrow.
    // DOM order places Chat rail FIRST and Stage SECOND (`ClipScope.None`) so the flying stage always paints
    // ABOVE the chat area during fullscreen enter/exit with ZERO reparenting.
    LimNode(
      {
        style: computed<TaffyStyle>(() => {
          const cur = layout();
          if (cur.wide && !isFullscreen()) {
            return {
              position: t.Position.Relative,
              display: t.Display.Grid,
              gridTemplateColumns: [t.TrackSizing.fr(1), t.TrackSizing.length(cur.chatWidth)],
              gridTemplateRows: [t.TrackSizing.fr(1)],
              gap: { width: t.LengthPercentage.length(LIVE_COLUMN_GAP) },
              padding: { top: t.LengthPercentage.length(cur.safeTopFill) },
              size: {
                width: t.Dimension.length(props.width()),
                height: t.Dimension.length(props.height()),
              },
            };
          }
          return {
            position: t.Position.Relative,
            ...(!isFullscreen()
              ? narrowStageGrid(cur.safeTopFill, cur.stageHeight)
              : { display: t.Display.Flex, flexDirection: t.FlexDirection.Column }),
            size: {
              width: t.Dimension.length(props.width()),
              height: t.Dimension.length(props.height()),
            },
          };
        }),
        visual: fixed({ hit: HitMode.PassThroughSelf, clip: ClipScope.None }),
      },
      // Narrow black top safe-area filler (ONLY when `safeTop > 0` in narrow non-fullscreen)
      Show({
        when: () => !isFullscreen() && !layout().wide && layout().safeTopFill > 0,
        children: () =>
          LimNode({
            style: computed<TaffyStyle>(() => ({
              ...stageGridRow(1),
              size: {
                width: t.Dimension.percent(1),
                height: t.Dimension.length(layout().safeTopFill),
              },
            })),
            visual: fixed({
              hit: HitMode.IgnoreSubtree,
              underlay: [{ op: 'shape', paint: { color: color4f('#000000'), antiAlias: false } }],
            }),
          }),
      }),
      // Chat rail FIRST in DOM order (Grid col 2 in wide; Grid row 3 in narrow)
      Show({
        when: () => !isFullscreen(),
        children: () =>
          LimNode(
            {
              ...observePlayerRect(props.controls, 'reading'),
              style: computed<TaffyStyle>(() => {
                const cur = layout();
                return {
                  position: t.Position.Relative,
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Column,
                  flexShrink: 0,
                  ...(cur.wide
                    ? {
                        gridColumn: {
                          start: t.GridPlacement.line(2),
                          end: t.GridPlacement.auto(),
                        },
                        gridRow: {
                          start: t.GridPlacement.line(1),
                          end: t.GridPlacement.auto(),
                        },
                      }
                    : stageGridRow(3)),
                  size: {
                    width: t.Dimension.length(cur.chatWidth),
                    height: t.Dimension.length(cur.chatHeight),
                  },
                };
              }),
              visual: (): VisualSpec => {
                const showLeftLine = layout().wide && room() !== null;
                return {
                  hit: HitMode.PassThroughSelf,
                  ...(showLeftLine
                    ? {
                        underlay: [
                          {
                            op: 'shape',
                            geometry: {
                              kind: 'Rect',
                              rect: {
                                x: -LIVE_COLUMN_GAP,
                                y: 0,
                                width: LIVE_COLUMN_GAP,
                                height: chatHeight(),
                              },
                            },
                            paint: { color: color4f(props.palette().line) },
                          },
                        ],
                      }
                    : {}),
                };
              },
            },
            Show({
              when: room,
              children: (chatScope, roomAcc) => renderChat(chatScope, roomAcc),
              fallback: () =>
                Show({
                  when: () => initialFailure() === null,
                  children: (skelScope) => renderChatSkeleton(skelScope, layout, props.palette),
                }),
            }),
          ),
      }),
      // Single stable PlayerStageView instance SECOND in DOM order (`ClipScope.None`) so fullscreen
      // flight paints cleanly ABOVE the chat area with ZERO reparenting!
      LimNode(
        {
          style: computed<TaffyStyle>(() => {
            const cur = layout();
            if (isFullscreen()) {
              return {
                position: t.Position.Relative,
                flexShrink: 0,
                size: {
                  width: t.Dimension.length(cur.stageWidth),
                  height: t.Dimension.length(cur.stageHeight),
                },
              };
            }
            if (cur.wide) {
              return {
                position: t.Position.Relative,
                gridColumn: {
                  start: t.GridPlacement.line(1),
                  end: t.GridPlacement.auto(),
                },
                gridRow: {
                  start: t.GridPlacement.line(1),
                  end: t.GridPlacement.auto(),
                },
                size: {
                  width: t.Dimension.length(cur.stageWidth),
                  height: t.Dimension.length(cur.stageHeight),
                },
              };
            }
            return {
              position: t.Position.Relative,
              ...stageGridRow(2),
              size: {
                width: t.Dimension.length(cur.stageWidth),
                height: t.Dimension.length(cur.stageHeight),
              },
            };
          }),
          visual: fixed({
            hit: HitMode.PassThroughSelf,
            clip: ClipScope.None,
            underlay: [{ op: 'shape', paint: { color: color4f('#000000'), antiAlias: false } }],
          }),
        },
        stageNode,
      ),
    ),
    // Blocking initial-load error overlay when room has not loaded yet
    Show({
      when: () => !isFullscreen() && room() === null && initialFailure() !== null,
      children: (errScope) =>
        Column(
          errScope,
          {
            style: computed<TaffyStyle>(() => ({
              position: t.Position.Absolute,
              inset: {
                left: t.LengthPercentageAuto.length(0),
                top: t.LengthPercentageAuto.length(0),
              },
              size: {
                width: t.Dimension.length(props.width()),
                height: t.Dimension.length(props.height()),
              },
            })),
            padding: () => ({
              top: layout().safeTopFill + 16,
              left: 16,
              right: 16,
              bottom: 16,
            }),
            gap: 12,
            visual: () => ({
              hit: HitMode.SelfOnly,
              underlay: [
                { op: 'shape', paint: { color: color4f(props.palette().bg), antiAlias: true } },
              ],
            }),
          },
          Row(
            errScope,
            { align: 'center', shrink: 0 },
            Button(errScope, {
              variant: 'ghost',
              icon: fixed('back'),
              label: fixed('返回'),
              minHitHeight: HIT_TARGET_MIN,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onClick: () => props.store.back(),
            }),
          ),
          RetryState(errScope, {
            failure: initialFailure,
            onRetry: () => props.store.retry('initial'),
            busy: props.store.loading,
            width: () => Math.max(1, props.width() - 32),
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
        ),
    }),
  );
}
