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
import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Column,
  Divider,
  RetryState,
  Row,
  Skeleton,
  type TextInputInstance,
  type VirtualListController,
} from '../../components';
import type { DrawerSectionId } from '../../contracts/drawer';
import type { LiveRoomDetailProjection } from '../../contracts/live';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { PlayerStageProjection } from '../../contracts/player';
import { PlayerStageView } from '../../features/playback/PlayerStageView';
import { emitUiIntent, type PlayerActionIntent } from '../../native/uiIntents';
import type { LiveStore } from '../../stores/live';
import type { TsOverlayStore } from '../../stores/overlay';
import type { PlayerControlsStore } from '../../stores/player/controls';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
  WIDE_BREAKPOINT,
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
  readonly chatWidth: number;
  readonly chatHeight: number;
}

const LIVE_SPLIT_DRAWER_WIDTH = 360;
const LIVE_SPLIT_MIN_VIEWPORT = 960;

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
    const splitReserve =
      drawerSplit && safeW >= LIVE_SPLIT_MIN_VIEWPORT ? LIVE_SPLIT_DRAWER_WIDTH : 0;
    return {
      mode: 'fullscreen',
      wide,
      safeTopFill: 0,
      stageWidth: Math.max(240, safeW - splitReserve),
      stageHeight: safeH,
      chatWidth: 0,
      chatHeight: 0,
    };
  }
  const availableH = Math.max(1, safeH - topInset);
  if (wide) {
    const chatWidth = safeW >= WIDE_BREAKPOINT ? 416 : 368;
    return {
      mode: 'wide',
      wide: true,
      safeTopFill: topInset,
      stageWidth: Math.max(1, safeW - chatWidth - 1),
      stageHeight: availableH,
      chatWidth,
      chatHeight: availableH,
    };
  }
  const stageHeight = Math.max(1, Math.min((safeW * 9) / 16, availableH * 0.52));
  return {
    mode: 'narrow',
    wide: false,
    safeTopFill: topInset,
    stageWidth: safeW,
    stageHeight,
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
  drawerSplit: false,
  boostActive: false,
  gesturesEnabled: false,
  aspectRatio: 'fit',
  mirrorHorizontal: false,
  positionMs: 0,
  durationMs: 0,
  bufferedMs: 0,
  scrubMs: null,
  scrubThumbAsset: '',
  scrubChapterTitle: '',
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
  gestureHud: null,
  autoNext: null,
  liveQuality: 0,
  liveQualityLabel: '',
  liveQualities: [],
  liveLineIndex: 0,
  liveLines: [],
  liveNotice: null,
};

function renderRoomSkeleton(
  scope: Scope,
  layout: Accessor<LiveRoomLayout>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const softColor = computed(() => color4f(palette().soft));
  const stageBox = LimNode({
    style: computed<TaffyStyle>(() => ({
      flexShrink: 0,
      size: {
        width: taffy().Dimension.length(layout().stageWidth),
        height: taffy().Dimension.length(layout().stageHeight),
      },
    })),
    visual: fixed({
      hit: HitMode.IgnoreSubtree,
      underlay: [{ op: 'shape', paint: { color: color4f('#000000'), antiAlias: true } }],
    }),
  });
  const chatBox = (s: Scope) =>
    Column(
      s,
      {
        width: () => layout().chatWidth,
        height: () => layout().chatHeight,
        gap: 12,
        padding: 16,
        shrink: 0,
        visual: () => ({
          hit: HitMode.IgnoreSubtree,
          underlay: [
            { op: 'shape', paint: { color: color4f(palette().surface), antiAlias: true } },
          ],
        }),
      },
      Row(
        s,
        { align: 'center', gap: 10 },
        Skeleton(s, { width: fixed(40), height: fixed(40), radius: fixed(20), color: softColor }),
        Column(
          s,
          { gap: 6, grow: 1 },
          Skeleton(s, { width: fixed(140), height: fixed(14), radius: fixed(6), color: softColor }),
          Skeleton(s, { width: fixed(96), height: fixed(12), radius: fixed(6), color: softColor }),
        ),
      ),
      Skeleton(s, { width: fixed('100%'), height: fixed(16), radius: fixed(6), color: softColor }),
      Skeleton(s, { width: fixed('100%'), height: fixed(16), radius: fixed(6), color: softColor }),
      Skeleton(s, {
        width: fixed('100%'),
        height: fixed(44),
        radius: fixed(RADIUS.pill),
        color: softColor,
      }),
    );

  return Show({
    when: () => layout().wide,
    children: (ws) => Row(ws, { shrink: 0 }, stageBox, chatBox(ws)),
    fallback: (ns) => Column(ns, { shrink: 0 }, stageBox, chatBox(ns)),
  });
}

export function LiveRoomView(scope: Scope, props: LiveRoomViewProps): LimChild {
  const t = taffy();
  const layout = computed(() =>
    computeLiveRoomLayout(
      props.width(),
      props.height(),
      props.safeTop(),
      props.store.fullscreen(),
      props.store.stage()?.drawerSplit === true,
    ),
  );
  const stageWidth = computed(() => layout().stageWidth);
  const stageHeight = computed(() => layout().stageHeight);
  const chatWidth = computed(() => layout().chatWidth);
  const chatHeight = computed(() => layout().chatHeight);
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
    return {
      ...DEFAULT_STAGE_BASE,
      loading: cur === null,
      fullscreen: props.store.fullscreen(),
      title: cur?.title ?? '',
      posterAsset: cur?.coverAsset ?? '',
      liveOnline: cur?.isLive ?? false,
      coarse: props.store.coarse(),
      reduced: props.reduced(),
      safeTop: props.safeTop(),
      safeRight: props.safeRight(),
      safeBottom: props.safeBottom(),
      safeLeft: props.safeLeft(),
    };
  });

  const handleOpenDrawer = (section: DrawerSectionId): void => {
    emitUiIntent({ kind: 'playerAction', op: 'openDrawer', section });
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

  const renderStageBox = (stageScope: Scope): LimChild =>
    PlayerStageView(stageScope, {
      stage: stageProjection,
      controls: props.controls,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
      width: stageWidth,
      height: stageHeight,
      radius: fixed(0),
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
      safeBottom: () => (layout().wide ? 0 : props.safeBottom()),
      primaryScroll: true,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
      store: props.store,
      overlay: props.overlay,
      onListController: props.onChatListController,
      onInputController: props.onChatInputController,
    });

  return Column(
    scope,
    {
      width: props.width,
      height: props.height,
      shrink: 0,
      visual: () => ({
        hit: HitMode.PassThroughSelf,
        underlay: [{ op: 'shape', paint: { color: color4f(props.palette().bg), antiAlias: true } }],
      }),
    },
    Show({
      when: () => layout().safeTopFill > 0,
      children: () =>
        LimNode({
          style: computed<TaffyStyle>(() => ({
            flexShrink: 0,
            size: {
              width: t.Dimension.length(props.width()),
              height: t.Dimension.length(layout().safeTopFill),
            },
          })),
          visual: () => ({
            hit: HitMode.IgnoreSubtree,
            underlay: [
              {
                op: 'shape',
                paint: {
                  color: color4f(layout().wide ? props.palette().bg : '#000000'),
                  antiAlias: true,
                },
              },
            ],
          }),
        }),
    }),
    Show({
      when: () => layout().mode === 'fullscreen',
      children: renderStageBox,
      fallback: () =>
        Show({
          when: room,
          fallback: () =>
            Show({
              when: initialFailure,
              fallback: (skelScope) => renderRoomSkeleton(skelScope, layout, props.palette),
              children: (errScope) =>
                Column(
                  errScope,
                  { width: props.width, grow: 1, padding: 16, gap: 12 },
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
          children: (_loadedScope, roomAcc) =>
            Show({
              when: () => layout().wide,
              children: (wideScope) =>
                Row(
                  wideScope,
                  { width: props.width, height: stageHeight, shrink: 0 },
                  renderStageBox(wideScope),
                  Divider(wideScope, {
                    palette: props.palette,
                    style: () => ({
                      size: {
                        width: t.Dimension.length(1),
                        height: t.Dimension.length(stageHeight()),
                      },
                    }),
                  }),
                  renderChat(wideScope, roomAcc),
                ),
              fallback: (narrowScope) =>
                Column(
                  narrowScope,
                  { width: props.width, shrink: 0 },
                  renderStageBox(narrowScope),
                  renderChat(narrowScope, roomAcc),
                ),
            }),
        }),
    }),
  );
}
