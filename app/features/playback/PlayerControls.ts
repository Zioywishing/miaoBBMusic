/**
 * Pure TS Signals playback controls overlay (`PlayerControls` + `PauseCenterBadge`).
 *
 * Enforces `docs/ui-guidelines.md` and `docs/motion-guidelines.md`:
 * - Every interactive button / chip hit target is `>= 44 dp` (`HIT_TARGET_MIN`).
 * - VOD inline & fullscreen NEVER render prev/next buttons; only desktop PiP shows Next when `canNext`.
 * - Landscape fullscreen renders a `44 × 44 dp` (`12 dp` radius) silent lock button on the left
 *   (never shown in portrait fullscreen); locked state hides all other controls with zero Toast.
 * - Pause center glass badge animates strictly on playing -> paused via a `320 ms` back-curve
 *   native `lim-motion` Tween (zero per-frame JS re-entry).
 */

import {
  HitMode,
  SlotKind,
  skia,
  taffy,
  type DrawOp,
  type NodeHandle,
  type SlotHandle,
  type TaffyStyle,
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
import { Icon } from '../../components/Icon';
import type { IconName } from '../../components/icons/lucide';
import { Popover, computePopoverPlacement, type RectBox } from '../../components/Popover';
import { Slider } from '../../components/Slider';
import { Text } from '../../components/Text';
import type { DrawerSectionId } from '../../contracts/drawer';
import type { PlayerStageProjection } from '../../contracts/player';
import { measureAnchorBox } from '../../native/measureAnchor';
import {
  createMatrixTweenController,
  createScalarTweenController,
  type MotionCurveSpec,
} from '../../native/motion';
import type { PlayerActionIntent } from '../../native/uiIntents';
import type { PlayerControlsStore } from '../../stores/player/controls';
import { DURATION } from '../../theme/motion';
import { HIT_TARGET_MIN, RADIUS, color4f, type ThemePalette } from '../../theme/tokens';
import { formatDurationMs } from '../../utils/format';
import { PlayerTimeline } from './PlayerTimeline';
import { quality as formatQualityLabel } from './quality';

export interface PlayerControlsProps {
  readonly stage: Accessor<PlayerStageProjection>;
  readonly controls: PlayerControlsStore;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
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
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onAction: (intent: PlayerActionIntent) => void;
}

const INK = '#f2f3f5';
const BASE = '#0e0f12';
const SCRIM = '#0a0b0e';
const BACK_CURVE: MotionCurveSpec = [0.34, 1.48, 0.64, 1];
const PASS_THROUGH = fixed<VisualSpec>({ hit: HitMode.PassThroughSelf });
const IGNORE_SUBTREE = fixed<VisualSpec>({ hit: HitMode.IgnoreSubtree });

export function formatLiveLineLabel(lines: readonly string[], index: number): string {
  const raw = lines[index]?.trim() ?? '';
  return raw.length === 0 || raw === '线路' ? `线路 ${index + 1}` : raw;
}

function formatLoopBadge(a: number, b: number | null, count: number, compact: boolean): string {
  if (compact) return b === null ? 'A' : 'A-B';
  const base =
    b === null
      ? `A ${formatDurationMs(a)} – …`
      : `A-B ${formatDurationMs(a)}–${formatDurationMs(b)}`;
  return b !== null && count > 0 ? `${base} · ×${count}` : base;
}

function scrimVisual(height: number, top: boolean): VisualSpec {
  return {
    hit: HitMode.PassThroughSelf,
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
      color: () => color4f(INK, opts.active === undefined || opts.active() ? 1 : 0.65),
    }),
  );
}

function StageChipBtn(
  scope: Scope,
  opts: {
    readonly label: Prop<string>;
    readonly a11yLabel?: Prop<string> | undefined;
    readonly icon?: IconName | undefined;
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
        padding: { left: 10, right: 10 },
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
      }),
    ),
  );
}

/** Center pause glass badge animated strictly on playing -> paused via 320 ms back native Tween. */
export function PauseCenterBadge(scope: Scope, props: PauseCenterBadgeProps): LimChild {
  const t = taffy();
  const matrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const opacitySlot = createSlot(scope, SlotKind.Scalar, 0);
  const diameter = computed(() => {
    const w = Math.max(0, props.width());
    const h = Math.max(0, props.height());
    const full = props.stage().fullscreen;
    return Math.max(48, Math.min(w <= 750 ? (full ? 72 : 60) : full ? 88 : 76, w * 0.44, h * 0.44));
  });
  const matrixTween = createMatrixTweenController(scope, matrixSlot.handle, {
    pivot: [untrack(diameter) * 0.5, untrack(diameter) * 0.5],
    initial: [0.72, 0.72, 0, 0],
    curve: BACK_CURVE,
    durationSecs: DURATION.spatial / 1000,
  });
  const opacityTween = createScalarTweenController(scope, opacitySlot.handle, {
    initial: 0,
    curve: 'smooth',
    durationSecs: DURATION.standard / 1000,
  });
  const mounted = signal(false);
  const shouldShow = computed(() => {
    const st = props.stage();
    return (
      props.controls.pauseBadgeActive() &&
      st.active &&
      !st.live &&
      st.paused &&
      !st.ended &&
      !st.audioOnly &&
      (st.error === null || st.error.length === 0) &&
      !props.controls.locked()
    );
  });

  watch(
    scope,
    () => [shouldShow(), props.controls.pauseBadgeSeq(), props.reduced()] as const,
    ([visible, _seq, isReduced]) => {
      const pivot: readonly [number, number] = [untrack(diameter) * 0.5, untrack(diameter) * 0.5];
      if (visible) {
        mounted(true);
        if (isReduced) {
          matrixTween.snap([1, 1, 0, 0], pivot);
          opacityTween.snap(1);
        } else {
          matrixTween.start([1, 1, 0, 0], {
            durationSecs: DURATION.spatial / 1000,
            curve: BACK_CURVE,
            pivot,
            from: [0.72, 0.72, 0, 0],
            reducedMotion: false,
          });
          opacityTween.start(1, {
            durationSecs: DURATION.standard / 1000,
            curve: 'smooth',
            from: 0,
            reducedMotion: false,
          });
        }
      } else if (untrack(mounted)) {
        if (isReduced) {
          matrixTween.snap([0.82, 0.82, 0, 0], pivot);
          opacityTween.snap(0);
          mounted(false);
        } else {
          matrixTween.start([0.82, 0.82, 0, 0], {
            durationSecs: DURATION.standard / 1000,
            curve: 'ease',
            pivot,
            reducedMotion: false,
          });
          opacityTween.start(
            0,
            { durationSecs: DURATION.standard / 1000, curve: 'smooth', reducedMotion: false },
            () => {
              if (!untrack(shouldShow)) mounted(false);
            },
          );
        }
      }
    },
  );

  return Show({
    when: mounted,
    children: (badgeScope) => {
      const tap = useInteractive(badgeScope, props.interactions, {
        onClick: () => props.onAction({ kind: 'playerAction', op: 'toggle' }),
        trackPress: true,
        trackHover: false,
        a11y: { role: A11yRole.Button, label: '继续播放' },
      });
      return LimNode(
        {
          style: computed<TaffyStyle>(() => {
            const sz = diameter();
            return {
              position: t.Position.Absolute,
              display: t.Display.Flex,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              inset: {
                left: t.LengthPercentageAuto.length((props.width() - sz) * 0.5),
                top: t.LengthPercentageAuto.length((props.height() - sz) * 0.5),
              },
              size: { width: t.Dimension.length(sz), height: t.Dimension.length(sz) },
            };
          }),
          visual: (): VisualSpec => {
            const r = diameter() * 0.5;
            return {
              hit: shouldShow() ? HitMode.SelfOnly : HitMode.IgnoreSubtree,
              transform: matrixSlot.handle,
              layer: { opacity: opacitySlot.handle },
              shape: { kind: 'SelfRRect', radius: r },
              underlay: [
                { op: 'shape', paint: { color: color4f(BASE, 0.56), antiAlias: true } },
                {
                  op: 'shape',
                  geometry: { kind: 'SelfRRect', radius: r, inset: 0.5 },
                  paint: {
                    style: 'Stroke',
                    strokeWidth: 1,
                    color: color4f('#ffffff', 0.34),
                    antiAlias: true,
                  },
                },
              ],
            };
          },
          attach: tap.attach,
        },
        Icon(badgeScope, {
          name: fixed('pause'),
          size: computed(() => Math.round(diameter() * 0.38)),
          color: fixed(color4f(INK)),
        }),
      );
    },
  });
}

export function PlayerControls(scope: Scope, props: PlayerControlsProps): LimChild {
  const t = taffy();
  const timeLabelHandleSig = signal<NodeHandle | null>(null);
  const popoverAnchorSig = signal<RectBox>({ x: 0, y: 0, width: 72, height: 36 });

  const isLandscapeFullscreen = computed(() => {
    const st = props.stage();
    return st.fullscreen && !st.pip && props.width() > props.height();
  });
  const isLocked = computed(() => isLandscapeFullscreen() && props.controls.locked());
  const showTopBar = computed(() => {
    const st = props.stage();
    return !isLocked() && !props.controls.boostActive() && (st.fullscreen || !st.drawerOpen);
  });
  const trackWidth = computed(() => {
    const st = props.stage();
    const padX = st.pip ? 10 : props.width() <= 520 ? 10 : 18;
    return Math.max(1, props.width() - padX * 2 - st.safeLeft - st.safeRight);
  });

  const act = (intent: PlayerActionIntent) => () => props.onAction(intent);
  const btn = (
    s: Scope,
    icon: Prop<IconName>,
    label: Prop<string>,
    onClick: (a: readonly [number, number, number, number]) => void,
    extra?: { iconSize?: number; active?: Accessor<boolean> },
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
    extra?: { a11yLabel?: Prop<string>; icon?: IconName },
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

  const openLiveMenu = (
    kind: 'quality' | 'line',
    anchor: readonly [number, number, number, number],
  ): void => {
    const st = untrack(props.stage);
    if (!st.coarse && untrack(props.width) >= 640) {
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
          width: Math.max(80, props.width() - 16),
          height: Math.max(80, props.height() - 16),
        },
        viewportHeight: props.height(),
        panelWidth: 168,
        panelHeight: Math.min(260, Math.max(1, livePopoverItems().length) * HIT_TARGET_MIN + 12),
        align: 'end',
      }),
    ),
    palette: props.palette,
    reduced: props.reduced,
    interactions: props.interactions,
    viewportWidth: props.width,
    viewportHeight: props.height,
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

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        position: t.Position.Absolute,
        inset: { left: t.LengthPercentageAuto.length(0), top: t.LengthPercentageAuto.length(0) },
        size: {
          width: t.Dimension.length(Math.max(0, props.width())),
          height: t.Dimension.length(Math.max(0, props.height())),
        },
      })),
      visual: (): VisualSpec => ({
        hit: props.interactive() ? HitMode.PassThroughSelf : HitMode.IgnoreSubtree,
        layer: { opacity: props.barsAlphaSlot },
      }),
    },
    // Top bar
    Show({
      when: showTopBar,
      children: (topScope) => {
        const headerH = computed(() => (props.stage().pip ? 56 : 68 + props.stage().safeTop));
        return Row(
          topScope,
          {
            align: 'center',
            gap: 4,
            style: computed<TaffyStyle>(() => {
              const st = props.stage();
              const padX = st.pip ? 8 : 12;
              return {
                position: t.Position.Absolute,
                inset: {
                  left: t.LengthPercentageAuto.length(0),
                  top: t.LengthPercentageAuto.length(0),
                },
                size: {
                  width: t.Dimension.length(props.width()),
                  height: t.Dimension.length(headerH()),
                },
                padding: {
                  top: t.LengthPercentage.length(st.pip ? 4 : Math.max(8, st.safeTop + 4)),
                  left: t.LengthPercentage.length(padX + st.safeLeft),
                  right: t.LengthPercentage.length(padX + st.safeRight),
                  bottom: t.LengthPercentage.length(8),
                },
              };
            }),
            visual: computed(() => scrimVisual(headerH(), true)),
          },
          Show({
            when: () => !props.stage().pip,
            children: (s) =>
              btn(s, fixed('back'), fixed('返回'), () => props.onBack(), { iconSize: 20 }),
          }),
          LimNode(
            {
              style: fixed<TaffyStyle>({
                flexGrow: 1,
                flexShrink: 1,
                minSize: { width: t.Dimension.length(0) },
              }),
              visual: IGNORE_SUBTREE,
            },
            Show({
              when: () => props.stage().fullscreen || props.stage().pip || props.width() >= 520,
              children: (s) =>
                Text(s, {
                  text: () => props.stage().title,
                  color: fixed(color4f(INK, 0.94)),
                  fontSize: () => (props.stage().pip ? 12 : 14),
                  fontWeight: fixed(550),
                  maxLines: fixed(1),
                  ellipsis: fixed(true),
                }),
            }),
          ),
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
            fallback: (ts) =>
              Row(
                ts,
                { align: 'center', gap: 2, visual: PASS_THROUGH },
                Show({
                  when: () => props.stage().loopA !== null,
                  children: (ls) =>
                    Row(
                      ls,
                      { align: 'center', gap: 0, visual: PASS_THROUGH },
                      chip(
                        ls,
                        () => {
                          const st = props.stage();
                          return formatLoopBadge(
                            st.loopA ?? 0,
                            st.loopB,
                            st.loopCount,
                            props.width() <= 520,
                          );
                        },
                        (a) => props.onOpenDrawer('loop', a),
                        { a11yLabel: fixed('A-B 循环') },
                      ),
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
                  when: () => {
                    const st = props.stage();
                    return (
                      (st.sleepRemainingMinutes != null && st.sleepRemainingMinutes > 0) ||
                      (st.sleepLabel?.trim().length ?? 0) > 0 ||
                      st.sleepEndOfTrack
                    );
                  },
                  children: (ss) =>
                    chip(
                      ss,
                      () => {
                        const st = props.stage();
                        if (props.width() <= 480 && st.sleepEndOfTrack) return '终';
                        if (st.sleepRemainingMinutes != null && st.sleepRemainingMinutes > 0) {
                          return `${Math.ceil(st.sleepRemainingMinutes)}m`;
                        }
                        if (st.sleepLabel !== undefined && st.sleepLabel.trim().length > 0) {
                          return st.sleepLabel;
                        }
                        return st.sleepEndOfTrack ? '播完本集' : '';
                      },
                      (a) => props.onOpenDrawer('sleep', a),
                      { icon: 'clock', a11yLabel: fixed('定时关闭') },
                    ),
                }),
                Show({
                  when: () =>
                    !props.stage().live && (props.stage().fullscreen || props.width() >= 600),
                  children: (s) =>
                    btn(
                      s,
                      fixed('headphones'),
                      () => (props.stage().audioFocus ? '退出纯听模式' : '切换纯听模式'),
                      () =>
                        props.onAction({
                          kind: 'playerAction',
                          op: 'setAudioFocus',
                          enabled: !untrack(props.stage).audioFocus,
                        }),
                      { active: () => props.stage().audioFocus },
                    ),
                }),
                Show({
                  when: () =>
                    !props.stage().live && props.stage().pipSupported && props.width() >= 500,
                  children: (s) =>
                    btn(
                      s,
                      fixed('pip'),
                      fixed('画中画'),
                      act({ kind: 'playerAction', op: 'togglePip' }),
                    ),
                }),
                Show({
                  when: () =>
                    !props.stage().live &&
                    !props.stage().audioOnly &&
                    (props.stage().fullscreen || props.width() >= 640),
                  children: (s) =>
                    btn(
                      s,
                      fixed('camera'),
                      fixed('截图'),
                      act({ kind: 'playerAction', op: 'screenshot' }),
                    ),
                }),
                btn(ts, fixed('more'), fixed('更多设置'), (a) => props.onOpenDrawer('hub', a), {
                  iconSize: 20,
                }),
              ),
          }),
        );
      },
    }),
    // Landscape fullscreen silent screen-lock button (44x44 dp, 12 dp radius; hidden in portrait)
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
            style: computed<TaffyStyle>(() => {
              const h = props.height();
              const top = Math.max(56, Math.min(Math.max(56, h - 104), (h - HIT_TARGET_MIN) * 0.5));
              return {
                position: t.Position.Absolute,
                display: t.Display.Flex,
                alignItems: t.AlignItems.Center,
                justifyContent: t.JustifyContent.Center,
                inset: {
                  left: t.LengthPercentageAuto.length(Math.max(16, props.stage().safeLeft)),
                  top: t.LengthPercentageAuto.length(top),
                },
                size: {
                  width: t.Dimension.length(HIT_TARGET_MIN),
                  height: t.Dimension.length(HIT_TARGET_MIN),
                },
              };
            }),
            visual: (): VisualSpec => ({
              hit: HitMode.SelfOnly,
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
    // Bottom bar
    Show({
      when: () => !isLocked(),
      children: (botScope) => {
        const footerH = computed(() => {
          const st = props.stage();
          return (st.live ? 68 : st.pip ? 98 : 108) + st.safeBottom;
        });
        return Column(
          botScope,
          {
            justify: 'end',
            style: computed<TaffyStyle>(() => {
              const st = props.stage();
              const padX = st.pip ? 10 : props.width() <= 520 ? 10 : 18;
              return {
                position: t.Position.Absolute,
                inset: {
                  left: t.LengthPercentageAuto.length(0),
                  bottom: t.LengthPercentageAuto.length(0),
                },
                size: {
                  width: t.Dimension.length(props.width()),
                  height: t.Dimension.length(footerH()),
                },
                padding: {
                  left: t.LengthPercentage.length(padX + st.safeLeft),
                  right: t.LengthPercentage.length(padX + st.safeRight),
                  bottom: t.LengthPercentage.length(Math.max(6, st.safeBottom)),
                },
              };
            }),
            visual: computed(() => scrimVisual(footerH(), false)),
          },
          // VOD bar (strictly NO prev/next in inline/fullscreen; only Next in desktop PiP when canNext)
          Show({
            when: () => !props.stage().live,
            children: (vs) => [
              PlayerTimeline(vs, {
                stage: props.stage,
                controls: props.controls,
                width: trackWidth,
                interactions: props.interactions,
                reduced: props.reduced,
                timeLabelNode: timeLabelHandleSig,
                labelWidth: computed(() => Math.max(76, Math.min(148, trackWidth() * 0.32))),
                labelHeight: fixed(20),
                onAction: props.onAction,
              }),
              Row(
                vs,
                { width: '100%', align: 'center', gap: 2, visual: PASS_THROUGH },
                btn(
                  vs,
                  () => (props.stage().paused || props.stage().ended ? 'play' : 'pause'),
                  () => (props.stage().paused || props.stage().ended ? '播放' : '暂停'),
                  act({ kind: 'playerAction', op: 'toggle' }),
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
                        width: t.Dimension.length(Math.max(76, Math.min(148, trackWidth() * 0.32))),
                        height: t.Dimension.length(20),
                      },
                    })),
                    visual: IGNORE_SUBTREE,
                    onMountNode: (h) => timeLabelHandleSig(h),
                    onUnmountNode: () => timeLabelHandleSig(null),
                  }),
                ),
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
                  fallback: (ss) =>
                    Row(
                      ss,
                      { align: 'center', gap: 2, visual: PASS_THROUGH },
                      Show({
                        when: () => props.width() > 520,
                        children: (volS) =>
                          Row(
                            volS,
                            { align: 'center', gap: 4, visual: PASS_THROUGH },
                            btn(
                              volS,
                              () => (props.stage().muted ? 'muted' : 'volume'),
                              () => (props.stage().muted ? '取消静音' : '静音'),
                              act({ kind: 'playerAction', op: 'toggleMute' }),
                            ),
                            Show({
                              when: () => !props.stage().coarse && props.width() > 860,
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
                        when: () => props.stage().showSubtitles && props.width() > 560,
                        children: (s) =>
                          btn(
                            s,
                            fixed('captions'),
                            () => (props.stage().subtitlesEnabled ? '关闭字幕' : '开启字幕'),
                            act({ kind: 'playerAction', op: 'toggleSubtitles' }),
                            { active: () => props.stage().subtitlesEnabled },
                          ),
                      }),
                      Show({
                        when: () => props.width() > 520,
                        children: (s) =>
                          chip(s, fixed('清晰度'), (a) => props.onOpenDrawer('quality', a)),
                      }),
                      chip(
                        ss,
                        () => {
                          const sp = props.stage().speed;
                          return Math.abs(sp - 1) < 0.001 ? '倍速' : `${sp}×`;
                        },
                        (a) => props.onOpenDrawer('speed', a),
                        { a11yLabel: fixed('播放倍速') },
                      ),
                      btn(
                        ss,
                        () => (props.stage().fullscreen ? 'exit-fullscreen' : 'fullscreen'),
                        () => (props.stage().fullscreen ? '退出全屏' : '全屏'),
                        act({ kind: 'playerAction', op: 'toggleFullscreen' }),
                      ),
                    ),
                }),
              ),
            ],
          }),
          // Live bar
          Show({
            when: () => props.stage().live,
            children: (ls) =>
              Row(
                ls,
                { width: '100%', align: 'center', gap: 2, visual: PASS_THROUGH },
                btn(
                  ls,
                  () => (props.stage().paused ? 'play' : 'pause'),
                  () => (props.stage().paused ? '播放' : '暂停'),
                  act({ kind: 'playerAction', op: 'toggle' }),
                ),
                btn(
                  ls,
                  fixed('refresh'),
                  fixed('刷新直播流'),
                  act({ kind: 'playerAction', op: 'retry' }),
                ),
                Show({
                  when: () => props.width() > 380,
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
                            { op: 'shape', paint: { color: color4f(BASE, 0.64), antiAlias: true } },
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
                            { op: 'shape', paint: { color: color4f('#fb5a7a'), antiAlias: true } },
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
                Spacer(),
                btn(
                  ls,
                  () => (props.stage().muted ? 'muted' : 'volume'),
                  () => (props.stage().muted ? '取消静音' : '静音'),
                  act({ kind: 'playerAction', op: 'toggleMute' }),
                ),
                Show({
                  when: () => !props.stage().coarse && props.width() > 720,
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
                        formatLiveLineLabel(props.stage().liveLines, props.stage().liveLineIndex),
                      (a) => openLiveMenu('line', a),
                      { a11yLabel: fixed('切换直播线路') },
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
                      { a11yLabel: fixed('切换直播画质') },
                    ),
                }),
                btn(
                  ls,
                  () => (props.stage().fullscreen ? 'exit-fullscreen' : 'fullscreen'),
                  () => (props.stage().fullscreen ? '退出全屏' : '全屏'),
                  act({ kind: 'playerAction', op: 'toggleFullscreen' }),
                ),
              ),
          }),
        );
      },
    }),
    livePopover.node,
  );
}
