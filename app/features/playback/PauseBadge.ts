import { HitMode, SlotKind, skia, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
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
import { tryTransitionInputs } from '../../native/transition';
import { bindPauseMotion } from './pauseMotion';
import { observeWorldRect } from '../../native/layoutMeasure';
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
 * retained numeric mapping (`320 ms` bidirectional back spring, window-width diameter,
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
  const flight = tryTransitionInputs();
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
  const phase = createSlot(scope, SlotKind.Scalar, 0);
  const presence = createScalarTweenController(scope, phase.handle, {
    initial: 0,
    curve: 'linear',
    durationSecs: DURATION.spatial / 1000,
  });

  // The projection may be flushed before the transition declaration. Retain
  // the previous envelope across that boundary so the glass keeps the same
  // local origin, including the half-pixel phase of its centered stroke.
  let wasFullscreen = untrack(props.stage).fullscreen;
  let sourceDiameter = untrack(diameter);
  watch(
    scope,
    () =>
      [
        diameter(),
        flight?.fullscreenActive() === true,
        props.reduced(),
        props.stage().fullscreen,
      ] as const,
    ([next, active, reduced, fullscreen]) => {
      if (fullscreen !== wasFullscreen) {
        sourceDiameter = untrack(mountedDiameterSig);
        wasFullscreen = fullscreen;
      }
      mountedDiameterSig(
        active && !reduced && untrack(mounted)
          ? Math.max(next, sourceDiameter, untrack(mountedDiameterSig))
          : next,
      );
    },
    { equals: shallowArrayEqual },
  );

  const reveal = (visible: boolean, isReduced: boolean) => {
    if (visible) mounted(true);
    const target = visible ? 1 : 0;
    const settle = () => {
      if (!untrack(shouldShow)) {
        mounted(false);

        mountedDiameterSig(untrack(diameter));
      }
    };
    const distance = Math.abs(phase.get() - target);
    if (isReduced || distance === 0) {
      presence.snap(target);
      settle();
    } else {
      presence.start(
        target,
        {
          curve: 'linear',
          durationSecs: (DURATION.spatial / 1000) * distance,
          reducedMotion: false,
        },
        settle,
      );
    }
  };
  flight?.onRetarget(scope, () => {
    if (presence.isActive()) reveal(untrack(shouldShow), untrack(props.reduced));
  });
  watch(
    scope,
    () => [shouldShow(), props.reduced()] as const,
    ([visible, isReduced]) => reveal(visible, isReduced),
    { immediate: true, equals: shallowArrayEqual },
  );

  return Show({
    when: mounted,
    children: (badgeScope) => {
      // Keep the initial rounded-rect paths for this badge lifetime. Scaling
      // rebuilt bars back to the same width changes corner antialiasing.
      const initialD = untrack(mountedDiameterSig);
      const initialSide = untrack(envelopeSide);
      const initialHalf = initialSide * 0.5;
      const initialRad = initialD * 0.5;

      const translationSlot = createSlot(badgeScope, SlotKind.Matrix, skia().Matrix.identity());
      const shapeRectSlot = createSlot(badgeScope, SlotKind.Vec4, [
        initialHalf - initialRad,
        initialHalf - initialRad,
        initialD,
        initialD,
      ]);
      const opacitySlot = createSlot(badgeScope, SlotKind.Scalar, phase.get());
      const iconMatrixSlot = createSlot(badgeScope, SlotKind.Matrix, skia().Matrix.identity());
      const hitMatrixSlot = createSlot(badgeScope, SlotKind.Matrix, skia().Matrix.identity());

      const dynamicGlassSlots = signal<GlassBackdropSlots | null>(null);
      const dynamicSpaceScale = signal<number>(1);
      const dynamicPerformance = signal<boolean>(untrack(glassMode) === 'performance');

      const anchor = signal<readonly [number, number]>([0, 0]);
      let stop: (() => void) | undefined;
      badgeScope.onCleanup(() => stop?.());
      bindPauseMotion(badgeScope, {
        phase: phase.handle,
        diameter,
        mounted: mountedDiameterSig,
        side: envelopeSide,
        glass: () => (hasVideo() ? dynamicGlassSlots() : null),
        performance: dynamicPerformance,
        spaceScale: () => (hasVideo() ? dynamicSpaceScale() : 1),
        anchor,
        stageSize: () => [stageW(), stageH()],
        translation: translationSlot.handle,
        icon: iconMatrixSlot.handle,
        iconSide: initialD,
        hit: hitMatrixSlot.handle,
        rect: shapeRectSlot.handle,
        opacity: opacitySlot.handle,
      });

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
              width: t.Dimension.length(initialD * 0.09),
              height: t.Dimension.length(initialD * 0.36),
            },
          }),
          visual: () => ({
            hit: HitMode.IgnoreSubtree,
            shape: { kind: 'SelfRRect', radius: (initialD * 0.09) / 2 },
            content: [{ op: 'shape', paint: { color: color4f(INK), antiAlias: true } }],
          }),
        });
      return LimNode(
        {
          // Keep the local basis at the stage origin. Otherwise a fullscreen
          // exit relocates the layout box and counter-translates the clip,
          // changing how the antialiased rim is rasterized on the first frame.
          style: computed<TaffyStyle>(() => ({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              top: t.LengthPercentageAuto.length(0),
            },
            size: square(envelopeSide()),
            display: t.Display.Flex,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
          })),
          onMountNode(h) {
            stop = observeWorldRect(h, (r) => anchor([r.x, r.y]));
          },
          onUnmountNode: () => stop?.(),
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
                  groupOpacitySlot: opacitySlot.handle,
                  uniformOwner: 'external',
                  rimPlacement: 'centered',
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
            // Scale the caster, never the shadow kernel or its dp offsets.
            { style: plateStyle, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
            ElevationShadow(badgeScope, {
              level: fixed('small'),
              dark: props.dark,
              dpr,
              width: envelopeSide,
              height: envelopeSide,
              rectSlot: shapeRectSlot.handle,
              transformSlot: translationSlot.handle,
              opacitySlot: opacitySlot.handle,
              spaceScale: () => (hasVideo() ? dynamicSpaceScale() : 1),
            }),
          ),
          LimNode(
            {
              style: () => ({
                ...layer,
                size: square(initialD),
                display: t.Display.Flex,
                flexDirection: t.FlexDirection.Row,
                alignItems: t.AlignItems.Center,
                justifyContent: t.JustifyContent.Center,
                gap: { width: t.LengthPercentage.length(initialD * 0.11) },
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
