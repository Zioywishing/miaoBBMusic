import {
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
  Show,
  computed,
  createSlot,
  fixed,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { GlassSurface, type GlassSurfaceMode } from '../../components/GlassSurface';
import { ElevationShadow } from '../../components/ElevationShadow';
import type { PlayerStageProjection } from '../../contracts/player';
import { clampGlassDpr, type GlassBackdropSlots } from '../../native/glass';
import { bindGlassLensMotion, type GlassLensMotionSpec } from '../../native/glassMotion';
import { createScalarTweenController } from '../../native/motion';
import type { PlayerActionIntent } from '../../native/uiIntents';
import type { PlayerControlsStore } from '../../stores/player/controls';
import { DURATION } from '../../theme/motion';
import { NARROW_BREAKPOINT, color4f } from '../../theme/tokens';

export interface PauseCenterBadgeProps {
  readonly stage: Accessor<Pick<PlayerStageProjection, 'fullscreen' | 'audioOnly' | 'videoReady'>>;
  readonly dark: Accessor<boolean>;
  readonly controls: Pick<PlayerControlsStore, 'pauseBadgeActive'>;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly windowWidth?: Accessor<number> | undefined;
  readonly dpr?: Accessor<number> | undefined;
  readonly glassMode?: Accessor<GlassSurfaceMode> | undefined;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onAction: (intent: PlayerActionIntent) => void;
}

const INK = '#f2f3f5';
const BASE = '#0e0f12';
/** Exact `6d8dfca:src/controls.rs:364-370` pause center badge diameter formula. */
export function computePauseBadgeDiameter(
  windowWidth: number,
  stageWidth: number,
  stageHeight: number,
  fullscreen: boolean,
): number {
  const vw = Number.isFinite(windowWidth) ? Math.max(0, windowWidth) : 0;
  const sw = Number.isFinite(stageWidth) ? Math.max(0, stageWidth) : 0;
  const sh = Number.isFinite(stageHeight) ? Math.max(0, stageHeight) : 0;
  const base = vw <= NARROW_BREAKPOINT ? (fullscreen ? 72 : 60) : fullscreen ? 88 : 76;
  return Math.max(1, Math.min(base, sw * 0.44, sh * 0.44));
}

/**
 * Center pause glass badge using universal `GlassSurface` (`SaveLayerSpec::backdrop`) +
 * native `bindGlassLensMotion` (`320 ms` bidirectional back spring, window-width diameter,
 * `GlassSpace(dpr)` alignment, fullscreen center tracking).
 */
export function PauseCenterBadge(scope: Scope, props: PauseCenterBadgeProps): LimChild {
  const t = taffy();
  const stageW = computed(() => Math.max(0, props.width()));
  const stageH = computed(() => Math.max(0, props.height()));
  const winW = computed(() =>
    Math.max(0, props.windowWidth !== undefined ? props.windowWidth() : stageW()),
  );
  const dpr = computed(() => clampGlassDpr(props.dpr !== undefined ? props.dpr() : 1));
  const glassMode = computed<GlassSurfaceMode>(() =>
    props.glassMode !== undefined ? props.glassMode() : 'liquid',
  );

  const diameter = computed(() =>
    computePauseBadgeDiameter(winW(), stageW(), stageH(), props.stage().fullscreen),
  );

  // `6d8dfca:src/app/overlay_motion.rs:105-123`: hold `mounted = max(prev, target)` throughout
  // fullscreen transition flight so GlassSurface & center box never prematurely shrink then jump.
  const mountedDiameterSig = signal<number>(untrack(diameter));
  const flightSettleSlot = createSlot(scope, SlotKind.Scalar, 1);
  const flightSettleTween = createScalarTweenController(scope, flightSettleSlot.handle, {
    initial: 1,
    curve: 'linear',
    durationSecs: DURATION.spatial / 1000,
  });
  let lastFullscreen = untrack(() => props.stage().fullscreen);
  let flightSizingActive = false;

  const envelopeSide = computed(() => {
    const d = mountedDiameterSig();
    const scale = dpr();
    const edge = Math.ceil(d * 1.08 * scale) + 8;
    return edge / scale;
  });

  const shouldShow = props.controls.pauseBadgeActive;
  const hasVideo = computed(() => {
    const st = props.stage();
    return st.videoReady && !st.audioOnly;
  });

  const mounted = signal(untrack(shouldShow));
  const exitTimerSlot = createSlot(scope, SlotKind.Scalar, untrack(shouldShow) ? 1 : 0);
  const exitTimerTween = createScalarTweenController(scope, exitTimerSlot.handle, {
    initial: untrack(shouldShow) ? 1 : 0,
    curve: 'linear',
    durationSecs: DURATION.spatial / 1000,
  });

  watch(
    scope,
    () => [diameter(), props.stage().fullscreen, props.reduced()] as const,
    ([nextD, isFs, isReduced]) => {
      const fsChanged = isFs !== lastFullscreen;
      lastFullscreen = isFs;
      const prevMounted = untrack(mountedDiameterSig);
      if (isReduced || !untrack(mounted)) {
        flightSizingActive = false;
        flightSettleTween.snap(1);
        mountedDiameterSig(nextD);
        return;
      }
      if (fsChanged) {
        const held = Math.max(prevMounted, nextD);
        mountedDiameterSig(held);
        if (held > nextD + 1e-3) {
          flightSizingActive = true;
          flightSettleTween.start(
            1,
            {
              from: 0,
              durationSecs: DURATION.spatial / 1000,
              curve: 'linear',
              reducedMotion: false,
            },
            () => {
              flightSizingActive = false;
              mountedDiameterSig(untrack(diameter));
            },
          );
        } else {
          flightSizingActive = false;
          flightSettleTween.snap(1);
        }
        return;
      }
      if (flightSizingActive) {
        if (nextD > prevMounted) {
          mountedDiameterSig(nextD);
        }
        return;
      }
      mountedDiameterSig(nextD);
    },
    { equals: shallowArrayEqual },
  );

  watch(
    scope,
    () => [shouldShow(), props.reduced()] as const,
    ([visible, isReduced]) => {
      if (visible) {
        mounted(true);
        exitTimerTween.snap(1);
      } else if (untrack(mounted)) {
        if (isReduced) {
          exitTimerTween.snap(0);
          mounted(false);
          flightSizingActive = false;
          mountedDiameterSig(untrack(diameter));
        } else {
          exitTimerTween.start(
            0,
            {
              from: 1,
              durationSecs: DURATION.spatial / 1000,
              curve: 'linear',
              reducedMotion: false,
            },
            () => {
              if (!untrack(shouldShow)) {
                mounted(false);
                flightSizingActive = false;
                mountedDiameterSig(untrack(diameter));
              }
            },
          );
        }
      }
    },
    { equals: shallowArrayEqual },
  );

  return Show({
    when: mounted,
    children: (badgeScope) => {
      const initialD = untrack(mountedDiameterSig);
      const initialSide = untrack(envelopeSide);
      const initialHalf = initialSide * 0.5;
      const initialRad = initialD * 0.5;
      const initialShown = untrack(shouldShow);

      const translationSlot = createSlot(badgeScope, SlotKind.Matrix, skia().Matrix.identity());
      const shapeRectSlot = createSlot(badgeScope, SlotKind.Vec4, [
        initialHalf - initialRad,
        initialHalf - initialRad,
        initialD,
        initialD,
      ]);
      const opacitySlot = createSlot(badgeScope, SlotKind.Scalar, initialShown ? 1 : 0);
      const iconMatrixSlot = createSlot(badgeScope, SlotKind.Matrix, skia().Matrix.identity());
      const hitMatrixSlot = createSlot(badgeScope, SlotKind.Matrix, skia().Matrix.identity());

      const dynamicGlassSlots = signal<GlassBackdropSlots | null>(null);
      const dynamicSpaceScale = signal<number>(1);
      const dynamicPerformance = signal<boolean>(untrack(glassMode) === 'performance');

      const anchorNode = signal<NodeHandle | undefined>(undefined);
      const buildLensSpec = (): GlassLensMotionSpec => {
        const video = untrack(hasVideo);
        return {
          anchorNode: untrack(anchorNode),
          stageWidth: untrack(stageW),
          stageHeight: untrack(stageH),
          diameter: untrack(diameter),
          mountedDiameter: untrack(mountedDiameterSig),
          dpr: untrack(dpr),
          spaceScale: video ? untrack(dynamicSpaceScale) : 1,
          performance: video ? untrack(dynamicPerformance) : untrack(glassMode) === 'performance',
          shown: untrack(shouldShow),
          reduced: untrack(props.reduced),
          followStageFlight: true,
        };
      };

      const lensHandle = bindGlassLensMotion(
        badgeScope,
        {
          translationSlot: translationSlot.handle,
          shapeRectSlot: shapeRectSlot.handle,
          opacitySlot: opacitySlot.handle,
          iconMatrixSlot: iconMatrixSlot.handle,
          hitMatrixSlot: hitMatrixSlot.handle,
        },
        buildLensSpec(),
      );

      watch(
        badgeScope,
        () =>
          [
            stageW(),
            stageH(),
            diameter(),
            mountedDiameterSig(),
            envelopeSide(),
            dpr(),
            hasVideo(),
            dynamicSpaceScale(),
            dynamicPerformance(),
            dynamicGlassSlots(),
            shouldShow(),
            props.reduced(),
            anchorNode(),
          ] as const,
        () => {
          lensHandle.update(buildLensSpec(), untrack(hasVideo) ? untrack(dynamicGlassSlots) : null);
        },
        { immediate: true, equals: shallowArrayEqual },
      );

      const tap = useInteractive(badgeScope, props.interactions, {
        onClick: () => props.onAction({ kind: 'playerAction', op: 'toggle' }),
        trackPress: true,
        trackHover: false,
        a11y: { role: A11yRole.Button, label: '继续播放' },
      });

      const cell = { start: t.GridPlacement.line(1), end: t.GridPlacement.auto() };
      const layer = { position: t.Position.Relative, gridColumn: cell, gridRow: cell };
      const square = (side: number) => ({
        width: t.Dimension.length(side),
        height: t.Dimension.length(side),
      });
      const plateStyle = computed<TaffyStyle>(() => ({ ...layer, size: square(envelopeSide()) }));
      const badgeStyle = computed<TaffyStyle>(() => ({
        ...layer,
        size: square(mountedDiameterSig()),
      }));
      const foreground = fixed<VisualSpec>({
        hit: HitMode.IgnoreSubtree,
        transform: iconMatrixSlot.handle,
        layer: { opacity: opacitySlot.handle },
      });
      const bar = () =>
        LimNode({
          style: () => ({
            flexShrink: 0,
            size: {
              width: t.Dimension.length(mountedDiameterSig() * 0.09),
              height: t.Dimension.length(mountedDiameterSig() * 0.36),
            },
          }),
          visual: () => ({
            hit: HitMode.IgnoreSubtree,
            shape: { kind: 'SelfRRect', radius: (mountedDiameterSig() * 0.09) / 2 },
            content: [{ op: 'shape', paint: { color: color4f(INK), antiAlias: true } }],
          }),
        });
      return LimNode(
        {
          style: fixed<TaffyStyle>({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              top: t.LengthPercentageAuto.length(0),
            },
            size: { width: t.Dimension.percent(1), height: t.Dimension.percent(1) },
            display: t.Display.Flex,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
          }),
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        LimNode(
          {
            style: () => ({
              display: t.Display.Grid,
              flexShrink: 0,
              size: square(envelopeSide()),
              gridTemplateColumns: [t.TrackSizing.fr(1)],
              gridTemplateRows: [t.TrackSizing.fr(1)],
              alignItems: t.AlignItems.Center,
              justifyItems: t.AlignItems.Center,
            }),
            onMountNode: (h) => anchorNode(h),
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: hasVideo,
            children: (glassScope) =>
              GlassSurface(glassScope, {
                mode: glassMode,
                dpr,
                light: fixed(false),
                dark: props.dark,
                shadow: fixed(false),
                width: envelopeSide,
                height: envelopeSide,
                radius: () => mountedDiameterSig() / 2,
                style: plateStyle,
                dynamic: {
                  translationSlot: translationSlot.handle,
                  shapeRectSlot: shapeRectSlot.handle,
                  opacitySlot: opacitySlot.handle,
                  envelopeWidth: envelopeSide,
                  envelopeHeight: envelopeSide,
                  rimWidthDp: 2,
                  onSlotsChange: (slots, info) => {
                    dynamicSpaceScale(info.spaceScale);
                    dynamicPerformance(info.effectiveMode === 'performance');
                    dynamicGlassSlots(slots);
                  },
                },
              }),
            fallback: () =>
              LimNode({
                style: plateStyle,
                visual: fixed<VisualSpec>({
                  hit: HitMode.IgnoreSubtree,
                  transform: translationSlot.handle,
                  shape: { kind: 'SlotRRect', rect: shapeRectSlot.handle },
                  layer: { opacity: opacitySlot.handle },
                  content: [
                    { op: 'shape', paint: { color: color4f(BASE, 0.42), antiAlias: true } },
                    {
                      op: 'shape',
                      geometry: { kind: 'SlotRRect', rect: shapeRectSlot.handle, inset: 0.5 },
                      paint: {
                        style: 'Stroke',
                        strokeWidth: 1,
                        color: color4f('#ffffff', 0.35),
                        antiAlias: true,
                      },
                    },
                  ],
                }),
              }),
          }),
          LimNode(
            { style: badgeStyle, visual: foreground },
            ElevationShadow(badgeScope, {
              level: fixed('small'),
              dark: props.dark,
              dpr,
              width: mountedDiameterSig,
              height: mountedDiameterSig,
              radius: () => mountedDiameterSig() / 2,
            }),
          ),
          LimNode(
            {
              style: () => ({
                ...badgeStyle(),
                display: t.Display.Flex,
                flexDirection: t.FlexDirection.Row,
                alignItems: t.AlignItems.Center,
                justifyContent: t.JustifyContent.Center,
                gap: { width: t.LengthPercentage.length(mountedDiameterSig() * 0.11) },
              }),
              visual: foreground,
            },
            bar(),
            bar(),
          ),
          LimNode({
            style: badgeStyle,
            visual: () => ({
              hit: shouldShow() ? HitMode.SelfOnly : HitMode.IgnoreSubtree,
              transform: hitMatrixSlot.handle,
              shape: { kind: 'SelfRRect', radius: mountedDiameterSig() / 2 },
            }),
            attach: tap.attach,
          }),
        ),
      );
    },
  });
}
