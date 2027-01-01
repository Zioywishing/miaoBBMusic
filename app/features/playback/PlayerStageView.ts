/**
 * Pure TS Signals native player stage (`PlayerStageView`).
 *
 * Binds decoupled video/danmaku/subtitle/gesture nodes to Rust `StageSurfaceStore` via
 * `hostStageSurface().bindStage(...)`, drives control-bar opacity & subtitle avoidance height
 * synchronously through a native `lim-motion` Tween writing to `barsAlphaSlot` (zero per-frame
 * JS re-entry), and stacks poster/audio-only fallback, live offline state, independent buffering
 * spinner, playback error state, auto-next countdown, 2.0× boost badge, gesture HUD,
 * `GestureOverlay`, `PauseCenterBadge`, and `PlayerControls`.
 */

import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  taffy,
  type NodeHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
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
import { Column, Row } from '../../components/Flex';
import type { GlassSurfaceMode } from '../../components/GlassSurface';
import { Icon } from '../../components/Icon';
import { Image } from '../../components/Image';
import { Spinner } from '../../components/Spinner';
import { Text } from '../../components/Text';
import type { DrawerSectionId } from '../../contracts/drawer';
import type { GestureHudProjection, PlayerStageProjection } from '../../contracts/player';
import type { WindowSafeInsets } from '../../contracts/window';
import { createScalarTweenController } from '../../native/motion';
import { hostStageSurface, type StageSurfaceSpec } from '../../native/stageSurface';
import { emitUiIntent, type PlayerActionIntent } from '../../native/uiIntents';
import type { PlayerControlsStore } from '../../stores/player/controls';
import { DURATION } from '../../theme/motion';
import { HIT_TARGET_MIN, RADIUS, color4f, type ThemePalette } from '../../theme/tokens';
import { formatDurationMs } from '../../utils/format';
import { GestureOverlay } from './GestureOverlay';
import {
  PauseCenterBadge,
  PlayerControls,
  formatLiveLineLabel,
  type PlayerControlsFlightSlots,
} from './PlayerControls';
import { resolveChapterTitle } from './PlayerTimeline';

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

function formatDeltaClock(deltaMs: number): string {
  const secs = Math.round(deltaMs / 1000);
  const abs = Math.abs(secs);
  const sign = secs < 0 ? '-' : secs === 0 ? '±' : '+';
  const mins = Math.floor(abs / 60);
  const rem = abs % 60;
  return `${sign}${mins < 10 ? '0' : ''}${mins}:${rem < 10 ? '0' : ''}${rem}`;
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
  if (hud.mode === 'seek') {
    const target = Math.max(0, hud.targetMs ?? st.positionMs);
    const delta = hud.deltaMs !== undefined ? ` (${formatDeltaClock(hud.deltaMs)})` : '';
    return `${formatDurationMs(target)} / ${formatDurationMs(st.durationMs)}${delta}`;
  }
  if (hud.mode === 'volume') {
    const pct = Math.round(Math.max(0, Math.min(1, hud.value ?? st.volume)) * 100);
    return pct === 0 ? '音量 静音' : `音量 ${pct}%`;
  }
  if (hud.mode === 'brightness') {
    return `亮度 ${Math.round(Math.max(0, Math.min(1, hud.value ?? 1)) * 100)}%`;
  }
  if (hud.mode === 'doubleTapSeek') {
    const secs = Math.round((hud.deltaMs ?? 10_000) / 1000);
    return secs < 0 ? `快退 ${Math.abs(secs)} 秒` : `快进 ${secs} 秒`;
  }
  return st.paused ? '播放' : '暂停';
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
  const dpr = computed<number>(() => (props.dpr !== undefined ? props.dpr() : 1));
  const glassMode = computed<GlassSurfaceMode>(() =>
    props.glassMode !== undefined ? props.glassMode() : 'liquid',
  );

  const stageRectSlot = createSlot(scope, SlotKind.Vec4, [0, 0, untrack(stageW), untrack(stageH)]);
  const stageRadiusSlot = createSlot(scope, SlotKind.Scalar, untrack(stageRadius));
  const frameSlot = createSlot(scope, SlotKind.Image, null);
  const videoMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const colorRevSlot = createSlot(scope, SlotKind.Scalar, 0);
  const danmakuMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const subtitleMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());

  // Fullscreen-sync slots driven directly by Rust `StageSurfaceStore` (zero per-frame JS re-entry).
  const flightClipRectSlot = createSlot(scope, SlotKind.Vec4, [
    0,
    0,
    untrack(stageW),
    untrack(stageH),
  ]);
  const flightClipRadiusSlot = createSlot(scope, SlotKind.Scalar, untrack(stageRadius));
  const topScrimMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const bottomScrimMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const topStartShiftSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const topEndShiftSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const bottomStartShiftSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const bottomEndShiftSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const leftCenterShiftSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const spinnerShiftSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const titleClipRectSlot = createSlot(scope, SlotKind.Vec4, [
    0,
    0,
    untrack(stageW),
    HIT_TARGET_MIN,
  ]);

  const flightSlots: PlayerControlsFlightSlots = {
    topScrimMatrixSlot: topScrimMatrixSlot.handle,
    bottomScrimMatrixSlot: bottomScrimMatrixSlot.handle,
    topStartShiftSlot: topStartShiftSlot.handle,
    topEndShiftSlot: topEndShiftSlot.handle,
    bottomStartShiftSlot: bottomStartShiftSlot.handle,
    bottomEndShiftSlot: bottomEndShiftSlot.handle,
    leftCenterShiftSlot: leftCenterShiftSlot.handle,
    titleClipRectSlot: titleClipRectSlot.handle,
  };

  const topScrimHeightSig = signal<number>(80);
  const bottomScrimHeightSig = signal<number>(112);
  const topLeftReserveWidthSig = signal<number>(56);
  const topRightToolsWidthSig = signal<number>(56);

  const initialVisible = untrack(props.controls.controlsVisible);
  const barsAlphaSlot = createSlot(scope, SlotKind.Scalar, initialVisible ? 1 : 0);
  const barsAlphaTween = createScalarTweenController(scope, barsAlphaSlot.handle, {
    initial: initialVisible ? 1 : 0,
    curve: 'smooth',
    durationSecs: DURATION.standard / 1000,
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
            durationSecs: DURATION.standard / 1000,
            curve: 'smooth',
            reducedMotion: false,
          });
      } else if (isReduced) {
        barsAlphaTween.snap(0);
        controlsMounted(false);
      } else {
        barsAlphaTween.start(
          0,
          { durationSecs: DURATION.standard / 1000, curve: 'smooth', reducedMotion: false },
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
  const danmakuNodeSig = signal<NodeHandle | null>(null);
  const subtitleNodeSig = signal<NodeHandle | null>(null);
  const gestureNodeSig = signal<NodeHandle | null>(null);
  let stageBindingId: number | null = null;

  const buildStageSpec = (): StageSurfaceSpec => {
    const st = untrack(props.stage);
    return {
      stageRect: [0, 0, untrack(stageW), untrack(stageH)],
      radius: untrack(stageRadius),
      aspect: st.aspectRatio,
      mirror: st.mirrorHorizontal,
      active: st.active,
      audioOnly: st.audioOnly,
      topScrimHeight: untrack(topScrimHeightSig),
      bottomScrimHeight: untrack(bottomScrimHeightSig),
      topRightToolsWidth: untrack(topRightToolsWidthSig),
      topLeftReserveWidth: untrack(topLeftReserveWidthSig),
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
    () =>
      [
        clipNodeSig(),
        videoNodeSig(),
        danmakuNodeSig(),
        subtitleNodeSig(),
        gestureNodeSig(),
      ] as const,
    ([clipNode, videoNode, danmakuNode, subtitleNode, gestureNode]) => {
      if (!clipNode || !videoNode || !danmakuNode || !subtitleNode || !gestureNode) {
        unbindStage();
        return;
      }
      if (stageBindingId !== null) return;
      const surface = hostStageSurface();
      if (surface === null) return;
      stageBindingId = surface.bindStage(
        { clipNode, videoNode, danmakuNode, subtitleNode, gestureNode },
        {
          stageRectSlot: stageRectSlot.handle,
          stageRadiusSlot: stageRadiusSlot.handle,
          frameSlot: frameSlot.handle,
          videoMatrixSlot: videoMatrixSlot.handle,
          colorRevSlot: colorRevSlot.handle,
          danmakuMatrixSlot: danmakuMatrixSlot.handle,
          subtitleMatrixSlot: subtitleMatrixSlot.handle,
          barsAlphaSlot: barsAlphaSlot.handle,
          flightClipRectSlot: flightClipRectSlot.handle,
          flightClipRadiusSlot: flightClipRadiusSlot.handle,
          topScrimMatrixSlot: topScrimMatrixSlot.handle,
          bottomScrimMatrixSlot: bottomScrimMatrixSlot.handle,
          topStartShiftSlot: topStartShiftSlot.handle,
          topEndShiftSlot: topEndShiftSlot.handle,
          bottomStartShiftSlot: bottomStartShiftSlot.handle,
          bottomEndShiftSlot: bottomEndShiftSlot.handle,
          leftCenterShiftSlot: leftCenterShiftSlot.handle,
          spinnerShiftSlot: spinnerShiftSlot.handle,
          titleClipRectSlot: titleClipRectSlot.handle,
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
      return [
        stageW(),
        stageH(),
        stageRadius(),
        st.aspectRatio,
        st.mirrorHorizontal,
        st.active,
        st.audioOnly,
        topScrimHeightSig(),
        bottomScrimHeightSig(),
        topLeftReserveWidthSig(),
        topRightToolsWidthSig(),
      ] as const;
    },
    ([w, h, r, _asp, _mir, _act, _ao, _th, _bh, leftRes, rightTools]) => {
      flightClipRectSlot.set([0, 0, w, h]);
      flightClipRadiusSlot.set(r);
      titleClipRectSlot.set([0, 0, Math.max(0, w - leftRes - rightTools), HIT_TARGET_MIN]);
      if (stageBindingId !== null)
        hostStageSurface()?.updateStage(stageBindingId, buildStageSpec());
    },
    { equals: shallowArrayEqual },
  );

  const dispatchAction = (intent: PlayerActionIntent): void => {
    if (props.onAction !== undefined) props.onAction(intent);
    else emitUiIntent(intent);
  };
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

  const isLiveOffline = computed(() => {
    const st = props.stage();
    return st.live && !st.liveOnline && (st.error === null || st.error.length === 0);
  });
  const showPoster = computed(() => {
    const st = props.stage();
    return !isLiveOffline() && st.posterAsset.length > 0 && (st.audioOnly || !st.videoReady);
  });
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
  const activeAutoNext = computed(() => {
    const st = props.stage();
    return !st.live &&
      !st.pip &&
      !props.controls.locked() &&
      st.autoNext !== null &&
      st.autoNext.seconds > 0
      ? st.autoNext
      : null;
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
    // 1. Native decoupled video / danmaku / subtitle stack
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
      LimNode({
        style: absFillStyle,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
        onMountNode: (h) => danmakuNodeSig(h),
        onUnmountNode: () => danmakuNodeSig(null),
      }),
      LimNode({
        style: absFillStyle,
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
        onMountNode: (h) => subtitleNodeSig(h),
        onUnmountNode: () => subtitleNodeSig(null),
      }),
    ),
    // 2. Poster & audio-only fallback layer
    Show({
      when: showPoster,
      children: (posterScope) =>
        LimNode(
          { style: absFillStyle, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
          Image(posterScope, {
            assetKey: () => props.stage().posterAsset,
            mediaKey: () => props.stage().mediaKey ?? props.mediaKey?.() ?? '',
            role: fixed('cover'),
            width: stageW,
            height: stageH,
            radius: stageRadius,
            fit: fixed('contain'),
          }),
          Show({
            when: () => props.stage().audioFocus,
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
        ),
    }),
    // 3. Gesture overlay (above video/poster, below controls)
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
    // 4-10. Controls & HUD container clipped seamlessly to `flight_rect` via `SlotRRect`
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
      // 4. Independent buffering spinner (NEVER flashes controls)
      Show({
        when: showSpinner,
        children: (spinScope) =>
          Column(
            spinScope,
            {
              align: 'center',
              style: topBandStyle(() => Math.max(12, Math.min(40, stageH() * 0.1))),
              visual: fixed({ hit: HitMode.IgnoreSubtree, transform: spinnerShiftSlot.handle }),
            },
            Spinner(spinScope, {
              size: fixed(24),
              strokeWidth: fixed(2.2),
              color: fixed(color4f(INK, 0.88)),
              palette: props.palette,
              active: showSpinner,
              reduced: props.reduced,
            }),
          ),
      }),
      // 5. 2.0x boost badge
      Show({
        when: props.controls.boostActive,
        children: (boostScope) =>
          Row(
            boostScope,
            {
              justify: 'center',
              style: topBandStyle(() => Math.max(14, localSafe().top + 14)),
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Row(
              boostScope,
              {
                align: 'center',
                height: 32,
                padding: { left: 14, right: 14 },
                visual: fixed(darkCardVisual(RADIUS.pill, HUD, 0.88)),
              },
              Text(boostScope, {
                text: fixed('▸▸ 2.0x 快进中'),
                color: fixed(color4f(INK)),
                fontSize: fixed(13),
                fontWeight: fixed(600),
                maxLines: fixed(1),
              }),
            ),
          ),
      }),
      // 6. Live notice pill
      Show({
        when: () =>
          !props.controls.locked() && props.stage().live ? props.stage().liveNotice : null,
        children: (ns, notice) =>
          Row(
            ns,
            {
              justify: 'center',
              style: topBandStyle(() => Math.max(12, localSafe().top + 10)),
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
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
      // 7. Gesture HUD overlay
      Show({
        when: activeGestureHud,
        children: (hs, hud) =>
          Row(
            hs,
            {
              justify: 'center',
              style: topBandStyle(() => Math.max(48, stageH() * 0.28)),
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Column(
              hs,
              {
                align: 'center',
                gap: 6,
                padding: { top: 10, right: 16, bottom: 10, left: 16 },
                visual: fixed(darkCardVisual(12, PANEL, 0.9)),
              },
              Text(hs, {
                text: () => formatGestureText(hud(), props.stage()),
                color: fixed(color4f(INK)),
                fontSize: fixed(14),
                fontWeight: fixed(600),
                maxLines: fixed(1),
              }),
              Show({
                when: () => {
                  const h = hud();
                  if (h.mode !== 'seek') return null;
                  const title = resolveChapterTitle(
                    props.stage().chapters,
                    h.targetMs ?? props.stage().positionMs,
                  );
                  return title.length > 0 ? title : null;
                },
                children: (cs, chTitle) =>
                  Text(cs, {
                    text: chTitle,
                    color: fixed(color4f(INK, 0.72)),
                    fontSize: fixed(12),
                    maxLines: fixed(1),
                    ellipsis: fixed(true),
                  }),
              }),
            ),
          ),
      }),
      // 9. Controls overlay (faded via native barsAlphaSlot Tween)
      Show({
        when: () => controlsMounted() && !isLiveOffline(),
        children: (cs) =>
          PlayerControls(cs, {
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
            onScrimHeightsChange: (topH, botH) => {
              topScrimHeightSig(topH);
              bottomScrimHeightSig(botH);
            },
            onHeaderMetricsChange: (leftRes, rightTools) => {
              topLeftReserveWidthSig(leftRes);
              topRightToolsWidthSig(rightTools);
            },
            barsAlphaSlot: barsAlphaSlot.handle,
            interactive: props.controls.controlsVisible,
            onBack: handleBack,
            onOpenDrawer: handleOpenDrawer,
            onAction: dispatchAction,
          }),
      }),
      // 10. Auto-next countdown floating card
      Show({
        when: activeAutoNext,
        children: (ns, nextInfo) =>
          Row(
            ns,
            {
              align: 'center',
              gap: 10,
              padding: { top: 8, right: 12, bottom: 8, left: 14 },
              style: computed<TaffyStyle>(() => ({
                position: t.Position.Absolute,
                inset: {
                  right: t.LengthPercentageAuto.length(Math.max(16, localSafe().right + 16)),
                  bottom: t.LengthPercentageAuto.length(Math.max(116, localSafe().bottom + 116)),
                },
                maxSize: { width: t.Dimension.length(Math.max(220, stageW() - 32)) },
              })),
              visual: fixed(darkCardVisual(12, PANEL, 0.95, HitMode.SelfOnly)),
            },
            Text(ns, {
              text: () => `即将播放：${nextInfo().title} (${nextInfo().seconds}s)`,
              color: fixed(color4f(INK)),
              fontSize: fixed(13),
              maxLines: fixed(1),
              ellipsis: fixed(true),
              style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
            }),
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
      }),
    ),
    // 8. Pause center glass badge (universal GlassSurface + native bindGlassLensMotion; un-isolated)
    PauseCenterBadge(scope, {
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
