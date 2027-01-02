/** The native stage owns media facts and textures. All secondary motion
 * consumes the same fullscreen rectangle, media clock and visibility slots. */
import { bindFullscreenMotion } from './fullscreenMotion';
import { createCommentLayer } from './DanmakuLayer';
import { SubtitleLayer } from './SubtitleLayer';
import { gesturePolicy, mapGesture } from '../../stores/player/controls';
import { GestureReadout } from './PlaybackTime';
import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  taffy,
  type NodeHandle,
  type SlotHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  For,
  LimNode,
  NativeResourcePhase,
  Show,
  computed,
  createSlot,
  fixed,
  readPropOr,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import type { InteractionRegistry } from '@lim/signals-widgets';
import { Button } from '../../components/Button';
import { ElevationShadow } from '../../components/ElevationShadow';
import { Column, Row } from '../../components/Flex';
import type { GlassSurfaceMode } from '../../components/GlassSurface';
import { Icon } from '../../components/Icon';
import { Spinner } from '../../components/Spinner';
import { Text } from '../../components/Text';
import type { DrawerSectionId } from '../../contracts/drawer';
import type { GestureHudProjection, PlayerStageProjection } from '../../contracts/player';
import type { WindowSafeInsets } from '../../contracts/window';
import { observeNodeLayout } from '../../native/layoutMeasure';
import { bindMotionMapping } from '../../native/motionMapping';
import { createScalarTweenController } from '../../native/motion';
import {
  hostStageSurface,
  type StageSafeInsetsTuple,
  type StageSurfaceSpec,
} from '../../native/stageSurface';
import { emitUiIntent, type PlayerActionIntent } from '../../native/uiIntents';
import type { PlayerControlsStore } from '../../stores/player/controls';
import { DURATION } from '../../theme/motion';
import { HIT_TARGET_MIN, RADIUS, color4f, type ThemePalette } from '../../theme/tokens';
import { GestureOverlay } from './GestureOverlay';
import { formatLiveLineLabel } from './LiveOptions';
import { PlayerTimeline } from './PlayerTimeline';
import { PauseCenterBadge } from './PauseBadge';
import { tryTransitionInputs } from '../../native/transition';
import {
  PlayerControls,
  createControlSlide,
  controlSpacing,
  type PlayerControlsFlightSlots,
} from './PlayerControls';

export interface PlayerStageViewProps {
  readonly stage: Accessor<PlayerStageProjection>;
  readonly controls: PlayerControlsStore;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly windowWidth?: Accessor<number> | undefined;
  readonly localSafeArea?: Accessor<WindowSafeInsets> | undefined;
  /** Optional explicit pre-flight safe area for fullscreen transitions (defaults to tracked previous `localSafeArea`). */
  readonly fromSafeArea?: Accessor<WindowSafeInsets> | undefined;
  /** Optional embedded stage top inset (e.g. phone black status filler above embedded stage). */
  readonly stageTopInset?: Accessor<number> | undefined;
  readonly dpr?: Accessor<number> | undefined;
  readonly glassMode?: Accessor<GlassSurfaceMode> | undefined;
  readonly radius?: Prop<number> | undefined;
  readonly mediaKey?: Accessor<string> | undefined;
  readonly onBack?: (() => void) | undefined;
  readonly onOpenDrawer?:
    | ((
        section: DrawerSectionId,
        anchor?: readonly [number, number, number, number] | null,
      ) => void)
    | undefined;
  readonly onCloseDrawer?: (() => void) | undefined;
  readonly onRetry?: (() => void) | undefined;
  readonly onAuthorClick?: (() => void) | undefined;
  readonly onAction?: ((intent: PlayerActionIntent) => void) | undefined;
}

const INK = '#f2f3f5';
const BASE = '#0e0f12';
const HUD = '#121318';
const PANEL = '#16171c';
const STANDARD_FADE_SECS = DURATION.standard / 1000;
const BOOST_PULSE_PERIOD_SECS = 0.64;
const BOOST_PULSE_STAGGER_SECS = 0.18;

function toSafeTuple(safe: WindowSafeInsets): StageSafeInsetsTuple {
  return [
    Number.isFinite(safe.top) && safe.top > 0 ? safe.top : 0,
    Number.isFinite(safe.right) && safe.right > 0 ? safe.right : 0,
    Number.isFinite(safe.bottom) && safe.bottom > 0 ? safe.bottom : 0,
    Number.isFinite(safe.left) && safe.left > 0 ? safe.left : 0,
  ];
}

function darkCardVisual(
  radius: number,
  bgHex: string,
  bgAlpha: number,
  hit: HitMode = HitMode.IgnoreSubtree,
): VisualSpec {
  return {
    hit,
    shape: { kind: 'SelfRRect', radius },
    underlay: [
      { op: 'shape', paint: { color: color4f(bgHex, bgAlpha), antiAlias: true } },
      {
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius, inset: 0.5 },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f('#ffffff', 0.14),
          antiAlias: true,
        },
      },
    ],
  };
}

function formatGestureText(hud: GestureHudProjection, st: PlayerStageProjection): string {
  if (hud.mode === 'doubleTapSeek') {
    const secs = Math.round((hud.deltaMs ?? 10_000) / 1000);
    return secs < 0 ? `快退 ${Math.abs(secs)} 秒` : `快进 ${secs} 秒`;
  }
  return st.paused ? '播放' : '暂停';
}

interface PresenceFadeHandle<T> {
  readonly mounted: Accessor<T | null>;
  readonly opacitySlot: SlotHandle<SlotKind.Scalar>;
}

/**
 * Symmetric 160 ms fade-in / fade-out presence controller backed by a native
 * `lim-motion` scalar tween. Retains the last non-null payload across exit fades
 * so HUDs never collapse on frame 0, retargets smoothly if interrupted, and snaps
 * immediately when `reduced` is true.
 */
function createPresenceFade<T>(
  scope: Scope,
  source: Accessor<T | null>,
  reduced: Accessor<boolean>,
): PresenceFadeHandle<T> {
  const initial = untrack(source);
  const mountedSig = signal<T | null>(initial);
  const opacitySlot = createSlot(scope, SlotKind.Scalar, initial !== null ? 1 : 0);
  const fadeTween = createScalarTweenController(scope, opacitySlot.handle, {
    initial: initial !== null ? 1 : 0,
    curve: 'smooth',
    durationSecs: STANDARD_FADE_SECS,
  });
  let wasPresent = initial !== null;

  watch(
    scope,
    () => [source(), reduced()] as const,
    ([next, isReduced]) => {
      if (next !== null) {
        const entering = !wasPresent;
        wasPresent = true;
        mountedSig(next);
        if (isReduced) {
          fadeTween.snap(1);
        } else if (entering || fadeTween.current() < 0.999) {
          fadeTween.start(1, {
            durationSecs: STANDARD_FADE_SECS,
            curve: 'smooth',
            reducedMotion: false,
          });
        }
        return;
      }
      wasPresent = false;
      if (isReduced) {
        fadeTween.snap(0);
        mountedSig(null);
      } else if (untrack(mountedSig) !== null) {
        fadeTween.start(
          0,
          {
            durationSecs: STANDARD_FADE_SECS,
            curve: 'smooth',
            reducedMotion: false,
          },
          () => {
            if (untrack(source) === null) {
              mountedSig(null);
            }
          },
        );
      }
    },
    { equals: shallowArrayEqual },
  );

  return {
    mounted: mountedSig,
    opacitySlot: opacitySlot.handle,
  };
}

export function PlayerStageView(scope: Scope, props: PlayerStageViewProps): LimChild {
  const t = taffy();
  watch(scope, props.stage, (proj) => props.controls.sync(proj), { immediate: true });

  const stageW = computed<number>(() => Math.max(0, props.width()));
  const stageH = computed<number>(() => Math.max(0, props.height()));
  const stageRadius = computed<number>(() => Math.max(0, readPropOr(props.radius, 0)));
  const windowWidth = computed<number>(() =>
    Math.max(0, props.windowWidth !== undefined ? props.windowWidth() : stageW()),
  );
  const localSafe = computed<WindowSafeInsets>(() => {
    if (props.localSafeArea !== undefined) {
      return props.localSafeArea();
    }
    const st = props.stage();
    return {
      top: Math.max(0, st.safeTop),
      right: Math.max(0, st.safeRight),
      bottom: Math.max(0, st.safeBottom),
      left: Math.max(0, st.safeLeft),
    };
  });
  const resolvedToSafe = computed<StageSafeInsetsTuple>(() => toSafeTuple(localSafe()));

  // Keep the previous layout across a toggle, including its window breakpoint.
  // A late destination measurement must only update the incoming controls.
  const transition = tryTransitionInputs();
  const layout = () => [stageW(), stageH(), windowWidth(), props.stage().fullscreen] as const;
  let previousLayout = untrack(layout);
  const source = signal(previousLayout);
  watch(
    scope,
    layout,
    (next) => {
      if (next[3] !== previousLayout[3]) source(previousLayout);
      previousLayout = next;
    },
    { equals: shallowArrayEqual },
  );
  let lastFullscreenState = untrack(() => props.stage().fullscreen);
  let lastRestingSafe: StageSafeInsetsTuple = untrack(resolvedToSafe);
  let hasToggledFullscreen = false;
  const trackedFromSafeSig = signal<StageSafeInsetsTuple>(lastRestingSafe);

  watch(
    scope,
    () => [props.stage().fullscreen, ...resolvedToSafe()] as const,
    ([isFs, st, sr, sb, sl]) => {
      const nextSafe: StageSafeInsetsTuple = [st, sr, sb, sl];
      if (isFs !== lastFullscreenState) {
        hasToggledFullscreen = true;
        trackedFromSafeSig(lastRestingSafe);
        lastFullscreenState = isFs;
      } else if (!hasToggledFullscreen) {
        trackedFromSafeSig(nextSafe);
      }
      lastRestingSafe = nextSafe;
    },
    { equals: shallowArrayEqual },
  );

  const resolvedFromSafe = computed<StageSafeInsetsTuple>(() =>
    props.fromSafeArea !== undefined ? toSafeTuple(props.fromSafeArea()) : trackedFromSafeSig(),
  );
  const resolvedStageTopInset = computed<number>(() => {
    if (props.stageTopInset !== undefined) {
      const raw = props.stageTopInset();
      return Number.isFinite(raw) && raw > 0 ? raw : 0;
    }
    const st = props.stage();
    const curTop = resolvedToSafe()[0];
    return Math.max(0, (Number.isFinite(st.safeTop) ? st.safeTop : 0) - curTop);
  });

  const dpr = computed<number>(() => (props.dpr !== undefined ? props.dpr() : 1));
  const glassMode = computed<GlassSurfaceMode>(() =>
    props.glassMode !== undefined ? props.glassMode() : 'liquid',
  );

  const media = untrack(props.stage);
  const playbackSlot = createSlot(scope, SlotKind.Vec4, [
    media.positionMs,
    media.durationMs,
    media.bufferedMs,
    -1,
  ]);
  const gestureSlot = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const contact = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const initial = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const request = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  bindMotionMapping(scope, (m) =>
    mapGesture(
      m,
      gesturePolicy(props.stage(), props.controls.locked()),
      contact.handle,
      initial.handle,
      request.handle,
    ),
  );
  // The host publishes world origin, media time and device brightness together.
  const originSlot = createSlot(scope, SlotKind.Vec4, [
    0,
    untrack(resolvedStageTopInset),
    media.positionMs,
    1,
  ]);
  const dim = createSlot(scope, SlotKind.Scalar, 0);
  bindMotionMapping(scope, (m) => {
    const brightness = m.clamp(m.read(originSlot.handle, 3), 0, 1);
    m.write(dim.handle, m.div(m.round(m.mul(m.sub(1, brightness), 0.78 * 255)), 255));
  });
  const stageRadiusSlot = createSlot(scope, SlotKind.Scalar, untrack(stageRadius));
  const frameSlot = createSlot(scope, SlotKind.Image, null);
  const videoMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const colorRevSlot = createSlot(scope, SlotKind.Scalar, 0);
  const flightClipRectSlot = createSlot(scope, SlotKind.Vec4, [
    0,
    0,
    untrack(stageW),
    untrack(stageH),
  ]);
  const flightClipRadiusSlot = stageRadiusSlot;
  const spinnerShiftSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());

  const centerShift = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const topCenterShift = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const bottomRightShift = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  bindMotionMapping(scope, (m) => {
    const x = m.read(flightClipRectSlot.handle, 0),
      y = m.read(flightClipRectSlot.handle, 1);
    const dw = m.sub(m.read(flightClipRectSlot.handle, 2), stageW());
    const dh = m.sub(m.read(flightClipRectSlot.handle, 3), stageH());
    const cx = m.add(x, m.mul(dw, 0.5));
    m.write(topCenterShift.handle, 1, 0, cx, 0, 1, y);
    m.write(bottomRightShift.handle, 1, 0, m.add(x, dw), 0, 1, m.add(y, dh));
  });

  const topScrimHeightSig = signal<number>(80);
  const bottomScrimHeightSig = signal<number>(112);
  const bottomBaseInsetSig = signal<number>(8);

  const scrubSlot = createSlot(scope, SlotKind.Scalar, -1);
  const slide = createControlSlide(scope, props.controls.controlsVisible, props.reduced);
  const initialVisible = untrack(props.controls.controlsVisible);
  const barsAlphaSlot = createSlot(scope, SlotKind.Scalar, initialVisible ? 1 : 0);
  const targetAlpha = createSlot(scope, SlotKind.Scalar, 0);
  const sourceAlpha = createSlot(scope, SlotKind.Scalar, 0);
  const matrix = () => createSlot(scope, SlotKind.Matrix, skia().Matrix.identity()).handle;
  const sourceTop = signal(80),
    sourceBottom = signal(112);
  const controlSlots = (): PlayerControlsFlightSlots => ({
    topScrimMatrixSlot: matrix(),
    bottomScrimMatrixSlot: matrix(),
    topStartShiftSlot: matrix(),
    topEndShiftSlot: matrix(),
    bottomStartShiftSlot: matrix(),
    bottomEndShiftSlot: matrix(),
    leftCenterShiftSlot: matrix(),
    contentWidthDeltaSlot: createSlot(scope, SlotKind.Scalar, 0).handle,
    headerWidthCorrection: createSlot(scope, SlotKind.Scalar, 0).handle,
  });
  const flightSlots = controlSlots(),
    sourceSlots = controlSlots();
  bindFullscreenMotion(scope, {
    bars: barsAlphaSlot.handle,
    alpha: targetAlpha.handle,
    spacing: () => controlSpacing(stageW(), windowWidth(), props.stage().pip),
    outgoing: {
      ...sourceSlots,
      alpha: sourceAlpha.handle,
      width: () => source()[0],
      height: () => source()[1],
      spacing: () => controlSpacing(source()[0], source()[2], props.stage().pip),
      topHeight: sourceTop,
      bottomHeight: sourceBottom,
    },
    ...flightSlots,
    origin: originSlot.handle,
    rect: flightClipRectSlot.handle,
    radius: stageRadiusSlot.handle,
    spinner: spinnerShiftSlot.handle,
    width: stageW,
    height: stageH,
    restingRadius: stageRadius,
    from: resolvedFromSafe,
    to: resolvedToSafe,
    topHeight: topScrimHeightSig,
    bottomHeight: bottomScrimHeightSig,
    bottomBase: bottomBaseInsetSig,
  });
  const barsAlphaTween = createScalarTweenController(scope, barsAlphaSlot.handle, {
    initial: initialVisible ? 1 : 0,
    curve: 'smooth',
    durationSecs: STANDARD_FADE_SECS,
  });
  const controlsMounted = signal<boolean>(initialVisible);

  watch(
    scope,
    () => [props.controls.controlsVisible(), props.reduced()] as const,
    ([visible, isReduced]) => {
      if (visible) {
        controlsMounted(true);
        if (isReduced) barsAlphaTween.snap(1);
        else
          barsAlphaTween.start(1, {
            durationSecs: STANDARD_FADE_SECS,
            curve: 'smooth',
            reducedMotion: false,
          });
      } else if (isReduced) {
        barsAlphaTween.snap(0);
        controlsMounted(false);
      } else {
        barsAlphaTween.start(
          0,
          { durationSecs: STANDARD_FADE_SECS, curve: 'smooth', reducedMotion: false },
          () => {
            if (!untrack(props.controls.controlsVisible)) controlsMounted(false);
          },
        );
      }
    },
    { equals: shallowArrayEqual },
  );

  const clipNodeSig = signal<NodeHandle | null>(null);
  const videoNodeSig = signal<NodeHandle | null>(null);
  const layers = {
    stage: props.stage,
    width: stageW,
    height: stageH,
    rect: flightClipRectSlot.handle,
    playback: playbackSlot.handle,
    origin: originSlot.handle,
    bars: barsAlphaSlot.handle,
  };
  const comments = createCommentLayer(scope, layers);
  const gestureNodeSig = signal<NodeHandle | null>(null);
  let stageBindingId: number | null = null;

  const isLiveOffline = computed(() => {
    const st = props.stage();
    return st.live && !st.liveOnline && (st.error === null || st.error.length === 0);
  });

  const buildStageSpec = (): StageSurfaceSpec => {
    const st = untrack(props.stage);
    return {
      stageRect: [0, 0, untrack(stageW), untrack(stageH)],
      gesturePolicy: gesturePolicy(st, untrack(props.controls.locked)),
      window: untrack(comments.window),
      radius: untrack(stageRadius),
      aspect: st.aspectRatio,
      mirror: st.mirrorHorizontal,
      active: st.active,
      audioOnly: st.audioOnly,
      posterAsset: untrack(isLiveOffline) ? '' : st.posterAsset,
      fromSafe: untrack(resolvedFromSafe),
      toSafe: untrack(resolvedToSafe),
      stageTopInset: untrack(resolvedStageTopInset),
      bottomBaseInset: untrack(bottomBaseInsetSig),
      topScrimHeight: untrack(topScrimHeightSig),
      bottomScrimHeight: untrack(bottomScrimHeightSig),
    };
  };

  const unbindStage = (): void => {
    if (stageBindingId === null) return;
    const surface = hostStageSurface();
    if (surface === null) {
      stageBindingId = null;
      return;
    }
    surface.unbindStage(stageBindingId);
    stageBindingId = null;
  };
  scope.onCleanup(unbindStage);
  scope.onResourceDispose(NativeResourcePhase.Reactive, unbindStage);

  watch(
    scope,
    () => [clipNodeSig(), videoNodeSig(), gestureNodeSig()] as const,
    ([clipNode, videoNode, gestureNode]) => {
      if (!clipNode || !videoNode || !gestureNode) {
        unbindStage();
        return;
      }
      if (stageBindingId !== null) return;
      const surface = hostStageSurface();
      if (surface === null) return;
      stageBindingId = surface.bindStage(
        { clipNode, videoNode, gestureNode },
        {
          stageRectSlot: flightClipRectSlot.handle,
          stageRadiusSlot: stageRadiusSlot.handle,
          frameSlot: frameSlot.handle,
          videoMatrixSlot: videoMatrixSlot.handle,
          colorRevSlot: colorRevSlot.handle,
          playbackSlot: playbackSlot.handle,
          gestureSlot: gestureSlot.handle,
          contact: contact.handle,
          initial: initial.handle,
          request: request.handle,
          originSlot: originSlot.handle,
          barsAlphaSlot: barsAlphaSlot.handle,
          flightClipRectSlot: flightClipRectSlot.handle,
          flightClipRadiusSlot: flightClipRadiusSlot.handle,
          ...flightSlots,
          spinnerShiftSlot: spinnerShiftSlot.handle,
        },
        buildStageSpec(),
      ).id;
    },
    { equals: shallowArrayEqual },
  );

  watch(
    scope,
    () => {
      const st = props.stage();
      const fs = resolvedFromSafe();
      const ts = resolvedToSafe();
      return [
        stageW(),
        stageH(),
        stageRadius(),
        ...comments.window(),
        ...Object.values(gesturePolicy(st, props.controls.locked())),
        st.aspectRatio,
        st.mirrorHorizontal,
        st.active,
        st.audioOnly,
        isLiveOffline() ? '' : st.posterAsset,
        fs[0],
        fs[1],
        fs[2],
        fs[3],
        ts[0],
        ts[1],
        ts[2],
        ts[3],
        resolvedStageTopInset(),
        bottomBaseInsetSig(),
        topScrimHeightSig(),
        bottomScrimHeightSig(),
      ] as const;
    },
    ([w, h, r]) => {
      if (stageBindingId !== null) {
        hostStageSurface()?.updateStage(stageBindingId, buildStageSpec());
      } else {
        flightClipRectSlot.set([0, 0, w, h]);
        flightClipRadiusSlot.set(r);
      }
    },
    { equals: shallowArrayEqual },
  );

  const dispatchAction = (intent: PlayerActionIntent): void => {
    if (props.onAction !== undefined) props.onAction(intent);
    else emitUiIntent(intent);
  };
  scope.onCleanup(
    props.controls.attachControls(() =>
      dispatchAction({ kind: 'playerAction', op: 'setControlsVisible', visible: false }),
    ),
  );
  const handleBack = (): void => {
    if (props.onBack !== undefined) props.onBack();
    else emitUiIntent({ kind: 'back' });
  };
  const handleOpenDrawer = (
    section: DrawerSectionId,
    anchor?: readonly [number, number, number, number] | null,
  ): void => {
    if (props.onOpenDrawer !== undefined) {
      props.onOpenDrawer(section, anchor);
    } else {
      dispatchAction({
        kind: 'playerAction',
        op: 'openDrawer',
        section,
        ...(anchor !== undefined ? { anchor } : {}),
      });
    }
  };
  const handleRetry = (): void => {
    if (props.onRetry !== undefined) props.onRetry();
    else dispatchAction({ kind: 'playerAction', op: 'retry' });
  };

  const absFillStyle = computed<TaffyStyle>(() => ({
    position: t.Position.Absolute,
    inset: { left: t.LengthPercentageAuto.length(0), top: t.LengthPercentageAuto.length(0) },
    size: { width: t.Dimension.length(stageW()), height: t.Dimension.length(stageH()) },
  }));
  const topBandStyle = (topFn: () => number) =>
    computed<TaffyStyle>(() => ({
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(topFn()),
      },
      size: { width: t.Dimension.length(stageW()), height: t.Dimension.auto() },
    }));

  const showAudioFocusCapsule = computed(() => !isLiveOffline() && props.stage().audioFocus);
  const showSpinner = computed(() => {
    const st = props.stage();
    return (
      st.loading &&
      !isLiveOffline() &&
      (st.error === null || st.error.length === 0) &&
      !props.controls.locked()
    );
  });
  const errorMessage = computed<string | null>(() => {
    if (props.controls.locked()) return null;
    const msg = props.stage().error?.trim() ?? '';
    return msg.length > 0 ? msg : null;
  });
  const activeGestureHud = computed(() =>
    props.controls.locked() || props.controls.boostActive() ? null : props.controls.gestureHud(),
  );
  const activeLiveNotice = computed(() =>
    !props.controls.locked() && props.stage().live ? props.stage().liveNotice : null,
  );
  const actionsWidth = signal(0);
  const headerHeight = signal(0);
  const footerHeight = signal(0);
  const timelineHeight = signal(0);
  const timelineSpacing = computed(() =>
    controlSpacing(stageW(), windowWidth(), props.stage().pip),
  );
  const cardHeight = 52;
  const cardBottom = computed(() => Math.max(localSafe().bottom, footerHeight(), timelineHeight()));
  const nextAvailable = computed(() =>
    Math.max(0, stageW() - localSafe().left - localSafe().right - 36),
  );
  const nextFits = computed(
    () =>
      nextAvailable() >= actionsWidth() + 34.8 &&
      stageH() - Math.max(headerHeight(), localSafe().top) - cardBottom() >= cardHeight,
  );
  const activeAutoNext = computed(() => {
    const st = props.stage();
    return !st.live &&
      !st.pip &&
      !props.controls.locked() &&
      st.autoNext !== null &&
      st.autoNext.title.trim().length > 0 &&
      st.autoNext.seconds > 0
      ? st.autoNext
      : null;
  });

  // 160 ms fade-in / fade-out presence controllers for transient floating HUDs & status widgets.
  const spinnerFade = createPresenceFade(
    scope,
    () => {
      if (!showSpinner()) return null;
      const st = props.stage();
      return {
        live: st.live,
        reason:
          st.waitingReason?.trim() ||
          (st.live ? '正在连接直播' : st.videoReady ? '正在缓冲' : '正在加载视频'),
      };
    },
    props.reduced,
  );
  const boostFade = createPresenceFade<true>(
    scope,
    () => (props.controls.boostActive() ? true : null),
    props.reduced,
  );
  const liveNoticeFade = createPresenceFade(scope, activeLiveNotice, props.reduced);
  const gestureHudFade = createPresenceFade(scope, activeGestureHud, props.reduced);
  // A short symmetric recoil runs within the HUD fade. Read only native slots
  // so a cancellation never requires another gesture event to finish.
  bindMotionMapping(scope, (m) => {
    const rect = flightClipRectSlot.handle;
    const x = m.add(m.read(rect), m.mul(0.5, m.sub(m.read(rect, 2), stageW())));
    const y = m.add(m.read(rect, 1), m.mul(0.5, m.sub(m.read(rect, 3), stageH())));
    const t = m.read(gestureHudFade.opacitySlot);
    const recoil = m.mul(
      8,
      m.sub(1, m.curve(m.mul(t, DURATION.standard / DURATION.micro), 'smooth')),
    );
    m.write(centerShift.handle, 1, 0, x, 0, 1, m.add(y, recoil));
  });
  const autoNextFade = createPresenceFade(scope, activeAutoNext, props.reduced);

  // Source-over blending is order dependent. Keep inline below fullscreen
  // even as the two layouts exchange input ownership during a reversal.
  const outgoingControls = (fullscreen: boolean) =>
    Show({
      when: () =>
        source()[3] === fullscreen &&
        transition?.fullscreenActive() === true &&
        controlsMounted() &&
        !isLiveOffline() &&
        source()[3] !== props.stage().fullscreen,
      children: (cs) =>
        PlayerControls(cs, {
          slide,
          outgoing: true,
          stage: () => ({ ...props.stage(), fullscreen: source()[3] }),
          controls: props.controls,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
          width: () => source()[0],
          height: () => source()[1],
          windowWidth: () => source()[2],
          localSafeArea: () => {
            const [top, right, bottom, left] = resolvedFromSafe();
            return { top, right, bottom, left };
          },
          flightSlots: sourceSlots,
          playbackSlot: playbackSlot.handle,
          onScrimHeightsChange: (top, bottom) => {
            sourceTop(top);
            sourceBottom(bottom);
          },
          scrubSlot: scrubSlot.handle,
          barsAlphaSlot: sourceAlpha.handle,
          interactive: props.controls.controlsVisible,
          onBack: handleBack,
          onOpenDrawer: handleOpenDrawer,
          onAction: dispatchAction,
        }),
    });

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        position: t.Position.Relative,
        size: { width: t.Dimension.length(stageW()), height: t.Dimension.length(stageH()) },
        flexShrink: 0,
      })),
      visual: fixed({
        hit: HitMode.PassThroughSelf,
        clip: ClipScope.None,
      }),
    },
    // 1. Native decoupled video / poster / danmaku / subtitle stack (poster & live frames share videoNode + flight_rect)
    LimNode(
      {
        style: absFillStyle,
        visual: fixed({ hit: HitMode.IgnoreSubtree, clip: ClipScope.Children }),
        onMountNode: (h) => clipNodeSig(h),
        onUnmountNode: () => clipNodeSig(null),
      },
      LimNode({
        style: absFillStyle,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
        onMountNode: (h) => videoNodeSig(h),
        onUnmountNode: () => videoNodeSig(null),
      }),
      comments.comments,
      comments.controllers,
      SubtitleLayer(layers),
      LimNode({
        style: absFillStyle,
        visual: fixed({
          hit: HitMode.IgnoreSubtree,
          shape: { kind: 'SlotRRect', rect: flightClipRectSlot.handle },
          layer: { opacity: dim.handle },
          content: [{ op: 'shape', paint: { color: color4f('#000000') } }],
        }),
      }),
    ),
    // 2. Gesture overlay (above video/poster, below controls)
    GestureOverlay(scope, {
      stage: props.stage,
      controls: props.controls,
      width: stageW,
      height: stageH,
      interactions: props.interactions,
      onMountGestureNode: (h) => gestureNodeSig(h),
      onUnmountGestureNode: () => gestureNodeSig(null),
      onAction: dispatchAction,
    }),
    // 3-10. Audio-only capsule, Controls & HUD container clipped seamlessly to `flight_rect` via `SlotRRect`
    LimNode(
      {
        style: absFillStyle,
        visual: fixed({
          hit: HitMode.PassThroughSelf,
          shape: {
            kind: 'SlotRRect',
            rect: flightClipRectSlot.handle,
            radius: flightClipRadiusSlot.handle,
          },
          clip: ClipScope.Children,
        }),
      },
      // 3. Audio-only focus capsule (poster background is rendered natively inside videoNode + flight_rect)
      Show({
        when: showAudioFocusCapsule,
        children: (aoScope) =>
          Column(
            aoScope,
            {
              align: 'center',
              justify: 'center',
              style: absFillStyle,
              visual: fixed({
                hit: HitMode.IgnoreSubtree,
                underlay: [{ op: 'shape', paint: { color: color4f(BASE, 0.54) } }],
              }),
            },
            Row(
              aoScope,
              {
                align: 'center',
                gap: 8,
                padding: { top: 8, right: 14, bottom: 8, left: 14 },
                visual: fixed(darkCardVisual(RADIUS.pill, PANEL, 0.88)),
              },
              Icon(aoScope, {
                name: fixed('headphones'),
                size: fixed(16),
                color: fixed(color4f(INK)),
              }),
              Text(aoScope, {
                text: fixed('纯听模式'),
                color: fixed(color4f(INK)),
                fontSize: fixed(13),
                fontWeight: fixed(550),
                maxLines: fixed(1),
              }),
            ),
          ),
      }),
      // 4. Independent buffering spinner (160 ms fade; NEVER flashes controls)
      Show({
        when: spinnerFade.mounted,
        children: (spinScope, status) =>
          Column(
            spinScope,
            {
              align: 'center',
              gap: 13.6,
              style: topBandStyle(() => Math.max(12, Math.min(40, stageH() * 0.1))),
              visual: fixed({
                hit: HitMode.IgnoreSubtree,
                transform: spinnerShiftSlot.handle,
                layer: { opacity: spinnerFade.opacitySlot },
              }),
            },
            Spinner(spinScope, {
              size: () => (status().live ? 22.4 : 24),
              strokeWidth: fixed(2),
              color: () => color4f(INK, status().live ? 1 : 0.82),
              palette: props.palette,
              active: showSpinner,
              reduced: props.reduced,
            }),
            Text(spinScope, {
              text: () => status().reason,
              color: fixed(color4f(INK, 0.84)),
              fontSize: fixed(14),
              fontWeight: fixed(400),
              maxLines: fixed(1),
              ellipsis: fixed(true),
              align: fixed('center'),
            }),
          ),
      }),
      // 5. 2.0x boost badge with staggered `▸▸` pulse animation + 160 ms fade-in/out
      Show({
        when: boostFade.mounted,
        children: (boostScope) => {
          const chevron1Slot = createSlot(boostScope, SlotKind.Scalar, 1);
          const chevron2Slot = createSlot(boostScope, SlotKind.Scalar, 1);
          const chevron1Tween = createScalarTweenController(boostScope, chevron1Slot.handle, {
            initial: 1,
            curve: 'smooth',
            durationSecs: BOOST_PULSE_PERIOD_SECS,
          });
          const chevron2Tween = createScalarTweenController(boostScope, chevron2Slot.handle, {
            initial: 1,
            curve: 'smooth',
            durationSecs: BOOST_PULSE_PERIOD_SECS,
          });

          watch(
            boostScope,
            () => [props.controls.boostActive(), props.reduced()] as const,
            ([active, isReduced]) => {
              if (!active || isReduced) {
                chevron1Tween.snap(1);
                chevron2Tween.snap(1);
                return;
              }
              chevron1Tween.start(1, {
                from: 0.32,
                durationSecs: BOOST_PULSE_PERIOD_SECS,
                curve: 'smooth',
                repeat: 'loop',
                reducedMotion: false,
              });
              chevron2Tween.start(1, {
                from: 0.32,
                delaySecs: BOOST_PULSE_STAGGER_SECS,
                durationSecs: BOOST_PULSE_PERIOD_SECS,
                curve: 'smooth',
                repeat: 'loop',
                reducedMotion: false,
              });
            },
            { immediate: true, equals: shallowArrayEqual },
          );

          const boostW = signal<number>(124);
          const boostH = signal<number>(32);
          let unobserveBoost: (() => void) | undefined;
          const cleanupBoostObserver = (): void => {
            unobserveBoost?.();
            unobserveBoost = undefined;
          };
          boostScope.onCleanup(cleanupBoostObserver);

          return Row(
            boostScope,
            {
              justify: 'center',
              style: topBandStyle(() => Math.max(14, localSafe().top + 14)),
              visual: fixed({
                hit: HitMode.IgnoreSubtree,
                transform: topCenterShift.handle,
                layer: { opacity: boostFade.opacitySlot },
              }),
            },
            LimNode(
              {
                style: fixed<TaffyStyle>({ position: t.Position.Relative }),
                visual: fixed<VisualSpec>({
                  hit: HitMode.IgnoreSubtree,
                  clip: ClipScope.None,
                }),
                onMountNode: (handle) => {
                  cleanupBoostObserver();
                  unobserveBoost = observeNodeLayout(handle, (box) => {
                    if (box.width > 0 && Math.abs(untrack(boostW) - box.width) > 0.25) {
                      boostW(box.width);
                    }
                    if (box.height > 0 && Math.abs(untrack(boostH) - box.height) > 0.25) {
                      boostH(box.height);
                    }
                  });
                },
                onUnmountNode: cleanupBoostObserver,
              },
              ElevationShadow(boostScope, {
                level: fixed('small'),
                dark: () => props.palette().dark,
                dpr,
                width: boostW,
                height: boostH,
                radius: fixed(16),
              }),
              Row(
                boostScope,
                {
                  align: 'center',
                  gap: 4,
                  height: 32,
                  padding: { left: 14, right: 14 },
                  visual: fixed(darkCardVisual(RADIUS.pill, HUD, 0.88)),
                },
                Row(
                  boostScope,
                  {
                    align: 'center',
                    gap: 1,
                    shrink: 0,
                    visual: fixed({ hit: HitMode.IgnoreSubtree }),
                  },
                  LimNode(
                    {
                      visual: fixed({
                        hit: HitMode.IgnoreSubtree,
                        layer: { opacity: chevron1Slot.handle },
                      }),
                    },
                    Text(boostScope, {
                      text: fixed('▸'),
                      color: fixed(color4f(INK)),
                      fontSize: fixed(13),
                      fontWeight: fixed(600),
                      maxLines: fixed(1),
                    }),
                  ),
                  LimNode(
                    {
                      visual: fixed({
                        hit: HitMode.IgnoreSubtree,
                        layer: { opacity: chevron2Slot.handle },
                      }),
                    },
                    Text(boostScope, {
                      text: fixed('▸'),
                      color: fixed(color4f(INK)),
                      fontSize: fixed(13),
                      fontWeight: fixed(600),
                      maxLines: fixed(1),
                    }),
                  ),
                ),
                Text(boostScope, {
                  text: fixed('2.0x 快进中'),
                  color: fixed(color4f(INK)),
                  fontSize: fixed(13),
                  fontWeight: fixed(600),
                  maxLines: fixed(1),
                }),
              ),
            ),
          );
        },
      }),
      // 6. Live notice pill (160 ms fade-in/out)
      Show({
        when: liveNoticeFade.mounted,
        children: (ns, notice) =>
          Row(
            ns,
            {
              justify: 'center',
              style: topBandStyle(() => Math.max(12, localSafe().top + 10)),
              visual: fixed({
                hit: HitMode.IgnoreSubtree,
                transform: topCenterShift.handle,
                layer: { opacity: liveNoticeFade.opacitySlot },
              }),
            },
            Row(
              ns,
              {
                align: 'center',
                padding: { top: 6, right: 14, bottom: 6, left: 14 },
                visual: fixed(darkCardVisual(RADIUS.pill, PANEL, 0.88)),
              },
              Text(ns, {
                text: () => notice().text,
                color: () => color4f(notice().error ? '#f07a74' : INK),
                fontSize: fixed(12),
                fontWeight: fixed(500),
                maxLines: fixed(1),
                ellipsis: fixed(true),
              }),
            ),
          ),
      }),
      // 7. Gesture HUD overlay (160 ms fade-in/out)
      Show({
        when: gestureHudFade.mounted,
        children: (hs, hud) =>
          Row(
            hs,
            {
              justify: 'center',
              align: 'center',
              style: absFillStyle,
              visual: fixed({
                hit: HitMode.IgnoreSubtree,
                transform: centerShift.handle,
                layer: { opacity: gestureHudFade.opacitySlot },
              }),
            },
            Column(
              hs,
              {
                align: 'center',
                gap: 6,
                padding: { top: 10, right: 16, bottom: 10, left: 16 },
                visual: fixed(darkCardVisual(12, PANEL, 0.9)),
              },
              For({
                each: () => [hud()],
                key: (entry) => entry.mode,
                children: (owner, entry) =>
                  untrack(entry).native
                    ? GestureReadout(
                        owner,
                        gestureSlot.handle,
                        playbackSlot.handle,
                        entry,
                        props.stage,
                      )
                    : Text(owner, {
                        text: () => formatGestureText(entry(), props.stage()),
                        color: fixed(color4f(INK)),
                        fontSize: fixed(14),
                        fontWeight: fixed(600),
                        maxLines: fixed(1),
                      }),
              }),
            ),
          ),
      }),
      // 9. Controls overlay (faded via native barsAlphaSlot Tween)
      outgoingControls(false),
      Show({
        when: () => controlsMounted() && !isLiveOffline(),
        children: (cs) =>
          PlayerControls(cs, {
            slide,
            stage: props.stage,
            controls: props.controls,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            width: stageW,
            height: stageH,
            windowWidth,
            localSafeArea: localSafe,
            flightSlots,
            playbackSlot: playbackSlot.handle,
            onBarHeight: (bar, height) => (bar === 'header' ? headerHeight : footerHeight)(height),
            onScrimHeightsChange: (topH, botH, baseBottom) => {
              topScrimHeightSig(topH);
              bottomScrimHeightSig(botH);
              bottomBaseInsetSig(baseBottom);
            },
            scrubSlot: scrubSlot.handle,
            barsAlphaSlot: transition ? targetAlpha.handle : barsAlphaSlot.handle,
            interactive: props.controls.controlsVisible,
            onBack: handleBack,
            onOpenDrawer: handleOpenDrawer,
            onAction: dispatchAction,
          }),
      }),
      outgoingControls(true),
      // The track is shared by both layouts. Its hit rect, paint and preview
      // follow the same inset and slide, above both endpoint gradients.
      Show({
        when: () =>
          controlsMounted() &&
          !props.stage().live &&
          !(
            props.stage().fullscreen &&
            !props.stage().pip &&
            stageW() > stageH() &&
            props.controls.locked()
          ),
        children: (ts) => {
          ts.onCleanup(() => {
            timelineHeight(0);
            scrubSlot.set(-1);
          });
          return Column(
            ts,
            {
              width: '100%',
              style: fixed<TaffyStyle>({
                position: t.Position.Absolute,
                inset: {
                  left: t.LengthPercentageAuto.length(0),
                  bottom: t.LengthPercentageAuto.length(0),
                },
              }),
              attach: (node) => observeNodeLayout(node, (box) => timelineHeight(box.height)),
              padding: () => {
                const safe = localSafe(),
                  metrics = timelineSpacing();
                return {
                  left: safe.left + metrics.padX,
                  right: safe.right + metrics.padX,
                  bottom: HIT_TARGET_MIN + Math.max(safe.bottom, metrics.baseBottom),
                };
              },
              visual: () => ({
                clip: ClipScope.None,
                hit: props.controls.controlsVisible()
                  ? HitMode.PassThroughSelf
                  : HitMode.IgnoreSubtree,
                transform: slide.bottomSlideSlot.handle,
                layer: { opacity: barsAlphaSlot.handle },
              }),
            },
            LimNode(
              {
                style: fixed<TaffyStyle>({
                  flexShrink: 0,
                  size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
                }),
                visual: fixed({
                  hit: HitMode.PassThroughSelf,
                  clip: ClipScope.None,
                  transform: flightSlots.bottomStartShiftSlot,
                }),
              },
              PlayerTimeline(ts, {
                stage: props.stage,
                controls: props.controls,
                width: '100%',
                fallbackWidth: () =>
                  Math.max(
                    1,
                    stageW() - localSafe().left - localSafe().right - 2 * timelineSpacing().padX,
                  ),
                interactions: props.interactions,
                reduced: props.reduced,
                playbackSlot: playbackSlot.handle,
                scrubSlot: scrubSlot.handle,
                widthDeltaSlot: flightSlots.contentWidthDeltaSlot,
                dpr,
                dark: () => props.palette().dark,
                stageWidth: stageW,
                onAction: dispatchAction,
              }),
            ),
          );
        },
      }),
      // 10. Auto-next countdown floating card (160 ms fade-in/out)
      Show({
        when: () => (nextFits() ? autoNextFade.mounted() : null),
        children: (ns, nextInfo) => {
          const autoNextW = signal<number>(0);
          const autoNextH = signal<number>(cardHeight);
          let stopActions: (() => void) | undefined;
          ns.onCleanup(() => stopActions?.());
          let unobserveAutoNext: (() => void) | undefined;
          const cleanupAutoNextObserver = (): void => {
            unobserveAutoNext?.();
            unobserveAutoNext = undefined;
          };
          ns.onCleanup(cleanupAutoNextObserver);

          return LimNode(
            {
              style: computed<TaffyStyle>(() => ({
                position: t.Position.Absolute,
                inset: {
                  right: t.LengthPercentageAuto.length(localSafe().right + 18),
                  bottom: t.LengthPercentageAuto.length(cardBottom()),
                },
                maxSize: { width: t.Dimension.length(nextAvailable()) },
              })),
              visual: () => ({
                hit: activeAutoNext() !== null ? HitMode.PassThroughSelf : HitMode.IgnoreSubtree,
                clip: ClipScope.None,
                transform: bottomRightShift.handle,
                layer: { opacity: autoNextFade.opacitySlot },
              }),
              onMountNode: (handle) => {
                cleanupAutoNextObserver();
                unobserveAutoNext = observeNodeLayout(handle, (box) => {
                  if (box.width > 0 && Math.abs(untrack(autoNextW) - box.width) > 0.25) {
                    autoNextW(box.width);
                  }
                  if (box.height > 0 && Math.abs(untrack(autoNextH) - box.height) > 0.25) {
                    autoNextH(box.height);
                  }
                });
              },
              onUnmountNode: cleanupAutoNextObserver,
            },
            ElevationShadow(ns, {
              level: fixed('large'),
              dark: () => props.palette().dark,
              dpr,
              width: autoNextW,
              height: autoNextH,
              radius: fixed(12),
            }),
            Row(
              ns,
              {
                align: 'center',
                height: cardHeight,
                gap: 8,
                padding: { right: 11.4, left: 15.4 },
                style: computed<TaffyStyle>(() => ({
                  maxSize: { width: t.Dimension.length(nextAvailable()) },
                })),
                visual: () =>
                  darkCardVisual(
                    12,
                    PANEL,
                    0.95,
                    activeAutoNext() !== null ? HitMode.PassThroughSelf : HitMode.IgnoreSubtree,
                  ),
              },
              Text(ns, {
                text: () => `即将播放：${nextInfo().title} (${nextInfo().seconds}s)`,
                color: fixed(color4f(INK)),
                fontSize: fixed(13),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
              }),
              LimNode(
                {
                  style: fixed<TaffyStyle>({
                    display: t.Display.Flex,
                    flexDirection: t.FlexDirection.Row,
                    alignItems: t.AlignItems.Center,
                    flexShrink: 0,
                    gap: { width: t.LengthPercentage.length(8) },
                  }),
                  onMountNode: (h) => {
                    stopActions = observeNodeLayout(h, (box) => actionsWidth(box.width));
                  },
                  onUnmountNode: () => stopActions?.(),
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                Button(ns, {
                  variant: 'primary',
                  label: fixed('立即播放'),
                  minHitHeight: HIT_TARGET_MIN,
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: () => dispatchAction({ kind: 'playerAction', op: 'confirmAutoNext' }),
                }),
                Button(ns, {
                  variant: 'secondary',
                  label: fixed('取消'),
                  minHitHeight: HIT_TARGET_MIN,
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: () => dispatchAction({ kind: 'playerAction', op: 'cancelAutoNext' }),
                }),
              ),
            ),
          );
        },
      }),
    ),
    // 8. Pause center glass badge (universal GlassSurface + native bindGlassLensMotion; un-isolated)
    PauseCenterBadge(scope, {
      dark: () => props.palette().dark,
      stage: props.stage,
      controls: props.controls,
      width: stageW,
      height: stageH,
      windowWidth,
      dpr,
      glassMode,
      interactions: props.interactions,
      reduced: props.reduced,
      onAction: dispatchAction,
    }),
    // 11. Live offline state (with accessible top-left back button)
    Show({
      when: isLiveOffline,
      children: (os) =>
        LimNode(
          {
            style: absFillStyle,
            visual: fixed({
              hit: HitMode.SelfOnly,
              underlay: [{ op: 'shape', paint: { color: color4f(BASE, 0.92) } }],
            }),
          },
          LimNode(
            {
              style: computed<TaffyStyle>(() => ({
                position: t.Position.Absolute,
                inset: {
                  left: t.LengthPercentageAuto.length(Math.max(12, localSafe().left + 8)),
                  top: t.LengthPercentageAuto.length(Math.max(8, localSafe().top + 4)),
                },
              })),
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Button(os, {
              variant: 'ghost',
              icon: fixed('back'),
              color: fixed(INK),
              a11yLabel: fixed('返回'),
              minHitHeight: HIT_TARGET_MIN,
              style: fixed({
                minSize: {
                  width: t.Dimension.length(HIT_TARGET_MIN),
                  height: t.Dimension.length(HIT_TARGET_MIN),
                },
              }),
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onClick: handleBack,
            }),
          ),
          Column(
            os,
            {
              align: 'center',
              justify: 'center',
              gap: 14,
              padding: 20,
              style: absFillStyle,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Text(os, {
              text: fixed('当前主播未开播'),
              color: fixed(color4f(INK)),
              fontSize: fixed(15),
              fontWeight: fixed(600),
              maxLines: fixed(1),
            }),
            Row(
              os,
              { align: 'center', gap: 10 },
              Button(os, {
                variant: 'primary',
                label: fixed('刷新状态'),
                minHitHeight: HIT_TARGET_MIN,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                onClick: handleRetry,
              }),
              Show({
                when: () => props.onAuthorClick !== undefined,
                children: (as) =>
                  Button(as, {
                    variant: 'secondary',
                    label: fixed('前往主播空间'),
                    minHitHeight: HIT_TARGET_MIN,
                    palette: props.palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    onClick: () => props.onAuthorClick?.(),
                  }),
              }),
            ),
          ),
        ),
    }),
    // 12. Playback error state
    Show({
      when: errorMessage,
      children: (es, msg) =>
        Column(
          es,
          {
            align: 'center',
            justify: 'center',
            gap: 14,
            padding: 24,
            style: absFillStyle,
            visual: fixed({
              hit: HitMode.SelfOnly,
              underlay: [{ op: 'shape', paint: { color: color4f(BASE, 0.86) } }],
            }),
          },
          Text(es, {
            text: msg,
            color: fixed(color4f(INK)),
            fontSize: fixed(14),
            align: fixed('center'),
            maxLines: fixed(3),
            ellipsis: fixed(true),
          }),
          Row(
            es,
            { align: 'center', gap: 10, wrap: true, justify: 'center' },
            Button(es, {
              variant: 'primary',
              label: () => (props.stage().live ? '刷新流' : '重试'),
              minHitHeight: HIT_TARGET_MIN,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onClick: () => dispatchAction({ kind: 'playerAction', op: 'retry' }),
            }),
            Show({
              when: () => props.stage().live && props.stage().liveLines.length > 1,
              children: (as) => {
                const nextIdx = computed(
                  () =>
                    (props.stage().liveLineIndex + 1) % Math.max(1, props.stage().liveLines.length),
                );
                return Button(as, {
                  variant: 'secondary',
                  label: () => `切换至${formatLiveLineLabel(props.stage().liveLines, nextIdx())}`,
                  minHitHeight: HIT_TARGET_MIN,
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: () =>
                    dispatchAction({
                      kind: 'playerAction',
                      op: 'setLine',
                      index: untrack(nextIdx),
                    }),
                });
              },
            }),
            Show({
              when: () => props.stage().fullscreen,
              children: (xs) =>
                Button(xs, {
                  variant: 'secondary',
                  label: fixed('退出全屏'),
                  minHitHeight: HIT_TARGET_MIN,
                  palette: props.palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: () => dispatchAction({ kind: 'playerAction', op: 'toggleFullscreen' }),
                }),
            }),
          ),
        ),
    }),
  );
}
