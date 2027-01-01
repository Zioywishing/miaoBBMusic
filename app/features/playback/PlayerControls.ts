/**
 * Pure TS Signals playback controls overlay (`PlayerControls` + `PauseCenterBadge`).
 *
 * Enforces `docs/ui-guidelines.md`, `docs/motion-guidelines.md`, and `0.4.0` parity:
 * - True Taffy Flexbox outer `Column(width: 100%, height: 100%, justify: 'between')` with
 *   independent top/bottom scrim underlays and fullscreen-sync `Slot<Matrix>` bindings.
 * - Every interactive button / chip hit target is `>= 44 dp` (`HIT_TARGET_MIN`).
 * - VOD inline & fullscreen NEVER render prev/next buttons; only desktop PiP shows Next when `canNext`.
 * - Landscape fullscreen renders a `44 × 44 dp` (`12 dp` radius) silent lock button on the left
 *   positioned purely by Taffy Flexbox (never shown in portrait fullscreen).
 * - `PauseCenterBadge` uses universal `GlassSurface` (`SaveLayerSpec::backdrop`) + native
 *   `bindGlassLensMotion` (`320 ms` back spring, window-width diameter, `GlassSpace(dpr)`).
 */

import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  taffy,
  type DrawOp,
  type NodeHandle,
  type SlotHandle,
  type TaffyStyle,
  type Vec4,
  type VisualSpec,
} from '@lim/ui-core';
import {
  For,
  LimNode,
  Show,
  computed,
  createSlot,
  fixed,
  readProp,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { Column, Row, Spacer } from '../../components/Flex';
import { GlassSurface, type GlassSurfaceMode } from '../../components/GlassSurface';
import { Icon } from '../../components/Icon';
import type { IconName } from '../../components/icons/lucide';
import { Popover, computePopoverPlacement, type RectBox } from '../../components/Popover';
import { ScrollView } from '../../components/ScrollView';
import { Slider } from '../../components/Slider';
import { Text } from '../../components/Text';
import type { DrawerSectionId } from '../../contracts/drawer';
import type { PlayerStageProjection } from '../../contracts/player';
import type { WindowSafeInsets } from '../../contracts/window';
import { clampGlassDpr, type GlassBackdropSlots } from '../../native/glass';
import { bindGlassLensMotion, type GlassLensMotionSpec } from '../../native/glassMotion';
import { observeNodeLayout } from '../../native/layoutMeasure';
import { measureAnchorBox } from '../../native/measureAnchor';
import { createMatrixTweenController, createScalarTweenController } from '../../native/motion';
import type { PlayerActionIntent } from '../../native/uiIntents';
import type { PlayerControlsStore } from '../../stores/player/controls';
import { DURATION } from '../../theme/motion';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';
import { formatDurationMs } from '../../utils/format';
import { PlayerTimeline } from './PlayerTimeline';
import { quality as formatQualityLabel } from './quality';

export interface PlayerControlsFlightSlots {
  readonly topScrimMatrixSlot: SlotHandle<SlotKind.Matrix>;
  readonly bottomScrimMatrixSlot: SlotHandle<SlotKind.Matrix>;
  readonly topStartShiftSlot: SlotHandle<SlotKind.Matrix>;
  readonly topEndShiftSlot: SlotHandle<SlotKind.Matrix>;
  readonly bottomStartShiftSlot: SlotHandle<SlotKind.Matrix>;
  readonly bottomEndShiftSlot: SlotHandle<SlotKind.Matrix>;
  readonly leftCenterShiftSlot: SlotHandle<SlotKind.Matrix>;
  readonly titleClipRectSlot?: SlotHandle<SlotKind.Vec4> | undefined;
}

export interface PlayerControlsProps {
  readonly stage: Accessor<PlayerStageProjection>;
  readonly controls: PlayerControlsStore;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly windowWidth?: Accessor<number> | undefined;
  readonly localSafeArea?: Accessor<WindowSafeInsets> | undefined;
  readonly flightSlots?: PlayerControlsFlightSlots | undefined;
  readonly onScrimHeightsChange?:
    | ((top: number, bottom: number, baseBottom: number) => void)
    | undefined;
  readonly onHeaderMetricsChange?: ((leftReserve: number, rightTools: number) => void) | undefined;
  readonly barsAlphaSlot: SlotHandle<SlotKind.Scalar>;
  readonly interactive: Accessor<boolean>;
  readonly onBack: () => void;
  readonly onOpenDrawer: (
    section: DrawerSectionId,
    anchor?: readonly [number, number, number, number] | null,
  ) => void;
  readonly onAction: (intent: PlayerActionIntent) => void;
}

export interface PauseCenterBadgeProps {
  readonly stage: Accessor<PlayerStageProjection>;
  readonly controls: PlayerControlsStore;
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
const SCRIM = '#0a0b0e';
const PASS_THROUGH = fixed<VisualSpec>({ hit: HitMode.PassThroughSelf });
const IGNORE_SUBTREE = fixed<VisualSpec>({ hit: HitMode.IgnoreSubtree });

export function formatLiveLineLabel(lines: readonly string[], index: number): string {
  const raw = lines[index]?.trim() ?? '';
  return raw.length === 0 || raw === '线路' ? `线路 ${index + 1}` : raw;
}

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

function formatLoopBadge(a: number, b: number | null, count: number, compact: boolean): string {
  if (compact) return b === null ? 'A' : 'A-B';
  const base =
    b === null
      ? `A ${formatDurationMs(a)} – …`
      : `A-B ${formatDurationMs(a)}–${formatDurationMs(b)}`;
  return b !== null && count > 0 ? `${base} · ×${count}` : base;
}

function estimateTextWidth(text: string, fontSize: number): number {
  let units = 0;
  for (let i = 0; i < text.length; i++) {
    units += text.charCodeAt(i) > 0x7f ? 1.0 : 0.6;
  }
  return Math.ceil(units * fontSize);
}

function scrimVisual(
  height: number,
  top: boolean,
  matrixSlot?: SlotHandle<SlotKind.Matrix>,
): VisualSpec {
  return {
    hit: HitMode.IgnoreSubtree,
    ...(matrixSlot !== undefined ? { transform: matrixSlot } : {}),
    underlay: [
      {
        op: 'shape',
        paint: {
          gradient: {
            kind: 'linear',
            start: [0, top ? 0 : height],
            end: [0, top ? height : 0],
            colors: [
              color4f(SCRIM, top ? 0.78 : 0.84),
              color4f(SCRIM, top ? 0.24 : 0.38),
              color4f(SCRIM, 0),
            ],
            positions: [0, top ? 0.65 : 0.55, 1],
          },
        },
      },
    ],
  };
}

function StageIconBtn(
  scope: Scope,
  opts: {
    readonly icon: Prop<IconName>;
    readonly label: Prop<string>;
    readonly iconSize?: number | undefined;
    readonly active?: Accessor<boolean> | undefined;
    readonly underlineWhenActive?: boolean | undefined;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
    readonly onClick: (anchor: readonly [number, number, number, number]) => void;
  },
): LimChild {
  const t = taffy();
  let nodeRef: NodeHandle | null = null;
  const tap = useInteractive(scope, opts.interactions, {
    onClick: (h, ptr) =>
      opts.onClick(
        measureAnchorBox(h ?? nodeRef, ptr, {
          fallbackWidth: HIT_TARGET_MIN,
          fallbackHeight: HIT_TARGET_MIN,
        }),
      ),
    trackPress: true,
    trackHover: true,
    a11y: () => ({ role: A11yRole.Button, label: readProp(opts.label) }),
  });
  const d = t.Dimension.length(HIT_TARGET_MIN);
  return LimNode(
    {
      style: fixed<TaffyStyle>({
        position: t.Position.Relative,
        display: t.Display.Flex,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        flexShrink: 0,
        size: { width: d, height: d },
        minSize: { width: d, height: d },
      }),
      visual: (): VisualSpec => {
        const hovered = !opts.reduced() && tap.hovered();
        const pressed = tap.pressed();
        const underlay: DrawOp[] =
          hovered || pressed
            ? [
                {
                  op: 'shape',
                  geometry: { kind: 'SelfRRect', radius: 22, inset: 4 },
                  paint: { color: color4f('#ffffff', pressed ? 0.2 : 0.12), antiAlias: true },
                },
              ]
            : [];
        return {
          hit: HitMode.Auto,
          ...(underlay.length > 0 ? { underlay } : {}),
          ...(pressed ? { layer: { opacity: 0.78 } } : {}),
        };
      },
      attach: tap.attach,
      onMountNode: (h) => {
        nodeRef = h;
      },
      onUnmountNode: () => {
        nodeRef = null;
      },
    },
    Icon(scope, {
      name: opts.icon,
      size: fixed(opts.iconSize ?? 18),
      color: () => color4f(INK, opts.active === undefined || opts.active() ? 1 : 0.72),
    }),
    Show({
      when: () => opts.underlineWhenActive === true && opts.active !== undefined && opts.active(),
      children: () =>
        LimNode({
          style: fixed<TaffyStyle>({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(HIT_TARGET_MIN * 0.32),
              bottom: t.LengthPercentageAuto.length(5),
            },
            size: {
              width: t.Dimension.length(HIT_TARGET_MIN * 0.36),
              height: t.Dimension.length(2),
            },
          }),
          visual: fixed({
            hit: HitMode.IgnoreSubtree,
            shape: { kind: 'SelfRRect', radius: 1 },
            content: [{ op: 'shape', paint: { color: color4f(INK), antiAlias: true } }],
          }),
        }),
    }),
  );
}

/** Borderless plain-text stage button (`>= 44dp` hit target, zero capsule fill/border, `6d8dfca:src/controls.rs:1357-1365`). */
function StageTextBtn(
  scope: Scope,
  opts: {
    readonly label: Prop<string>;
    readonly a11yLabel?: Prop<string> | undefined;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
    readonly onClick: (anchor: readonly [number, number, number, number]) => void;
  },
): LimChild {
  const t = taffy();
  let nodeRef: NodeHandle | null = null;
  const tap = useInteractive(scope, opts.interactions, {
    onClick: (h, ptr) =>
      opts.onClick(
        measureAnchorBox(h ?? nodeRef, ptr, {
          fallbackWidth: HIT_TARGET_MIN,
          fallbackHeight: HIT_TARGET_MIN,
        }),
      ),
    trackPress: true,
    trackHover: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: opts.a11yLabel !== undefined ? readProp(opts.a11yLabel) : readProp(opts.label),
    }),
  });
  const d = t.Dimension.length(HIT_TARGET_MIN);
  return LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        flexShrink: 0,
        minSize: { width: d, height: d },
        padding: { left: t.LengthPercentage.length(6), right: t.LengthPercentage.length(6) },
      }),
      visual: (): VisualSpec => {
        const hovered = !opts.reduced() && tap.hovered();
        const pressed = tap.pressed();
        return {
          hit: HitMode.Auto,
          ...(hovered || pressed
            ? {
                underlay: [
                  {
                    op: 'shape',
                    geometry: { kind: 'SelfRRect', radius: 18, inset: 4 },
                    paint: { color: color4f('#ffffff', pressed ? 0.18 : 0.1), antiAlias: true },
                  },
                ],
              }
            : {}),
          ...(pressed ? { layer: { opacity: 0.78 } } : {}),
        };
      },
      attach: tap.attach,
      onMountNode: (h) => {
        nodeRef = h;
      },
      onUnmountNode: () => {
        nodeRef = null;
      },
    },
    Text(scope, {
      text: opts.label,
      color: fixed(color4f(INK)),
      fontSize: fixed(13),
      fontWeight: fixed(550),
      maxLines: fixed(1),
    }),
  );
}

function StageChipBtn(
  scope: Scope,
  opts: {
    readonly label: Prop<string>;
    readonly a11yLabel?: Prop<string> | undefined;
    readonly icon?: IconName | undefined;
    readonly compact?: Accessor<boolean> | undefined;
    readonly maxTextWidth?: Accessor<number | undefined> | undefined;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
    readonly onClick: (anchor: readonly [number, number, number, number]) => void;
  },
): LimChild {
  const t = taffy();
  let nodeRef: NodeHandle | null = null;
  const tap = useInteractive(scope, opts.interactions, {
    onClick: (h, ptr) =>
      opts.onClick(
        measureAnchorBox(h ?? nodeRef, ptr, { fallbackWidth: 72, fallbackHeight: HIT_TARGET_MIN }),
      ),
    trackPress: true,
    trackHover: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: opts.a11yLabel !== undefined ? readProp(opts.a11yLabel) : readProp(opts.label),
    }),
  });
  const d = t.Dimension.length(HIT_TARGET_MIN);
  return LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        flexShrink: 0,
        minSize: { width: d, height: d },
        padding: { left: t.LengthPercentage.length(2), right: t.LengthPercentage.length(2) },
      }),
      visual: (): VisualSpec => ({
        hit: HitMode.Auto,
        ...(tap.pressed() ? { layer: { opacity: 0.78 } } : {}),
      }),
      attach: tap.attach,
      onMountNode: (h) => {
        nodeRef = h;
      },
      onUnmountNode: () => {
        nodeRef = null;
      },
    },
    Row(
      scope,
      {
        align: 'center',
        justify: 'center',
        gap: 5,
        height: 30,
        padding: () => {
          const px = opts.compact?.() ? 8 : 10;
          return { left: px, right: px };
        },
        visual: (): VisualSpec => ({
          hit: HitMode.IgnoreSubtree,
          shape: { kind: 'SelfRRect', radius: RADIUS.pill },
          underlay: [
            {
              op: 'shape',
              paint: {
                color: color4f(BASE, !opts.reduced() && tap.hovered() ? 0.78 : 0.62),
                antiAlias: true,
              },
            },
            {
              op: 'shape',
              geometry: { kind: 'SelfRRect', radius: RADIUS.pill, inset: 0.5 },
              paint: {
                style: 'Stroke',
                strokeWidth: 1,
                color: color4f('#ffffff', 0.14),
                antiAlias: true,
              },
            },
          ],
        }),
      },
      Show({
        when: () => opts.icon ?? null,
        children: (s, name) => Icon(s, { name, size: fixed(14), color: fixed(color4f(INK)) }),
      }),
      Text(scope, {
        text: opts.label,
        color: fixed(color4f(INK)),
        fontSize: fixed(12),
        fontWeight: fixed(550),
        maxLines: fixed(1),
        ellipsis: fixed(true),
        ...(opts.maxTextWidth !== undefined ? { maxWidth: opts.maxTextWidth } : {}),
      }),
    ),
  );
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

      const buildLensSpec = (): GlassLensMotionSpec => {
        const video = untrack(hasVideo);
        return {
          stageWidth: untrack(stageW),
          stageHeight: untrack(stageH),
          diameter: untrack(diameter),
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

      const syncFallbackSlots = (d: number, side: number, visible: boolean): void => {
        const half = side * 0.5;
        const rad = d * 0.5;
        translationSlot.set(skia().Matrix.identity());
        shapeRectSlot.set([half - rad, half - rad, d, d]);
        opacitySlot.set(visible ? 1 : 0);
        iconMatrixSlot.set(skia().Matrix.identity());
        hitMatrixSlot.set(skia().Matrix.identity());
      };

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
          ] as const,
        ([_sw, _sh, _d, mountedD, side, _dpr, video, _ss, _perf, gSlots, visible]) => {
          if (lensHandle.id !== null) {
            lensHandle.update(buildLensSpec(), video ? gSlots : null);
          } else {
            syncFallbackSlots(mountedD, side, visible);
          }
        },
        { immediate: true, equals: shallowArrayEqual },
      );

      const tap = useInteractive(badgeScope, props.interactions, {
        onClick: () => props.onAction({ kind: 'playerAction', op: 'toggle' }),
        trackPress: true,
        trackHover: false,
        a11y: { role: A11yRole.Button, label: '继续播放' },
      });

      const envelopeAnchorStyle = computed<TaffyStyle>(() => {
        const side = envelopeSide();
        return {
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length((stageW() - side) * 0.5),
            top: t.LengthPercentageAuto.length((stageH() - side) * 0.5),
          },
          size: { width: t.Dimension.length(side), height: t.Dimension.length(side) },
        };
      });

      const centerBoxStyle = computed<TaffyStyle>(() => {
        const sz = mountedDiameterSig();
        return {
          position: t.Position.Absolute,
          display: t.Display.Flex,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          inset: {
            left: t.LengthPercentageAuto.length((stageW() - sz) * 0.5),
            top: t.LengthPercentageAuto.length((stageH() - sz) * 0.5),
          },
          size: { width: t.Dimension.length(sz), height: t.Dimension.length(sz) },
        };
      });

      return [
        // 1. Universal Liquid Glass backdrop (real video) OR translucent dark circle fallback
        Show({
          when: hasVideo,
          children: (glassScope) =>
            GlassSurface(glassScope, {
              mode: glassMode,
              dpr,
              light: fixed(false),
              width: envelopeSide,
              height: envelopeSide,
              radius: () => mountedDiameterSig() * 0.5,
              style: envelopeAnchorStyle,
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
              style: envelopeAnchorStyle,
              visual: fixed<VisualSpec>({
                hit: HitMode.IgnoreSubtree,
                transform: translationSlot.handle,
                shape: { kind: 'SlotRRect', rect: shapeRectSlot.handle },
                layer: { opacity: opacitySlot.handle },
                content: [
                  { op: 'shape', paint: { color: color4f(BASE, 0.68), antiAlias: true } },
                  {
                    op: 'shape',
                    geometry: { kind: 'SlotRRect', rect: shapeRectSlot.handle, inset: 0.75 },
                    paint: {
                      style: 'Stroke',
                      strokeWidth: 1.5,
                      color: color4f('#ffffff', 0.24),
                      antiAlias: true,
                    },
                  },
                ],
              }),
            }),
        }),
        // 2. Centered pause glyph driven by `iconMatrixSlot` + `opacitySlot`
        LimNode(
          {
            style: centerBoxStyle,
            visual: fixed<VisualSpec>({
              hit: HitMode.IgnoreSubtree,
              transform: iconMatrixSlot.handle,
              layer: { opacity: opacitySlot.handle },
            }),
          },
          Icon(badgeScope, {
            name: fixed('pause'),
            size: computed(() => Math.round(mountedDiameterSig() * 0.38)),
            color: fixed(color4f(INK)),
          }),
        ),
        // 3. Interactive tap target driven by `hitMatrixSlot`
        LimNode({
          style: centerBoxStyle,
          visual: (): VisualSpec => ({
            hit: shouldShow() ? HitMode.SelfOnly : HitMode.IgnoreSubtree,
            transform: hitMatrixSlot.handle,
            shape: { kind: 'SelfRRect', radius: mountedDiameterSig() * 0.5 },
          }),
          attach: tap.attach,
        }),
      ];
    },
  });
}

export function PlayerControls(scope: Scope, props: PlayerControlsProps): LimChild {
  const t = taffy();
  const timeLabelHandleSig = signal<NodeHandle | null>(null);
  const popoverAnchorSig = signal<RectBox>({ x: 0, y: 0, width: 72, height: 36 });
  const measuredHeaderRowWidth = signal<number | null>(null);

  let unobserveHeaderRow: (() => void) | undefined;
  const cleanupHeaderObserver = (): void => {
    unobserveHeaderRow?.();
    unobserveHeaderRow = undefined;
  };
  scope.onCleanup(cleanupHeaderObserver);

  const stageW = computed(() => Math.max(0, props.width()));
  const stageH = computed(() => Math.max(0, props.height()));
  const winW = computed(() =>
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

  const isLandscapeFullscreen = computed(() => {
    const st = props.stage();
    return st.fullscreen && !st.pip && stageW() > stageH();
  });
  const isLocked = computed(() => isLandscapeFullscreen() && props.controls.locked());
  const showTopBar = computed(() => {
    const st = props.stage();
    return !isLocked() && !props.controls.boostActive() && (st.fullscreen || !st.drawerOpen);
  });

  // Exact `6d8dfca:src/components.rs:79-100` header metrics
  const headerPadX = computed(() => {
    if (props.stage().pip) return 8;
    return stageW() <= 520 ? 4 : 12;
  });
  const headerAreaWidth = computed(() => {
    const measured = measuredHeaderRowWidth();
    if (measured !== null && measured > 0) return measured;
    const safe = localSafe();
    return Math.max(0, stageW() - safe.left - safe.right - headerPadX() * 2);
  });

  const headerLoopText = computed<string | null>(() => {
    const st = props.stage();
    if (st.pip || st.loopA === null) return null;
    return formatLoopBadge(st.loopA, st.loopB, st.loopCount, headerAreaWidth() <= 480);
  });
  const headerSleepText = computed<string | null>(() => {
    const st = props.stage();
    if (st.pip) return null;
    const compact = headerAreaWidth() <= 480;
    if (compact && st.sleepEndOfTrack) return '终';
    if (st.sleepRemainingMinutes != null && st.sleepRemainingMinutes > 0) {
      return `${Math.ceil(st.sleepRemainingMinutes)}m`;
    }
    if (st.sleepLabel !== undefined && st.sleepLabel.trim().length > 0) {
      return st.sleepLabel.trim();
    }
    return st.sleepEndOfTrack ? '播完本集' : null;
  });
  const showHeaderPip = computed(() => {
    const st = props.stage();
    return !st.pip && !st.live && st.pipSupported && headerAreaWidth() > 496;
  });
  const headerExtrasBudget = computed(() => {
    const loopTxt = headerLoopText();
    const sleepTxt = headerSleepText();
    const pipOn = showHeaderPip();
    const lw = loopTxt !== null ? estimateTextWidth(loopTxt, 12) + 28 + HIT_TARGET_MIN : 0;
    const sw = sleepTxt !== null ? estimateTextWidth(sleepTxt, 12) + 46 : 0;
    const pw = pipOn ? HIT_TARGET_MIN + 4 : 0;
    return lw + sw + (lw > 0 && (sw > 0 || pw > 0) ? 4 : 0) + pw;
  });
  const hasHeaderExtras = computed(() => headerExtrasBudget() > 0);
  const wrapHeaderExtras = computed(() => {
    if (props.stage().pip || !hasHeaderExtras()) return false;
    return headerExtrasBudget() + 96 > headerAreaWidth();
  });

  // Exact `6d8dfca:src/controls.rs:734-775` VodLayout metrics
  const vodMetrics = computed(() => {
    const st = props.stage();
    const vw = winW();
    const sw = stageW();
    if (st.pip) {
      return { padX: 8.8, gap: 3.2, baseBottom: 7.2 };
    }
    if (vw <= 380) {
      return { padX: 8, gap: 1.6, baseBottom: 3.2 };
    }
    if (sw <= 520) {
      return { padX: 8, gap: 1.6, baseBottom: 5.6 };
    }
    if (sw <= 860) {
      return { padX: 12, gap: 1.6, baseBottom: 8 };
    }
    return { padX: 18, gap: 3.2, baseBottom: 10 };
  });

  const topScrimHeight = computed(() => {
    const st = props.stage();
    if (st.pip) return 64;
    const safeTop = localSafe().top;
    return Math.min(stageH(), safeTop + 4 + HIT_TARGET_MIN + (wrapHeaderExtras() ? 76 : 32));
  });
  const bottomScrimHeight = computed(() => {
    const st = props.stage();
    const m = vodMetrics();
    const bottomInset = Math.max(m.baseBottom, localSafe().bottom);
    const base = st.live ? 68 : st.pip ? 98 : 112;
    return Math.min(stageH(), base + bottomInset);
  });

  watch(
    scope,
    () => [topScrimHeight(), bottomScrimHeight(), vodMetrics().baseBottom] as const,
    ([topH, botH, baseBottom]) => {
      props.onScrimHeightsChange?.(topH, botH, baseBottom);
    },
    { immediate: true, equals: shallowArrayEqual },
  );

  // Report header left-reserve and right-tools widths for fullscreen flight `titleClipRectSlot`.
  const headerLeftReserveWidth = computed(() => {
    const st = props.stage();
    const safe = localSafe();
    const padX = headerPadX();
    return safe.left + padX + (st.pip ? 0 : HIT_TARGET_MIN + 8);
  });
  const headerRightToolsWidth = computed(() => {
    const st = props.stage();
    const safe = localSafe();
    const padX = headerPadX();
    const inlineExtras =
      !st.pip && hasHeaderExtras() && !wrapHeaderExtras() ? headerExtrasBudget() + 4 : 0;
    return safe.right + padX + HIT_TARGET_MIN + inlineExtras + 4;
  });

  watch(
    scope,
    () => [headerLeftReserveWidth(), headerRightToolsWidth()] as const,
    ([leftRes, rightTools]) => {
      props.onHeaderMetricsChange?.(leftRes, rightTools);
    },
    { immediate: true, equals: shallowArrayEqual },
  );

  // Subtle vertical controls show/hide slide (`top: -8dp <-> 0`, `bottom: +8dp <-> 0`, `160ms` `ease`)
  const REST_MATRIX: Vec4 = [1, 1, 0, 0];
  const TOP_HIDDEN_MATRIX: Vec4 = [1, 1, 0, -8];
  const BOTTOM_HIDDEN_MATRIX: Vec4 = [1, 1, 0, 8];
  const SLIDE_DURATION_SECS = DURATION.standard / 1000;
  const initInteractive = untrack(props.interactive);
  const topSlideSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const bottomSlideSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const topSlideTween = createMatrixTweenController(scope, topSlideSlot.handle, {
    pivot: [0, 0],
    initial: initInteractive ? REST_MATRIX : TOP_HIDDEN_MATRIX,
    curve: 'ease',
    durationSecs: SLIDE_DURATION_SECS,
  });
  const bottomSlideTween = createMatrixTweenController(scope, bottomSlideSlot.handle, {
    pivot: [0, 0],
    initial: initInteractive ? REST_MATRIX : BOTTOM_HIDDEN_MATRIX,
    curve: 'ease',
    durationSecs: SLIDE_DURATION_SECS,
  });

  watch(
    scope,
    () => [props.interactive(), props.reduced()] as const,
    ([visible, isReduced]) => {
      const topTarget = visible ? REST_MATRIX : TOP_HIDDEN_MATRIX;
      const bottomTarget = visible ? REST_MATRIX : BOTTOM_HIDDEN_MATRIX;
      if (isReduced) {
        topSlideTween.snap(topTarget, [0, 0]);
        bottomSlideTween.snap(bottomTarget, [0, 0]);
      } else {
        topSlideTween.start(topTarget, {
          durationSecs: SLIDE_DURATION_SECS,
          curve: 'ease',
          pivot: [0, 0],
          reducedMotion: false,
        });
        bottomSlideTween.start(bottomTarget, {
          durationSecs: SLIDE_DURATION_SECS,
          curve: 'ease',
          pivot: [0, 0],
          reducedMotion: false,
        });
      }
    },
    { equals: shallowArrayEqual },
  );

  const fallbackTrackWidth = computed(() => {
    const safe = localSafe();
    const m = vodMetrics();
    return Math.max(1, stageW() - safe.left - safe.right - m.padX * 2);
  });

  const act = (intent: PlayerActionIntent) => () => props.onAction(intent);
  const btn = (
    s: Scope,
    icon: Prop<IconName>,
    label: Prop<string>,
    onClick: (a: readonly [number, number, number, number]) => void,
    extra?: { iconSize?: number; active?: Accessor<boolean>; underlineWhenActive?: boolean },
  ) =>
    StageIconBtn(s, {
      icon,
      label,
      onClick,
      interactions: props.interactions,
      reduced: props.reduced,
      ...extra,
    });
  const chip = (
    s: Scope,
    label: Prop<string>,
    onClick: (a: readonly [number, number, number, number]) => void,
    extra?: {
      a11yLabel?: Prop<string>;
      icon?: IconName;
      compact?: Accessor<boolean>;
      maxTextWidth?: Accessor<number | undefined>;
    },
  ) =>
    StageChipBtn(s, {
      label,
      onClick,
      interactions: props.interactions,
      reduced: props.reduced,
      ...extra,
    });
  const volSlider = (s: Scope, sliderW: number) =>
    Slider(s, {
      value: () => props.stage().volume,
      min: fixed(0),
      max: fixed(1),
      width: fixed(sliderW),
      trackColor: fixed(color4f('#ffffff', 0.24)),
      fillColor: fixed(color4f(INK)),
      thumbColor: fixed(color4f(INK)),
      palette: props.palette,
      interactions: props.interactions,
      a11yLabel: fixed('音量'),
      onChange: (volume) => props.onAction({ kind: 'playerAction', op: 'setVolume', volume }),
    });

  const renderHeaderExtras = (exScope: Scope): LimChild =>
    Row(
      exScope,
      { align: 'center', gap: 4, shrink: 0, visual: PASS_THROUGH },
      Show({
        when: headerLoopText,
        children: (ls, loopTxt) =>
          Row(
            ls,
            { align: 'center', gap: 0, shrink: 0, visual: PASS_THROUGH },
            chip(ls, loopTxt, (a) => props.onOpenDrawer('loop', a), {
              a11yLabel: fixed('A-B 循环'),
            }),
            btn(
              ls,
              fixed('close'),
              fixed('清除 A-B 循环'),
              act({ kind: 'playerAction', op: 'clearLoop' }),
              { iconSize: 14 },
            ),
          ),
      }),
      Show({
        when: headerSleepText,
        children: (ss, sleepTxt) =>
          chip(ss, sleepTxt, (a) => props.onOpenDrawer('sleep', a), {
            icon: 'clock',
            a11yLabel: fixed('定时关闭'),
          }),
      }),
      Show({
        when: showHeaderPip,
        children: (ps) =>
          btn(ps, fixed('pip'), fixed('画中画'), act({ kind: 'playerAction', op: 'togglePip' })),
      }),
    );

  const openLiveMenu = (
    kind: 'quality' | 'line',
    anchor: readonly [number, number, number, number],
  ): void => {
    const st = untrack(props.stage);
    if (!st.coarse && untrack(stageW) >= 640) {
      popoverAnchorSig({ x: anchor[0], y: anchor[1], width: anchor[2], height: anchor[3] });
      props.controls.setActiveLivePopover(
        untrack(props.controls.activeLivePopover) === kind ? null : kind,
      );
    } else {
      props.onOpenDrawer(kind, anchor);
    }
  };

  const livePopoverItems = computed(() => {
    const kind = props.controls.activeLivePopover();
    const st = props.stage();
    if (!st.live || kind === null) return [];
    if (kind === 'quality') {
      return st.liveQualities.map((opt) => ({
        key: `q:${opt.id}`,
        label: opt.label.length > 0 ? opt.label : formatQualityLabel(opt.id, true),
        active: opt.id === st.liveQuality,
        onPick: () => {
          props.controls.setActiveLivePopover(null);
          props.onAction({ kind: 'playerAction', op: 'setQuality', quality: opt.id });
        },
      }));
    }
    return st.liveLines.map((_line, idx) => ({
      key: `l:${idx}`,
      label: formatLiveLineLabel(st.liveLines, idx),
      active: idx === st.liveLineIndex,
      onPick: () => {
        props.controls.setActiveLivePopover(null);
        props.onAction({ kind: 'playerAction', op: 'setLine', index: idx });
      },
    }));
  });

  const livePopover = Popover(scope, {
    open: computed(
      () =>
        props.stage().live &&
        !isLocked() &&
        props.controls.activeLivePopover() !== null &&
        livePopoverItems().length > 0,
    ),
    presentationKey: () => props.controls.activeLivePopover() ?? 'none',
    placement: computed(() =>
      computePopoverPlacement({
        anchor: popoverAnchorSig(),
        viewport: {
          x: 8,
          y: 8,
          width: Math.max(80, stageW() - 16),
          height: Math.max(80, stageH() - 16),
        },
        viewportHeight: stageH(),
        panelWidth: 168,
        panelHeight: Math.min(260, Math.max(1, livePopoverItems().length) * HIT_TARGET_MIN + 12),
        align: 'end',
      }),
    ),
    palette: props.palette,
    reduced: props.reduced,
    interactions: props.interactions,
    viewportWidth: stageW,
    viewportHeight: stageH,
    zIndex: 40,
    onDismiss: () => props.controls.setActiveLivePopover(null),
    children: (popScope) =>
      Column(
        popScope,
        { width: '100%', padding: 6, gap: 2 },
        For({
          each: livePopoverItems,
          key: (item) => item.key,
          children: (rs, item) => {
            const tap = useInteractive(rs, props.interactions, {
              onClick: () => untrack(item).onPick(),
              trackPress: true,
              trackHover: true,
              a11y: () => ({ role: A11yRole.Button, label: item().label, selected: item().active }),
            });
            return Row(
              rs,
              {
                width: '100%',
                minHeight: HIT_TARGET_MIN,
                align: 'center',
                justify: 'between',
                padding: { left: 12, right: 12 },
                visual: (): VisualSpec => {
                  const pal = props.palette();
                  const active = item().active;
                  const hovered = !props.reduced() && tap.hovered();
                  return {
                    hit: HitMode.Auto,
                    shape: { kind: 'SelfRRect', radius: 8 },
                    ...(active || hovered
                      ? {
                          underlay: [
                            {
                              op: 'shape',
                              paint: {
                                color: color4f(active ? pal.soft : pal.hover),
                                antiAlias: true,
                              },
                            },
                          ],
                        }
                      : {}),
                  };
                },
                attach: tap.attach,
              },
              Text(rs, {
                text: () => item().label,
                color: () => color4f(props.palette().ink),
                fontSize: fixed(13),
                fontWeight: () => (item().active ? 600 : 400),
                maxLines: fixed(1),
                ellipsis: fixed(true),
              }),
              Show({
                when: () => item().active,
                children: (cs) =>
                  Icon(cs, {
                    name: fixed('check'),
                    size: fixed(15),
                    color: () => color4f(props.palette().accent),
                  }),
              }),
            );
          },
        }),
      ),
  });

  const shiftVisual = (slot?: SlotHandle<SlotKind.Matrix>): VisualSpec => ({
    hit: HitMode.PassThroughSelf,
    ...(slot !== undefined ? { transform: slot } : {}),
  });

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        position: t.Position.Absolute,
        inset: { left: t.LengthPercentageAuto.length(0), top: t.LengthPercentageAuto.length(0) },
        size: {
          width: t.Dimension.length(stageW()),
          height: t.Dimension.length(stageH()),
        },
      })),
      visual: (): VisualSpec => ({
        hit: props.interactive() ? HitMode.PassThroughSelf : HitMode.IgnoreSubtree,
        layer: { opacity: props.barsAlphaSlot },
      }),
    },
    // Independent top gradient scrim underlay (stretches via `topScrimMatrixSlot`)
    Show({
      when: showTopBar,
      children: () =>
        LimNode({
          style: computed<TaffyStyle>(() => ({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              top: t.LengthPercentageAuto.length(0),
            },
            size: {
              width: t.Dimension.percent(1),
              height: t.Dimension.length(topScrimHeight()),
            },
          })),
          visual: computed(() =>
            scrimVisual(topScrimHeight(), true, props.flightSlots?.topScrimMatrixSlot),
          ),
        }),
    }),
    // Independent bottom gradient scrim underlay (stretches via `bottomScrimMatrixSlot`)
    Show({
      when: () => !isLocked(),
      children: () =>
        LimNode({
          style: computed<TaffyStyle>(() => ({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              bottom: t.LengthPercentageAuto.length(0),
            },
            size: {
              width: t.Dimension.percent(1),
              height: t.Dimension.length(bottomScrimHeight()),
            },
          })),
          visual: computed(() =>
            scrimVisual(bottomScrimHeight(), false, props.flightSlots?.bottomScrimMatrixSlot),
          ),
        }),
    }),
    // Single outer Taffy Flex Column: Top Header + Middle Flex Spacer + Bottom Footer
    Column(
      scope,
      {
        width: '100%',
        height: '100%',
        justify: 'between',
        visual: PASS_THROUGH,
      },
      // 1. Header
      Show({
        when: showTopBar,
        children: (topScope) =>
          Column(
            topScope,
            {
              width: '100%',
              shrink: 0,
              padding: () => {
                const st = props.stage();
                const safe = localSafe();
                const padX = headerPadX();
                return {
                  top: st.pip ? 4 : safe.top + 4,
                  left: safe.left + padX,
                  right: safe.right + padX,
                  bottom: 8,
                };
              },
              visual: fixed({ hit: HitMode.PassThroughSelf, transform: topSlideSlot.handle }),
            },
            // Header Row 1
            LimNode(
              {
                style: fixed<TaffyStyle>({
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Row,
                  alignItems: t.AlignItems.Center,
                  gap: { width: t.LengthPercentage.length(4) },
                  minSize: { height: t.Dimension.length(HIT_TARGET_MIN) },
                  size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
                }),
                visual: PASS_THROUGH,
                onMountNode: (h) => {
                  cleanupHeaderObserver();
                  unobserveHeaderRow = observeNodeLayout(h, (box) => {
                    if (box.width > 0) {
                      const prev = untrack(measuredHeaderRowWidth);
                      if (prev === null || Math.abs(prev - box.width) > 0.25) {
                        measuredHeaderRowWidth(box.width);
                      }
                    }
                  });
                },
                onUnmountNode: () => {
                  cleanupHeaderObserver();
                  measuredHeaderRowWidth(null);
                },
              },
              // Left group (back + title ONLY in fullscreen/pip)
              Row(
                topScope,
                {
                  align: 'center',
                  grow: 1,
                  shrink: 1,
                  minWidth: 0,
                  gap: 8,
                  visual: fixed(shiftVisual(props.flightSlots?.topStartShiftSlot)),
                },
                Show({
                  when: () => !props.stage().pip,
                  children: (s) =>
                    btn(s, fixed('back'), fixed('返回'), () => props.onBack(), { iconSize: 22 }),
                }),
                Show({
                  when: () => props.stage().fullscreen || props.stage().pip,
                  children: (s) =>
                    LimNode(
                      {
                        style: fixed<TaffyStyle>({
                          flexGrow: 1,
                          flexShrink: 1,
                          minSize: { width: t.Dimension.length(0) },
                        }),
                        visual:
                          props.flightSlots?.titleClipRectSlot !== undefined
                            ? fixed<VisualSpec>({
                                hit: HitMode.IgnoreSubtree,
                                shape: {
                                  kind: 'SlotRRect',
                                  rect: props.flightSlots.titleClipRectSlot,
                                  radius: 0,
                                },
                                clip: ClipScope.ContentAndChildren,
                              })
                            : IGNORE_SUBTREE,
                      },
                      Text(s, {
                        text: () => props.stage().title,
                        color: fixed(color4f(INK, 0.92)),
                        fontSize: () => (props.stage().pip ? 12 : stageW() <= 860 ? 13 : 14),
                        fontWeight: fixed(500),
                        maxLines: fixed(1),
                        ellipsis: fixed(true),
                      }),
                    ),
                }),
              ),
              // Right tools group (inline extras + settings gear, or PiP expand)
              Row(
                topScope,
                {
                  align: 'center',
                  shrink: 0,
                  gap: 4,
                  visual: fixed(shiftVisual(props.flightSlots?.topEndShiftSlot)),
                },
                Show({
                  when: () => props.stage().pip,
                  children: (s) =>
                    btn(
                      s,
                      fixed('expand'),
                      fixed('退出画中画'),
                      act({ kind: 'playerAction', op: 'togglePip' }),
                      { iconSize: 16 },
                    ),
                  fallback: (ts) => [
                    Show({
                      when: () => hasHeaderExtras() && !wrapHeaderExtras(),
                      children: renderHeaderExtras,
                    }),
                    btn(
                      ts,
                      fixed('settings'),
                      fixed('更多设置'),
                      (a) => props.onOpenDrawer('hub', a),
                      { iconSize: 22 },
                    ),
                  ],
                }),
              ),
            ),
            // Header Row 2: wrapped extras horizontal ScrollView when Row 1 overflows
            Show({
              when: () => !props.stage().pip && hasHeaderExtras() && wrapHeaderExtras(),
              children: (wrapScope) =>
                LimNode(
                  {
                    style: fixed<TaffyStyle>({
                      flexShrink: 0,
                      size: {
                        width: t.Dimension.percent(1),
                        height: t.Dimension.length(HIT_TARGET_MIN),
                      },
                    }),
                    visual: fixed(shiftVisual(props.flightSlots?.topStartShiftSlot)),
                  },
                  ScrollView(
                    wrapScope,
                    { axes: 'horizontal', width: fixed('100%'), height: fixed(HIT_TARGET_MIN) },
                    renderHeaderExtras(wrapScope),
                  ),
                ),
            }),
          ),
      }),
      // 2. Middle Flex Spacer hosting Taffy-positioned landscape fullscreen screen-lock button
      Row(
        scope,
        {
          width: '100%',
          grow: 1,
          minHeight: 0,
          align: 'center',
          visual: PASS_THROUGH,
        },
        Show({
          when: isLandscapeFullscreen,
          children: (lockScope) => {
            const lockTap = useInteractive(lockScope, props.interactions, {
              onClick: () => {
                props.controls.toggleLocked();
                props.onAction({ kind: 'playerAction', op: 'toggleLock' });
              },
              trackPress: true,
              trackHover: true,
              a11y: () => ({
                role: A11yRole.Button,
                label: props.controls.locked() ? '解锁屏幕' : '锁定屏幕',
              }),
            });
            return LimNode(
              {
                style: computed<TaffyStyle>(() => ({
                  display: t.Display.Flex,
                  alignItems: t.AlignItems.Center,
                  justifyContent: t.JustifyContent.Center,
                  flexShrink: 0,
                  margin: {
                    left: t.LengthPercentageAuto.length(Math.max(16, localSafe().left)),
                  },
                  size: {
                    width: t.Dimension.length(HIT_TARGET_MIN),
                    height: t.Dimension.length(HIT_TARGET_MIN),
                  },
                })),
                visual: (): VisualSpec => ({
                  hit: HitMode.SelfOnly,
                  ...(props.flightSlots !== undefined
                    ? { transform: props.flightSlots.leftCenterShiftSlot }
                    : {}),
                  shape: { kind: 'SelfRRect', radius: 12 },
                  underlay: [
                    {
                      op: 'shape',
                      paint: {
                        color: color4f('#000000', props.controls.locked() ? 0.68 : 0.52),
                        antiAlias: true,
                      },
                    },
                  ],
                  ...(lockTap.pressed() ? { layer: { opacity: 0.8 } } : {}),
                }),
                attach: lockTap.attach,
              },
              Icon(lockScope, {
                name: () => (props.controls.locked() ? 'lock' : 'unlock'),
                size: fixed(18),
                color: fixed(color4f(INK)),
              }),
            );
          },
        }),
      ),
      // 3. Bottom Footer
      Show({
        when: () => !isLocked(),
        children: (botScope) =>
          Column(
            botScope,
            {
              width: '100%',
              shrink: 0,
              padding: () => {
                const safe = localSafe();
                const m = vodMetrics();
                return {
                  left: safe.left + m.padX,
                  right: safe.right + m.padX,
                  bottom: Math.max(m.baseBottom, safe.bottom),
                };
              },
              visual: fixed({ hit: HitMode.PassThroughSelf, transform: bottomSlideSlot.handle }),
            },
            // VOD bar (strictly NO prev/next in inline/fullscreen; only Next in desktop PiP when canNext)
            Show({
              when: () => !props.stage().live,
              children: (vs) => [
                LimNode(
                  {
                    style: fixed<TaffyStyle>({
                      flexShrink: 0,
                      size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
                    }),
                    visual: fixed(shiftVisual(props.flightSlots?.bottomStartShiftSlot)),
                  },
                  PlayerTimeline(vs, {
                    stage: props.stage,
                    controls: props.controls,
                    width: '100%',
                    fallbackWidth: fallbackTrackWidth,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    timeLabelNode: timeLabelHandleSig,
                    labelWidth: computed(() =>
                      Math.max(76, Math.min(148, fallbackTrackWidth() * 0.32)),
                    ),
                    labelHeight: fixed(20),
                    showTotal: computed(() => stageW() > 319 || props.stage().pip),
                    onAction: props.onAction,
                  }),
                ),
                Row(
                  vs,
                  {
                    width: '100%',
                    align: 'center',
                    gap: () => vodMetrics().gap,
                    visual: PASS_THROUGH,
                  },
                  // Left group: Play/Pause + (PiP Next) + flexible time label
                  Row(
                    vs,
                    {
                      align: 'center',
                      grow: 1,
                      shrink: 1,
                      minWidth: 0,
                      gap: () => vodMetrics().gap,
                      visual: fixed(shiftVisual(props.flightSlots?.bottomStartShiftSlot)),
                    },
                    btn(
                      vs,
                      () => (props.stage().paused || props.stage().ended ? 'play' : 'pause'),
                      () => (props.stage().paused || props.stage().ended ? '播放' : '暂停'),
                      act({ kind: 'playerAction', op: 'toggle' }),
                      { iconSize: props.stage().pip ? 16 : 18 },
                    ),
                    Show({
                      when: () => props.stage().pip && props.stage().canNext,
                      children: (s) =>
                        btn(
                          s,
                          fixed('next'),
                          fixed('播放下一个'),
                          act({ kind: 'playerAction', op: 'next' }),
                          { iconSize: 16 },
                        ),
                    }),
                    LimNode(
                      {
                        style: fixed<TaffyStyle>({
                          display: t.Display.Flex,
                          alignItems: t.AlignItems.Center,
                          flexGrow: 1,
                          flexShrink: 1,
                          minSize: { width: t.Dimension.length(68) },
                          size: { height: t.Dimension.length(HIT_TARGET_MIN) },
                          padding: { left: t.LengthPercentage.length(4) },
                        }),
                        visual: IGNORE_SUBTREE,
                      },
                      LimNode({
                        style: computed<TaffyStyle>(() => ({
                          size: {
                            width: t.Dimension.length(
                              Math.max(76, Math.min(148, fallbackTrackWidth() * 0.32)),
                            ),
                            height: t.Dimension.length(20),
                          },
                        })),
                        visual: IGNORE_SUBTREE,
                        onMountNode: (h) => timeLabelHandleSig(h),
                        onUnmountNode: () => timeLabelHandleSig(null),
                      }),
                    ),
                  ),
                  // Right group: Volume (+ 72dp slider >860), Danmaku, Subtitles (>639), borderless Speed, Fullscreen
                  Row(
                    vs,
                    {
                      align: 'center',
                      shrink: 0,
                      gap: () => vodMetrics().gap,
                      visual: fixed(shiftVisual(props.flightSlots?.bottomEndShiftSlot)),
                    },
                    Show({
                      when: () => props.stage().pip,
                      children: (s) =>
                        btn(
                          s,
                          () => (props.stage().muted ? 'muted' : 'volume'),
                          () => (props.stage().muted ? '取消静音' : '静音'),
                          act({ kind: 'playerAction', op: 'toggleMute' }),
                          { iconSize: 16 },
                        ),
                      fallback: (ss) => [
                        Show({
                          when: () => stageW() > 520,
                          children: (volS) =>
                            Row(
                              volS,
                              { align: 'center', gap: 4, shrink: 0, visual: PASS_THROUGH },
                              btn(
                                volS,
                                () => (props.stage().muted ? 'muted' : 'volume'),
                                () => (props.stage().muted ? '取消静音' : '静音'),
                                act({ kind: 'playerAction', op: 'toggleMute' }),
                              ),
                              Show({
                                when: () => stageW() > 860,
                                children: (sl) => volSlider(sl, 72),
                              }),
                            ),
                        }),
                        Show({
                          when: () => props.stage().showDanmaku,
                          children: (s) =>
                            btn(
                              s,
                              () => (props.stage().danmakuEnabled ? 'comment' : 'comment-off'),
                              () => (props.stage().danmakuEnabled ? '关闭弹幕' : '开启弹幕'),
                              act({ kind: 'playerAction', op: 'toggleDanmaku' }),
                              { active: () => props.stage().danmakuEnabled },
                            ),
                        }),
                        Show({
                          when: () => props.stage().showSubtitles && stageW() > 639,
                          children: (s) =>
                            btn(
                              s,
                              fixed('captions'),
                              () => (props.stage().subtitlesEnabled ? '关闭字幕' : '开启字幕'),
                              act({ kind: 'playerAction', op: 'toggleSubtitles' }),
                              {
                                active: () => props.stage().subtitlesEnabled,
                                underlineWhenActive: true,
                              },
                            ),
                        }),
                        StageTextBtn(ss, {
                          label: () => {
                            const sp = props.stage().speed;
                            return Math.abs(sp - 1) < 0.001 ? '倍速' : `${sp}×`;
                          },
                          a11yLabel: fixed('播放倍速'),
                          interactions: props.interactions,
                          reduced: props.reduced,
                          onClick: (a) => props.onOpenDrawer('speed', a),
                        }),
                        btn(
                          ss,
                          () => (props.stage().fullscreen ? 'exit-fullscreen' : 'expand'),
                          () => (props.stage().fullscreen ? '退出全屏' : '全屏'),
                          act({ kind: 'playerAction', op: 'toggleFullscreen' }),
                        ),
                      ],
                    }),
                  ),
                ),
              ],
            }),
            // Live bar
            Show({
              when: () => props.stage().live,
              children: (ls) => {
                const narrowLive = computed(() => stageW() <= 480);
                const chipMaxTextW = computed<number | undefined>(() =>
                  narrowLive() ? 72 : undefined,
                );
                return Row(
                  ls,
                  { width: '100%', align: 'center', gap: 2, visual: PASS_THROUGH },
                  Row(
                    ls,
                    {
                      align: 'center',
                      gap: 2,
                      shrink: 0,
                      visual: fixed(shiftVisual(props.flightSlots?.bottomStartShiftSlot)),
                    },
                    btn(
                      ls,
                      () => (props.stage().paused ? 'play' : 'pause'),
                      () => (props.stage().paused ? '播放' : '暂停'),
                      act({ kind: 'playerAction', op: 'toggle' }),
                    ),
                    Show({
                      when: () => stageW() > 360,
                      children: (rs) =>
                        btn(
                          rs,
                          fixed('refresh'),
                          fixed('刷新直播流'),
                          act({ kind: 'playerAction', op: 'retry' }),
                        ),
                    }),
                    Show({
                      when: () => stageW() > 480,
                      children: (bs) =>
                        Row(
                          bs,
                          {
                            align: 'center',
                            gap: 6,
                            height: 26,
                            padding: { left: 10, right: 10 },
                            visual: fixed({
                              hit: HitMode.IgnoreSubtree,
                              shape: { kind: 'SelfRRect', radius: RADIUS.pill },
                              underlay: [
                                {
                                  op: 'shape',
                                  paint: { color: color4f(BASE, 0.64), antiAlias: true },
                                },
                              ],
                            }),
                          },
                          LimNode({
                            style: fixed<TaffyStyle>({
                              size: { width: t.Dimension.length(6), height: t.Dimension.length(6) },
                            }),
                            visual: fixed({
                              hit: HitMode.IgnoreSubtree,
                              shape: { kind: 'SelfRRect', radius: 3 },
                              content: [
                                {
                                  op: 'shape',
                                  paint: { color: color4f('#fb5a7a'), antiAlias: true },
                                },
                              ],
                            }),
                          }),
                          Text(bs, {
                            text: fixed('直播中'),
                            color: fixed(color4f(INK)),
                            fontSize: fixed(12),
                            fontWeight: fixed(550),
                            maxLines: fixed(1),
                          }),
                        ),
                    }),
                  ),
                  Spacer(),
                  Row(
                    ls,
                    {
                      align: 'center',
                      gap: 2,
                      shrink: 0,
                      visual: fixed(shiftVisual(props.flightSlots?.bottomEndShiftSlot)),
                    },
                    Show({
                      when: () => stageW() > 480,
                      children: (ms) =>
                        btn(
                          ms,
                          () => (props.stage().muted ? 'muted' : 'volume'),
                          () => (props.stage().muted ? '取消静音' : '静音'),
                          act({ kind: 'playerAction', op: 'toggleMute' }),
                        ),
                    }),
                    Show({
                      when: () => stageW() > 720,
                      children: (sl) => volSlider(sl, 68),
                    }),
                    Show({
                      when: () => props.stage().showDanmaku,
                      children: (s) =>
                        btn(
                          s,
                          () => (props.stage().danmakuEnabled ? 'comment' : 'comment-off'),
                          () => (props.stage().danmakuEnabled ? '关闭弹幕' : '开启弹幕'),
                          act({ kind: 'playerAction', op: 'toggleDanmaku' }),
                          { active: () => props.stage().danmakuEnabled },
                        ),
                    }),
                    Show({
                      when: () => props.stage().liveLines.length > 1,
                      children: (s) =>
                        chip(
                          s,
                          () =>
                            formatLiveLineLabel(
                              props.stage().liveLines,
                              props.stage().liveLineIndex,
                            ),
                          (a) => openLiveMenu('line', a),
                          {
                            a11yLabel: fixed('切换直播线路'),
                            compact: narrowLive,
                            maxTextWidth: chipMaxTextW,
                          },
                        ),
                    }),
                    Show({
                      when: () => props.stage().liveQualities.length > 0,
                      children: (s) =>
                        chip(
                          s,
                          () => {
                            const st = props.stage();
                            return st.liveQualityLabel.length > 0
                              ? st.liveQualityLabel
                              : formatQualityLabel(st.liveQuality, true);
                          },
                          (a) => openLiveMenu('quality', a),
                          {
                            a11yLabel: fixed('切换直播画质'),
                            compact: narrowLive,
                            maxTextWidth: chipMaxTextW,
                          },
                        ),
                    }),
                    btn(
                      ls,
                      () => (props.stage().fullscreen ? 'exit-fullscreen' : 'fullscreen'),
                      () => (props.stage().fullscreen ? '退出全屏' : '全屏'),
                      act({ kind: 'playerAction', op: 'toggleFullscreen' }),
                    ),
                  ),
                );
              },
            }),
          ),
      }),
    ),
    livePopover.node,
  );
}
