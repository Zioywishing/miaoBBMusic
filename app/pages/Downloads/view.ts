import {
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
  type LimSlotRef,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  SlotKind,
  skia,
  taffy,
  type Color4f,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Chip,
  Column,
  EmptyState,
  Flex,
  Icon,
  Image,
  RetryState,
  Row,
  SegmentedControl,
  Skeleton,
  Text,
  VirtualList,
  createTabContentFade,
  type IconName,
  type SpacingInput,
  type VirtualListController,
} from '../../components';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { DownloadItemProjection, DownloadsProjection, M2PageFrame } from '../../contracts/m2';
import type { PageInput } from '../../contracts/sections';
import { observeNodeLayout } from '../../native/layoutMeasure';
import { createElasticController, createSpringController } from '../../native/motion';
import { emitUiIntent } from '../../native/uiIntents';
import {
  DEFAULT_DOWNLOADS_PROJECTION,
  DOWNLOADS_WARNING_TEXT,
  DOWNLOAD_QUOTA_PRESETS,
  createDownloadsPageStore,
  isDownloadItemCompleted,
  isDownloadItemFailed,
  isDownloadItemPaused,
  isDownloadItemTrackable,
  normalizeDownloadTab,
  type DownloadsPageStore,
} from '../../stores/downloads/page';
import { SPRING_PRESETS } from '../../theme/motion';
import {
  NARROW_BREAKPOINT,
  TYPOGRAPHY,
  color4f,
  edgeMargin,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';

export const DOWNLOADS_MAX_WIDTH = 768;
export const DOWNLOADS_CARD_RADIUS = 16;
export const DOWNLOADS_EMPTY_CARD_HEIGHT = 236;

const MOBILE_BREAKPOINT = 600;
const SMALL_BREAKPOINT = 420;
const TINY_BREAKPOINT = 380;
const SEGMENTED_MAX_WIDTH = 312;
const SKELETON_ROW_KEYS = [0, 1, 2, 3] as const;
const EMPTY_LIST: readonly DownloadItemProjection[] = Object.freeze([]);
const VIDEO_ASPECT_RATIO = 9 / 16;
const DISCLOSURE_SLIDE_Y = -6;
const PLAY_BADGE_BG_HEX = '#0e0f12';
const PLAY_BADGE_ALPHA_IDLE = 128 / 255;
const PLAY_BADGE_ALPHA_HOVER = 184 / 255;
const DANGER_SOFT_ALPHA_LIGHT = 23 / 255;
const DANGER_SOFT_ALPHA_DARK = 33 / 255;
const DANGER_SOFT_HOVER_ALPHA_LIGHT = 36 / 255;
const DANGER_SOFT_HOVER_ALPHA_DARK = 48 / 255;

export type DownloadsPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface DownloadsPageContext {
  readonly address: Accessor<DownloadsPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

export interface MountedDownloadsPage {
  readonly node: LimChild;
  readonly sync: (address: DownloadsPageAddress) => void;
}

export interface DownloadsViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<M2PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: DownloadsPageStore;
  readonly interactions: InteractionRegistry;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
}

export interface DownloadsContentGeometry {
  readonly contentWidth: number;
  readonly paddingLeft: number;
  readonly paddingRight: number;
  readonly paddingTop: number;
  readonly paddingBottom: number;
}

export function computeDownloadControlHeight(width: number, coarse: boolean): number {
  return coarse || width <= MOBILE_BREAKPOINT ? 44 : 36;
}

export function computeDownloadsContentGeometry(
  width: number,
  frame: M2PageFrame,
): DownloadsContentGeometry {
  const contentWidth = Math.max(1, Math.min(frame.width, DOWNLOADS_MAX_WIDTH));
  const paddingLeft = Math.max(0, frame.x + (frame.width - contentWidth) * 0.5);
  const paddingRight = Math.max(0, width - paddingLeft - contentWidth);
  return {
    contentWidth,
    paddingLeft,
    paddingRight,
    paddingTop: frame.y + 8,
    paddingBottom: frame.bottom + 24,
  };
}

export function computeStorageCardHeight(opts: {
  readonly width: number;
  readonly contentWidth: number;
  readonly coarse: boolean;
  readonly loading: boolean;
  readonly quotaExpanded: boolean;
  readonly warning: boolean;
  readonly canClearAll: boolean;
}): number {
  const mobile = opts.width <= MOBILE_BREAKPOINT;
  const desktop = opts.width > NARROW_BREAKPOINT;
  const ctl = computeDownloadControlHeight(opts.width, opts.coarse);
  const py = mobile ? 16 : 18;
  const px = mobile ? 17 : 21;
  const innerW = Math.max(1, opts.contentWidth - px * 2);
  const headingH = desktop ? 52 : 20;
  const wrapTools = opts.loading
    ? opts.width <= SMALL_BREAKPOINT
    : opts.width <= SMALL_BREAKPOINT || innerW < (opts.canClearAll ? 360 : 250);
  const topH = wrapTools ? headingH + 10 + ctl : Math.max(headingH, ctl);
  let presetsH = 0;
  if (!opts.loading && opts.quotaExpanded) {
    const presetRows = innerW < 368 ? 2 : 1;
    presetsH = 12 + presetRows * ctl + (presetRows - 1) * 8;
  }
  const warningH = !opts.loading && opts.warning ? 28 : 0;
  return py * 2 + topH + presetsH + 14 + 6 + warningH;
}

export function computeDownloadItemHeight(
  width: number,
  coarse: boolean,
  item?: DownloadItemProjection,
): number {
  const small = width <= SMALL_BREAKPOINT;
  const mobile = width <= MOBILE_BREAKPOINT;
  const ctl = computeDownloadControlHeight(width, coarse);
  const py = small ? 14 : mobile ? 13 : 14;
  const failed = item !== undefined && isDownloadItemFailed(item);
  const trackable = item !== undefined && isDownloadItemTrackable(item);
  if (small) {
    const firstBand = 44;
    const statusBand = failed ? 36 : trackable ? 30 : 20;
    const secondBand = Math.max(ctl, statusBand);
    return py * 2 + firstBand + 8 + secondBand;
  }
  const thumbH = 104 * VIDEO_ASPECT_RATIO;
  const copyH = 42 + 4 + (failed ? 36 : trackable ? 28 : 18);
  const bodyH = Math.max(thumbH, copyH, ctl);
  return Math.ceil(py * 2 + bodyH);
}

function clampProgress(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(1, value));
}

function createDisclosureMotion(
  scope: Scope,
  reduced: Accessor<boolean>,
): {
  readonly opacity: LimSlotRef<SlotKind.Scalar>;
  readonly transform: LimSlotRef<SlotKind.Matrix>;
} {
  const isReducedInitial = untrack(reduced);
  const opacity = createSlot(scope, SlotKind.Scalar, isReducedInitial ? 1.0 : 0.0);
  const transform = createSlot(
    scope,
    SlotKind.Matrix,
    isReducedInitial ? skia().Matrix.identity() : skia().Matrix.translate(0, DISCLOSURE_SLIDE_Y),
  );

  const opacitySpring = createSpringController(scope, opacity.handle, {
    stiffness: SPRING_PRESETS.standard.stiffness,
    damping: SPRING_PRESETS.standard.damping,
    mass: SPRING_PRESETS.standard.mass,
    initial: isReducedInitial ? 1.0 : 0.0,
  });
  const translateCtrl = createElasticController(scope, transform.handle, {
    pivotX: 0,
    pivotY: 0,
    stiffnessX: SPRING_PRESETS.standard.stiffness,
    dampingX: SPRING_PRESETS.standard.damping,
    stiffnessY: SPRING_PRESETS.standard.stiffness,
    dampingY: SPRING_PRESETS.standard.damping,
    stiffnessPos: SPRING_PRESETS.standard.stiffness,
    dampingPos: SPRING_PRESETS.standard.damping,
    mass: SPRING_PRESETS.standard.mass,
  });

  if (isReducedInitial) {
    opacitySpring.snap(1.0);
    translateCtrl.snap(1, 1, 0, 0);
  } else {
    opacitySpring.setTarget(1.0);
    translateCtrl.snap(1, 1, 0, DISCLOSURE_SLIDE_Y);
    translateCtrl.setTarget(1, 1, 0, 0);
  }

  watch(scope, reduced, (nowReduced) => {
    if (nowReduced) {
      opacitySpring.snap(1.0);
      translateCtrl.snap(1, 1, 0, 0);
    }
  });

  return { opacity, transform };
}

interface CapsulePillProps {
  readonly label: Prop<string>;
  readonly trailingIcon?: Accessor<IconName> | undefined;
  readonly tone: 'soft' | 'dangerSoft';
  readonly height: Accessor<number>;
  readonly disabled?: Accessor<boolean> | undefined;
  readonly expanded?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onClick: () => void;
}

function CapsulePillButton(scope: Scope, props: CapsulePillProps): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
  const isDisabled = (): boolean => props.disabled?.() === true;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!isDisabled()) {
        props.onClick();
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: readProp(props.label),
      disabled: isDisabled(),
      ...(props.expanded !== undefined ? { expanded: props.expanded() } : {}),
    }),
  });

  const fgColor = computed<Color4f>(() => {
    const p = props.palette();
    return color4f(props.tone === 'dangerSoft' ? p.danger : p.ink);
  });

  const style = computed<TaffyStyle>(() => {
    const h = props.height();
    return {
      display: t.Display.Flex,
      flexDirection: t.FlexDirection.Row,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      flexShrink: 0,
      gap: { width: t.LengthPercentage.length(6) },
      size: { height: t.Dimension.length(h) },
      padding: {
        left: t.LengthPercentage.length(13),
        right: t.LengthPercentage.length(13),
      },
    };
  });

  const visual = (): VisualSpec => {
    const p = props.palette();
    const h = props.height();
    const disabled = isDisabled();
    const pressed = !disabled && interactive.pressed();
    const hovered = !disabled && !props.reduced() && interactive.hovered();
    const box = measured();
    const hasBounds = box !== null && box.width > 0 && box.height > 0;
    const w = hasBounds ? box.width : 0;
    const resolvedH = hasBounds ? box.height : h;
    const radius = resolvedH * 0.5;
    const shape: NodeShape = hasBounds
      ? {
          kind: 'RRect',
          rect: { x: 0, y: 0, width: w, height: resolvedH },
          radius,
        }
      : { kind: 'SelfBox' };

    const bgColor: Color4f =
      props.tone === 'dangerSoft'
        ? color4f(
            p.danger,
            hovered
              ? p.dark
                ? DANGER_SOFT_HOVER_ALPHA_DARK
                : DANGER_SOFT_HOVER_ALPHA_LIGHT
              : p.dark
                ? DANGER_SOFT_ALPHA_DARK
                : DANGER_SOFT_ALPHA_LIGHT,
          )
        : color4f(hovered ? p.hover : p.soft);

    const underlay: DrawOp[] = [{ op: 'shape', paint: { color: bgColor, antiAlias: true } }];
    if (props.tone === 'soft' && hasBounds && w > 1 && resolvedH > 1) {
      underlay.push({
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 0.5, y: 0.5, width: w - 1, height: resolvedH - 1 },
          radius: Math.max(0, radius - 0.5),
        },
        paint: {
          style: 'Stroke',
          strokeWidth: 1,
          color: color4f(p.line),
          antiAlias: true,
        },
      });
    }

    const spec: VisualSpec = {
      shape,
      hit: HitMode.Auto,
      underlay,
    };
    if (disabled) {
      spec.layer = { opacity: 0.45 };
    } else if (pressed) {
      spec.layer = { opacity: 0.78 };
    }
    return spec;
  };

  let unobservePill: (() => void) | undefined;
  const onMountNode = (handle: NodeHandle): void => {
    unobservePill?.();
    unobservePill = observeNodeLayout(handle, (box) => {
      const prev = measured();
      if (
        prev === null ||
        Math.abs(prev.width - box.width) > 0.25 ||
        Math.abs(prev.height - box.height) > 0.25
      ) {
        measured(box);
      }
    });
  };

  return LimNode(
    {
      style,
      visual,
      attach: interactive.attach,
      onMountNode,
      onUnmountNode: () => {
        unobservePill?.();
        unobservePill = undefined;
        measured(null);
      },
    },
    Text(scope, {
      text: props.label,
      fontSize: fixed(TYPOGRAPHY.caption),
      fontWeight: fixed(500),
      color: fgColor,
      maxLines: fixed(1),
    }),
    Show({
      when: () => props.trailingIcon?.() ?? null,
      children: (iconScope, name) =>
        Icon(iconScope, {
          name,
          size: fixed(14),
          color: fgColor,
        }),
    }),
  );
}

interface CircleIconButtonProps {
  readonly icon: Prop<IconName>;
  readonly a11yLabel: Prop<string>;
  readonly size: Accessor<number>;
  readonly disabled?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onClick: () => void;
}

function CircleIconButton(scope: Scope, props: CircleIconButtonProps): LimChild {
  const t = taffy();
  const isDisabled = (): boolean => props.disabled?.() === true;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!isDisabled()) {
        props.onClick();
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: readProp(props.a11yLabel),
      disabled: isDisabled(),
    }),
  });

  const style = computed<TaffyStyle>(() => {
    const sz = props.size();
    return {
      display: t.Display.Flex,
      flexDirection: t.FlexDirection.Row,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      flexShrink: 0,
      size: {
        width: t.Dimension.length(sz),
        height: t.Dimension.length(sz),
      },
    };
  });

  const visual = (): VisualSpec => {
    const p = props.palette();
    const sz = props.size();
    const disabled = isDisabled();
    const pressed = !disabled && interactive.pressed();
    const hovered = !disabled && !props.reduced() && interactive.hovered();
    const radius = sz * 0.5;
    const shape: NodeShape = {
      kind: 'RRect',
      rect: { x: 0, y: 0, width: sz, height: sz },
      radius,
    };
    const spec: VisualSpec = {
      shape,
      hit: HitMode.Auto,
      ...(hovered
        ? {
            underlay: [
              {
                op: 'shape',
                paint: { color: color4f(p.hover), antiAlias: true },
              },
            ],
          }
        : {}),
    };
    if (disabled) {
      spec.layer = { opacity: 0.4 };
    } else if (pressed) {
      spec.layer = { opacity: 0.68 };
    }
    return spec;
  };

  return LimNode(
    {
      style,
      visual,
      attach: interactive.attach,
    },
    Icon(scope, {
      name: props.icon,
      size: fixed(16),
      color: () => color4f(props.palette().ink),
    }),
  );
}

interface BatchCheckboxProps {
  readonly label: Accessor<string>;
  readonly selected: Accessor<boolean>;
  readonly size: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly onToggle: () => void;
}

function BatchCheckboxButton(scope: Scope, props: BatchCheckboxProps): LimChild {
  const t = taffy();
  const circleSize = 22;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onToggle(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.label(),
      selected: props.selected(),
      toggled: props.selected(),
    }),
  });

  const outerStyle = computed<TaffyStyle>(() => {
    const sz = props.size();
    return {
      display: t.Display.Flex,
      flexDirection: t.FlexDirection.Row,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      flexShrink: 0,
      size: {
        width: t.Dimension.length(sz),
        height: t.Dimension.length(sz),
      },
    };
  });

  const outerVisual = (): VisualSpec => ({
    hit: HitMode.Auto,
    ...(interactive.pressed() ? { layer: { opacity: 0.72 } } : {}),
  });

  const boxStyle = fixed<TaffyStyle>({
    display: t.Display.Flex,
    flexDirection: t.FlexDirection.Row,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    flexShrink: 0,
    size: {
      width: t.Dimension.length(circleSize),
      height: t.Dimension.length(circleSize),
    },
  });

  const boxVisual = (): VisualSpec => {
    const p = props.palette();
    const checked = props.selected();
    const r = circleSize * 0.5;
    const shape: NodeShape = {
      kind: 'RRect',
      rect: { x: 0, y: 0, width: circleSize, height: circleSize },
      radius: r,
    };
    const underlay: DrawOp[] = checked
      ? [{ op: 'shape', paint: { color: color4f(p.cta), antiAlias: true } }]
      : [
          {
            op: 'shape',
            geometry: {
              kind: 'RRect',
              rect: { x: 0.75, y: 0.75, width: circleSize - 1.5, height: circleSize - 1.5 },
              radius: r - 0.75,
            },
            paint: {
              style: 'Stroke',
              strokeWidth: 1.5,
              color: color4f(p.strong),
              antiAlias: true,
            },
          },
        ];
    return {
      shape,
      hit: HitMode.IgnoreSubtree,
      underlay,
    };
  };

  return LimNode(
    {
      style: outerStyle,
      visual: outerVisual,
      attach: interactive.attach,
    },
    LimNode(
      {
        style: boxStyle,
        visual: boxVisual,
      },
      Show({
        when: props.selected,
        children: (iconScope) =>
          Icon(iconScope, {
            name: fixed('check'),
            size: fixed(13),
            color: () => color4f(props.palette().onCta),
          }),
      }),
    ),
  );
}

export function DownloadsView(scope: Scope, props: DownloadsViewProps): LimChild {
  const t = taffy();

  const palette = computed(() => resolvePalette(props.dark()));
  const isDesktop = computed(() => props.width() > NARROW_BREAKPOINT);
  const isMobile = computed(() => props.width() <= MOBILE_BREAKPOINT);
  const isSmall = computed(() => props.width() <= SMALL_BREAKPOINT);
  const isTiny = computed(() => props.width() <= TINY_BREAKPOINT);

  const ctlHeight = computed(() =>
    computeDownloadControlHeight(props.width(), props.store.coarse()),
  );

  const geometry = computed(() => computeDownloadsContentGeometry(props.width(), props.frame()));
  const contentWidth = computed(() => geometry().contentWidth);

  const pagePadding = computed<SpacingInput>(() => {
    const g = geometry();
    return {
      left: g.paddingLeft,
      right: g.paddingRight,
      top: g.paddingTop,
      bottom: g.paddingBottom,
    };
  });

  const cardPadX = computed(() => (isMobile() ? 17 : 21));
  const cardPadY = computed(() => (isMobile() ? 16 : 18));
  const cardInnerWidth = computed(() => Math.max(1, contentWidth() - cardPadX() * 2));
  const storageCardPadding = computed<SpacingInput>(() => ({
    top: cardPadY(),
    bottom: cardPadY(),
    left: cardPadX(),
    right: cardPadX(),
  }));

  const storageCardHeight = computed(() =>
    computeStorageCardHeight({
      width: props.width(),
      contentWidth: contentWidth(),
      coarse: props.store.coarse(),
      loading: props.store.showSkeleton(),
      quotaExpanded: props.store.quotaExpanded(),
      warning: props.store.warning(),
      canClearAll: props.store.canClearAll(),
    }),
  );

  const wrapStorageTools = computed(() => {
    if (props.store.showSkeleton()) return isSmall();
    return isSmall() || cardInnerWidth() < (props.store.canClearAll() ? 360 : 250);
  });

  const segmentedWidth = computed(() => Math.min(contentWidth(), SEGMENTED_MAX_WIDTH));
  const initialSegmentedHeight = untrack(() =>
    props.store.coarse() || (props.width() <= MOBILE_BREAKPOINT && props.width() > TINY_BREAKPOINT)
      ? 44
      : 40,
  );
  const skeletonRowHeight = computed(() =>
    computeDownloadItemHeight(props.width(), props.store.coarse()),
  );

  // Shared 160 ms fade-in slot synchronized with 3-tab SegmentedControl switches.
  const contentFadeSlot = createTabContentFade(scope, props.store.tab, props.reduced);

  const initialFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'initial' && props.store.visibleItems().length === 0
      ? f
      : null;
  });
  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'refresh' ? f : null;
  });
  const appendFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'append' ? f : null;
  });

  const listItems = computed<readonly DownloadItemProjection[]>(() =>
    props.store.showSkeleton() ? EMPTY_LIST : props.store.visibleItems(),
  );

  // -------------------------------------------------------------------------
  // 1. Storage Summary Card
  // -------------------------------------------------------------------------
  function buildStorageSummaryCard(headerScope: Scope): LimChild {
    const headingHeight = computed(() => (isDesktop() ? 52 : 20));
    const topBlockHeight = computed(() => {
      const h = headingHeight();
      const c = ctlHeight();
      return wrapStorageTools() ? h + 10 + c : Math.max(h, c);
    });

    const summarySkeletonContent = (skelScope: Scope): LimChild =>
      Column(
        skelScope,
        {
          width: cardInnerWidth,
          shrink: 0,
        },
        Flex(
          skelScope,
          {
            width: cardInnerWidth,
            height: topBlockHeight,
            direction: () => (wrapStorageTools() ? 'column' : 'row'),
            align: () => (wrapStorageTools() ? 'start' : 'center'),
            justify: () => (wrapStorageTools() ? 'start' : 'between'),
            gap: () => (wrapStorageTools() ? 10 : 12),
            shrink: 0,
          },
          Column(
            skelScope,
            {
              height: headingHeight,
              justify: 'center',
              gap: 6,
              shrink: 0,
            },
            Show({
              when: isDesktop,
              children: (titleScope) =>
                Text(titleScope, {
                  text: fixed('离线缓存'),
                  fontSize: fixed(20),
                  fontWeight: fixed(700),
                  lineHeight: fixed(28),
                  color: () => color4f(palette().ink),
                  maxLines: fixed(1),
                  a11yRole: fixed(A11yRole.Heading),
                  a11yLevel: fixed(1),
                }),
            }),
            Skeleton(skelScope, {
              width: () => Math.min(136, cardInnerWidth()),
              height: fixed(14),
              radius: fixed(6),
              color: () => color4f(palette().soft),
            }),
          ),
          Skeleton(skelScope, {
            width: () => Math.min(112, cardInnerWidth()),
            height: ctlHeight,
            radius: () => ctlHeight() * 0.5,
            color: () => color4f(palette().soft),
          }),
        ),
        Skeleton(skelScope, {
          width: cardInnerWidth,
          height: fixed(6),
          radius: fixed(3),
          color: () => color4f(palette().soft),
          style: fixed({
            margin: { top: t.LengthPercentageAuto.length(14) },
          }),
        }),
      );

    const summaryReadyContent = (readyScope: Scope): LimChild =>
      Column(
        readyScope,
        {
          width: cardInnerWidth,
          shrink: 0,
        },
        Flex(
          readyScope,
          {
            width: cardInnerWidth,
            height: topBlockHeight,
            direction: () => (wrapStorageTools() ? 'column' : 'row'),
            align: () => (wrapStorageTools() ? 'start' : 'center'),
            justify: () => (wrapStorageTools() ? 'start' : 'between'),
            gap: () => (wrapStorageTools() ? 10 : 12),
            shrink: 0,
          },
          Column(
            readyScope,
            {
              height: headingHeight,
              justify: 'center',
              gap: 4,
              shrink: 1,
              minWidth: 0,
            },
            Show({
              when: isDesktop,
              children: (titleScope) =>
                Text(titleScope, {
                  text: fixed('离线缓存'),
                  fontSize: fixed(20),
                  fontWeight: fixed(700),
                  lineHeight: fixed(28),
                  color: () => color4f(palette().ink),
                  maxLines: fixed(1),
                  a11yRole: fixed(A11yRole.Heading),
                  a11yLevel: fixed(1),
                }),
            }),
            Text(readyScope, {
              text: props.store.usageSummary,
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(400),
              lineHeight: fixed(20),
              color: () => color4f(palette().muted),
              maxLines: fixed(1),
            }),
          ),
          Row(
            readyScope,
            {
              align: 'center',
              justify: () => (wrapStorageTools() ? 'between' : 'end'),
              width: () => (wrapStorageTools() ? cardInnerWidth() : 'auto'),
              gap: 8,
              shrink: 0,
            },
            CapsulePillButton(readyScope, {
              label: () => `上限 ${props.store.quotaLabel()}`,
              trailingIcon: () => (props.store.quotaExpanded() ? 'up' : 'down'),
              tone: 'soft',
              height: ctlHeight,
              expanded: props.store.quotaExpanded,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onClick: () => props.store.toggleQuotaExpanded(),
            }),
            Show({
              when: props.store.canClearAll,
              children: (clearScope) =>
                CapsulePillButton(clearScope, {
                  label: fixed('清空全部'),
                  tone: 'dangerSoft',
                  height: ctlHeight,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: () => props.store.clearAll(),
                }),
            }),
          ),
        ),
        Show({
          when: props.store.quotaExpanded,
          children: (presetScope) => {
            const motion = createDisclosureMotion(presetScope, props.reduced);
            const chipHitH = untrack(ctlHeight);
            return Row(
              presetScope,
              {
                width: cardInnerWidth,
                wrap: true,
                align: 'center',
                gap: 8,
                shrink: 0,
                style: fixed({
                  margin: { top: t.LengthPercentageAuto.length(12) },
                }),
                visual: fixed({
                  hit: HitMode.PassThroughSelf,
                  transform: motion.transform.handle,
                  layer: { opacity: motion.opacity.handle },
                }),
              },
              ...DOWNLOAD_QUOTA_PRESETS.map((gb) =>
                Chip(presetScope, {
                  label: `${gb} GB`,
                  selected: () => props.store.activeQuotaGb() === gb,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                  minHitHeight: chipHitH,
                  onClick: () => props.store.selectQuota(gb),
                }),
              ),
            );
          },
        }),
        LimNode({
          style: () => ({
            flexShrink: 0,
            margin: { top: t.LengthPercentageAuto.length(14) },
            size: {
              width: t.Dimension.length(cardInnerWidth()),
              height: t.Dimension.length(6),
            },
          }),
          visual: (): VisualSpec => {
            const p = palette();
            const trackW = cardInnerWidth();
            const ratio = props.store.usageRatio();
            const isWarning = props.store.warning();
            const fillW = Math.max(0, Math.min(trackW, trackW * ratio));
            const content: DrawOp[] = [
              {
                op: 'shape',
                geometry: {
                  kind: 'RRect',
                  rect: { x: 0, y: 0, width: trackW, height: 6 },
                  radius: 3,
                },
                paint: { color: color4f(p.soft), antiAlias: true },
              },
            ];
            if (fillW > 0) {
              content.push({
                op: 'shape',
                geometry: {
                  kind: 'RRect',
                  rect: { x: 0, y: 0, width: fillW, height: 6 },
                  radius: Math.min(3, fillW * 0.5),
                },
                paint: {
                  color: color4f(isWarning ? p.danger : p.cta),
                  antiAlias: true,
                },
              });
            }
            return {
              hit: HitMode.IgnoreSubtree,
              content,
            };
          },
        }),
        Show({
          when: props.store.warning,
          children: (warnScope) =>
            Text(warnScope, {
              text: fixed(DOWNLOADS_WARNING_TEXT),
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              lineHeight: fixed(18),
              color: () => color4f(palette().danger),
              maxLines: fixed(1),
              style: fixed({
                margin: { top: t.LengthPercentageAuto.length(10) },
              }),
            }),
        }),
      );

    return Card(
      headerScope,
      {
        palette,
        width: contentWidth,
        height: storageCardHeight,
        radius: DOWNLOADS_CARD_RADIUS,
        outlined: true,
        padding: storageCardPadding,
        style: fixed({ flexShrink: 0 }),
      },
      Show({
        when: props.store.showSkeleton,
        fallback: summaryReadyContent,
        children: summarySkeletonContent,
      }),
    );
  }

  // -------------------------------------------------------------------------
  // 2. Filter SegmentedControl + Toolbar + Batch Action Bar
  // -------------------------------------------------------------------------
  function buildFilterToolbar(): LimChild {
    const filterSkeleton = (skelScope: Scope): LimChild => {
      const sw = computed(() => Math.min(contentWidth(), 288));
      const sh = computed(() => (isMobile() && !isTiny() ? 44 : 40));
      return LimNode(
        {
          style: () => ({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Row,
            alignItems: t.AlignItems.Center,
            flexShrink: 0,
            padding: {
              top: t.LengthPercentage.length(3),
              right: t.LengthPercentage.length(3),
              bottom: t.LengthPercentage.length(3),
              left: t.LengthPercentage.length(3),
            },
            size: {
              width: t.Dimension.length(sw()),
              height: t.Dimension.length(sh()),
            },
          }),
          visual: (): VisualSpec => {
            const p = palette();
            const w = sw();
            const h = sh();
            return {
              shape: {
                kind: 'RRect',
                rect: { x: 0, y: 0, width: w, height: h },
                radius: 12,
              },
              hit: HitMode.IgnoreSubtree,
              underlay: [
                { op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } },
                {
                  op: 'shape',
                  geometry: {
                    kind: 'RRect',
                    rect: { x: 0.5, y: 0.5, width: Math.max(0, w - 1), height: Math.max(0, h - 1) },
                    radius: 11.5,
                  },
                  paint: {
                    style: 'Stroke',
                    strokeWidth: 1,
                    color: color4f(p.line),
                    antiAlias: true,
                  },
                },
              ],
            };
          },
        },
        ...[0, 1, 2].map((idx) =>
          LimNode(
            {
              style: () => ({
                display: t.Display.Flex,
                alignItems: t.AlignItems.Center,
                justifyContent: t.JustifyContent.Center,
                flexGrow: 1,
                flexBasis: t.Dimension.length(0),
                size: { height: t.Dimension.percent(1) },
              }),
              visual: (): VisualSpec => {
                const p = palette();
                const cellW = Math.max(0, (sw() - 6) / 3);
                const cellH = Math.max(0, sh() - 6);
                return {
                  hit: HitMode.IgnoreSubtree,
                  ...(idx === 0
                    ? {
                        shape: {
                          kind: 'RRect',
                          rect: { x: 0, y: 0, width: cellW, height: cellH },
                          radius: 9,
                        },
                        underlay: [
                          {
                            op: 'shape',
                            paint: { color: color4f(p.surfaceElevated), antiAlias: true },
                          },
                        ],
                      }
                    : {}),
                };
              },
            },
            Skeleton(skelScope, {
              width: fixed(36),
              height: fixed(12),
              radius: fixed(6),
              color: () => color4f(palette().soft),
            }),
          ),
        ),
      );
    };

    const filterReady = (readyScope: Scope): LimChild => {
      const btnMinHit = untrack(ctlHeight);
      return Column(
        readyScope,
        {
          width: contentWidth,
          gap: 10,
          shrink: 0,
        },
        Row(
          readyScope,
          {
            width: contentWidth,
            wrap: true,
            align: 'center',
            justify: 'between',
            rowGap: 10,
            columnGap: 10,
            shrink: 0,
          },
          SegmentedControl(readyScope, {
            items: props.store.tabs,
            activeId: props.store.tab,
            onSelect: (id) => props.store.selectTab(id),
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            width: segmentedWidth,
            height: initialSegmentedHeight,
            pill: true,
          }),
          Row(
            readyScope,
            {
              align: 'center',
              gap: 8,
              wrap: true,
              shrink: 0,
            },
            Show({
              when: props.store.canPlayAll,
              children: (playScope) =>
                Button(playScope, {
                  variant: 'secondary',
                  icon: fixed('play'),
                  label: fixed('全部连播'),
                  fontSize: () => (isTiny() ? TYPOGRAPHY.micro : TYPOGRAPHY.caption),
                  fontWeight: fixed(500),
                  iconSize: fixed(14),
                  minHitHeight: btnMinHit,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                  style: () => ({
                    size: { height: t.Dimension.length(ctlHeight()) },
                    padding: {
                      left: t.LengthPercentage.length(14),
                      right: t.LengthPercentage.length(14),
                      top: t.LengthPercentage.length(0),
                      bottom: t.LengthPercentage.length(0),
                    },
                  }),
                  onClick: () => props.store.playAll(),
                }),
            }),
            Show({
              when: props.store.canBatchManage,
              children: (batchBtnScope) =>
                Button(batchBtnScope, {
                  variant: 'ghost',
                  label: () => (props.store.batchMode() ? '完成' : '批量管理'),
                  fontSize: fixed(TYPOGRAPHY.caption),
                  fontWeight: () => (props.store.batchMode() ? 600 : 500),
                  color: () => (props.store.batchMode() ? palette().ink : palette().secondary),
                  minHitHeight: btnMinHit,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                  style: () => ({
                    size: { height: t.Dimension.length(ctlHeight()) },
                    padding: {
                      left: t.LengthPercentage.length(10),
                      right: t.LengthPercentage.length(10),
                    },
                  }),
                  onClick: () => props.store.toggleBatchMode(),
                }),
            }),
          ),
        ),
        Show({
          when: props.store.batchMode,
          children: (barScope) => {
            const motion = createDisclosureMotion(barScope, props.reduced);
            const barHeight = computed(() => ctlHeight() + 16);
            return Card(
              barScope,
              {
                palette,
                width: contentWidth,
                height: barHeight,
                radius: 12,
                outlined: true,
                padding: { top: 8, bottom: 8, left: 14, right: 14 },
                style: fixed({ flexShrink: 0 }),
              },
              Row(
                barScope,
                {
                  width: '100%',
                  height: ctlHeight,
                  align: 'center',
                  justify: 'between',
                  gap: 10,
                  visual: fixed({
                    hit: HitMode.PassThroughSelf,
                    transform: motion.transform.handle,
                    layer: { opacity: motion.opacity.handle },
                  }),
                },
                Row(
                  barScope,
                  {
                    align: 'center',
                    gap: 10,
                    shrink: 1,
                    minWidth: 0,
                  },
                  Button(barScope, {
                    variant: 'ghost',
                    icon: () => (props.store.allSelected() ? 'check-circle' : 'checks'),
                    label: () => (props.store.allSelected() ? '取消全选' : '全选'),
                    fontSize: fixed(TYPOGRAPHY.caption),
                    fontWeight: fixed(500),
                    iconSize: fixed(15),
                    color: () => palette().ink,
                    minHitHeight: btnMinHit,
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    pressInScroll: true,
                    style: () => ({
                      size: { height: t.Dimension.length(ctlHeight()) },
                      gap: { width: t.LengthPercentage.length(6) },
                      padding: {
                        left: t.LengthPercentage.length(4),
                        right: t.LengthPercentage.length(6),
                      },
                    }),
                    onClick: () => props.store.toggleSelectAll(),
                  }),
                  Text(barScope, {
                    text: () =>
                      `已选 ${props.store.selectedCount()} / ${props.store.visibleItems().length}`,
                    fontSize: fixed(TYPOGRAPHY.micro),
                    fontWeight: fixed(400),
                    color: () => color4f(palette().muted),
                    maxLines: fixed(1),
                  }),
                ),
                CapsulePillButton(barScope, {
                  label: () => `删除所选 (${props.store.selectedCount()})`,
                  tone: 'dangerSoft',
                  height: ctlHeight,
                  disabled: () => props.store.selectedCount() === 0,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: () => props.store.removeSelected(),
                }),
              ),
            );
          },
        }),
      );
    };

    return Show({
      when: props.store.showSkeleton,
      fallback: filterReady,
      children: filterSkeleton,
    });
  }

  // -------------------------------------------------------------------------
  // 3. Task List Item (VirtualList sliced row)
  // -------------------------------------------------------------------------
  function renderDownloadRow(
    itemScope: Scope,
    item: Accessor<DownloadItemProjection>,
    index: Accessor<number>,
  ): LimChild {
    const completed = computed(() => isDownloadItemCompleted(item()));
    const failed = computed(() => isDownloadItemFailed(item()));
    const paused = computed(() => isDownloadItemPaused(item()));
    const trackable = computed(() => isDownloadItemTrackable(item()));
    const selected = computed(() => props.store.isSelected(item().id));

    const rowHeight = computed(() =>
      computeDownloadItemHeight(props.width(), props.store.coarse(), item()),
    );
    const padX = computed(() => (isMobile() ? 14 : 16));
    const padY = computed(() => (isSmall() ? 14 : isMobile() ? 13 : 14));
    const thumbW = computed(() => (isSmall() ? 72 : 104));
    const thumbH = computed(() => thumbW() * VIDEO_ASPECT_RATIO);
    const thumbRadius = computed(() => (isSmall() ? 8 : 10));
    const actionGap = computed(() => (isSmall() ? 3 : 4));

    const estimatedActionsWidth = computed(() => {
      if (props.store.batchMode()) return 0;
      const c = ctlHeight();
      const g = actionGap();
      if (completed()) return c;
      if (failed()) return c + g + 78;
      return c * 2 + g;
    });

    const copyMaxWidth = computed(() => {
      const inner = Math.max(80, contentWidth() - padX() * 2);
      const batchW = props.store.batchMode() ? ctlHeight() + 10 : 0;
      if (isSmall()) {
        return Math.max(60, inner - batchW - thumbW() - 10);
      }
      const actW = estimatedActionsWidth();
      return Math.max(60, inner - batchW - thumbW() - 14 - actW - (actW > 0 ? 12 : 0));
    });

    const statusMaxWidth = computed(() => {
      if (!isSmall()) return copyMaxWidth();
      const inner = Math.max(80, contentWidth() - padX() * 2);
      const actW = estimatedActionsWidth();
      return Math.max(60, inner - actW - (actW > 0 ? 10 : 0));
    });

    const bodyInteractive = useInteractive(itemScope, props.interactions, {
      onClick: () => props.store.openItem(item()),
      trackPress: true,
      trackHover: true,
      pressInScroll: true,
      a11y: () => {
        const cur = item();
        const inBatch = props.store.batchMode();
        const isSel = selected();
        return {
          role: A11yRole.Button,
          label: cur.title,
          description: cur.metaText,
          ...(inBatch ? { selected: isSel, toggled: isSel } : {}),
        };
      },
    });

    const isCompletedHovered = computed(
      () =>
        completed() && !props.store.batchMode() && !props.reduced() && bodyInteractive.hovered(),
    );

    const rowStyle = computed<TaffyStyle>(() => ({
      display: t.Display.Flex,
      position: t.Position.Relative,
      flexDirection: t.FlexDirection.Column,
      justifyContent: t.JustifyContent.Center,
      flexShrink: 0,
      size: {
        width: t.Dimension.length(contentWidth()),
        height: t.Dimension.length(rowHeight()),
      },
      padding: {
        left: t.LengthPercentage.length(padX()),
        right: t.LengthPercentage.length(padX()),
        top: t.LengthPercentage.length(padY()),
        bottom: t.LengthPercentage.length(padY()),
      },
    }));

    const rowVisual = (): VisualSpec => {
      const p = palette();
      const w = contentWidth();
      const h = rowHeight();
      const idx = index();
      const total = props.store.visibleItems().length;
      const isFirst = idx === 0;
      const isLast = idx + 1 >= total;
      const r = DOWNLOADS_CARD_RADIUS;

      const shape: NodeShape =
        isFirst && isLast
          ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius: r }
          : isFirst
            ? {
                kind: 'RRect',
                rect: { x: 0, y: 0, width: w, height: h },
                radii: [r, r, r, r, 0, 0, 0, 0],
              }
            : isLast
              ? {
                  kind: 'RRect',
                  rect: { x: 0, y: 0, width: w, height: h },
                  radii: [0, 0, 0, 0, r, r, r, r],
                }
              : { kind: 'Rect', rect: { x: 0, y: 0, width: w, height: h } };

      const underlay: DrawOp[] = [
        { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
      ];

      // Cohesive 1dp card outline across sliced rows without doubling horizontal seams.
      const lineColor = color4f(p.line);
      if (isFirst && isLast && w > 1 && h > 1) {
        underlay.push({
          op: 'shape',
          geometry: {
            kind: 'RRect',
            rect: { x: 0.5, y: 0.5, width: w - 1, height: h - 1 },
            radius: Math.max(0, r - 0.5),
          },
          paint: { style: 'Stroke', strokeWidth: 1, color: lineColor, antiAlias: true },
        });
      } else {
        // Left & right side borders on every sliced row.
        underlay.push(
          {
            op: 'shape',
            geometry: { kind: 'Rect', rect: { x: 0, y: 0, width: 1, height: h } },
            paint: { color: lineColor },
          },
          {
            op: 'shape',
            geometry: { kind: 'Rect', rect: { x: Math.max(0, w - 1), y: 0, width: 1, height: h } },
            paint: { color: lineColor },
          },
        );
        if (isFirst) {
          underlay.push({
            op: 'shape',
            geometry: {
              kind: 'Rect',
              rect: { x: r, y: 0, width: Math.max(0, w - r * 2), height: 1 },
            },
            paint: { color: lineColor },
          });
        }
        if (isLast) {
          underlay.push({
            op: 'shape',
            geometry: {
              kind: 'Rect',
              rect: { x: r, y: Math.max(0, h - 1), width: Math.max(0, w - r * 2), height: 1 },
            },
            paint: { color: lineColor },
          });
        }
      }

      if (isCompletedHovered() && w > 12 && h > 8) {
        underlay.push({
          op: 'shape',
          geometry: {
            kind: 'RRect',
            rect: { x: 6, y: 4, width: w - 12, height: h - 8 },
            radius: 12,
          },
          paint: { color: color4f(p.hover), antiAlias: true },
        });
      }

      if (idx > 0 && w > 16) {
        underlay.push({
          op: 'shape',
          geometry: { kind: 'Rect', rect: { x: 16, y: 0, width: w - 16, height: 1 } },
          paint: { color: lineColor },
        });
      }

      return {
        shape,
        hit: HitMode.PassThroughSelf,
        underlay,
        ...(contentFadeSlot.active() ? { layer: { opacity: contentFadeSlot.handle } } : {}),
      };
    };

    const buildThumbnail = (thumbScope: Scope): LimChild =>
      LimNode(
        {
          style: () => ({
            display: t.Display.Flex,
            position: t.Position.Relative,
            flexShrink: 0,
            size: {
              width: t.Dimension.length(thumbW()),
              height: t.Dimension.length(thumbH()),
            },
          }),
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        Image(thumbScope, {
          assetKey: () => item().coverAsset,
          role: fixed('thumbnail'),
          width: thumbW,
          height: thumbH,
          radius: thumbRadius,
          fit: fixed('cover'),
          backdrop: () => color4f(palette().soft),
        }),
        Show({
          when: completed,
          children: (badgeScope) => {
            const badgeSize = computed(() => (isCompletedHovered() ? 26 : 22));
            return LimNode(
              {
                style: () => {
                  const sz = badgeSize();
                  return {
                    display: t.Display.Flex,
                    position: t.Position.Absolute,
                    alignItems: t.AlignItems.Center,
                    justifyContent: t.JustifyContent.Center,
                    inset: {
                      left: t.LengthPercentageAuto.length((thumbW() - sz) * 0.5),
                      top: t.LengthPercentageAuto.length((thumbH() - sz) * 0.5),
                    },
                    size: {
                      width: t.Dimension.length(sz),
                      height: t.Dimension.length(sz),
                    },
                  };
                },
                visual: (): VisualSpec => {
                  const sz = badgeSize();
                  const alpha = isCompletedHovered()
                    ? PLAY_BADGE_ALPHA_HOVER
                    : PLAY_BADGE_ALPHA_IDLE;
                  return {
                    shape: {
                      kind: 'RRect',
                      rect: { x: 0, y: 0, width: sz, height: sz },
                      radius: sz * 0.5,
                    },
                    hit: HitMode.IgnoreSubtree,
                    underlay: [
                      {
                        op: 'shape',
                        paint: { color: color4f(PLAY_BADGE_BG_HEX, alpha), antiAlias: true },
                      },
                    ],
                  };
                },
              },
              Icon(badgeScope, {
                name: fixed('play'),
                size: fixed(12),
                color: fixed(color4f('#ffffff')),
              }),
            );
          },
        }),
      );

    const buildTitleText = (textScope: Scope): LimChild =>
      Text(textScope, {
        text: () => item().title,
        fontSize: fixed(TYPOGRAPHY.label),
        fontWeight: fixed(500),
        lineHeight: fixed(20),
        color: () => color4f(palette().ink),
        maxLines: fixed(2),
        maxWidth: copyMaxWidth,
        ellipsis: fixed(true),
      });

    const buildStatusBlock = (statusScope: Scope): LimChild =>
      Column(
        statusScope,
        {
          grow: 1,
          shrink: 1,
          minWidth: 0,
          gap: 6,
          justify: 'center',
        },
        Text(statusScope, {
          text: () => item().metaText,
          fontSize: fixed(TYPOGRAPHY.micro),
          fontWeight: fixed(400),
          lineHeight: fixed(17),
          color: () => color4f(failed() ? palette().danger : palette().muted),
          maxLines: () => (failed() ? 2 : 1),
          maxWidth: statusMaxWidth,
          ellipsis: fixed(true),
        }),
        Show({
          when: trackable,
          children: () =>
            LimNode({
              style: () => ({
                flexShrink: 0,
                size: {
                  width: t.Dimension.length(statusMaxWidth()),
                  height: t.Dimension.length(3),
                },
              }),
              visual: (): VisualSpec => {
                const p = palette();
                const barW = statusMaxWidth();
                const progress = clampProgress(item().progress);
                const fillW = barW * progress;
                const content: DrawOp[] = [
                  {
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: 0, y: 0, width: barW, height: 3 },
                      radius: 1.5,
                    },
                    paint: { color: color4f(p.soft), antiAlias: true },
                  },
                ];
                if (fillW > 0) {
                  content.push({
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: 0, y: 0, width: fillW, height: 3 },
                      radius: Math.min(1.5, fillW * 0.5),
                    },
                    paint: { color: color4f(p.cta), antiAlias: true },
                  });
                }
                return {
                  hit: HitMode.IgnoreSubtree,
                  content,
                };
              },
            }),
        }),
      );

    const buildRightActions = (): LimChild =>
      Show({
        when: () => !props.store.batchMode(),
        children: (visibleActScope) =>
          Row(
            visibleActScope,
            {
              align: 'center',
              gap: actionGap,
              shrink: 0,
            },
            Show({
              when: completed,
              fallback: (incompleteScope) => [
                Show({
                  when: failed,
                  fallback: (activeCtrlScope) =>
                    CircleIconButton(activeCtrlScope, {
                      icon: () => (paused() ? 'play' : 'pause'),
                      a11yLabel: () => `${paused() ? '继续' : '暂停'} ${item().title}`,
                      size: ctlHeight,
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onClick: () => {
                        const cur = item();
                        if (isDownloadItemPaused(cur)) {
                          props.store.resumeItem(cur.id);
                        } else {
                          props.store.pauseItem(cur.id);
                        }
                      },
                    }),
                  children: (retryScope) =>
                    Button(retryScope, {
                      variant: 'secondary',
                      icon: fixed('retry'),
                      label: fixed('重试'),
                      a11yLabel: () => `重试 ${item().title}`,
                      fontSize: fixed(TYPOGRAPHY.micro),
                      fontWeight: fixed(500),
                      iconSize: fixed(16),
                      minHitHeight: untrack(ctlHeight),
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                      style: () => ({
                        size: { height: t.Dimension.length(ctlHeight()) },
                        gap: { width: t.LengthPercentage.length(4) },
                        padding: {
                          left: t.LengthPercentage.length(12),
                          right: t.LengthPercentage.length(12),
                          top: t.LengthPercentage.length(0),
                          bottom: t.LengthPercentage.length(0),
                        },
                      }),
                      onClick: () => props.store.resumeItem(item().id),
                    }),
                }),
                CircleIconButton(incompleteScope, {
                  icon: fixed('close'),
                  a11yLabel: () =>
                    `${item().removeKind === 'delete' ? '删除' : '取消'} ${item().title}`,
                  size: ctlHeight,
                  disabled: () => item().removeKind === 'none',
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: () => props.store.removeOrCancelItem(item()),
                }),
              ],
              children: (doneActScope) =>
                CircleIconButton(doneActScope, {
                  icon: fixed('trash'),
                  a11yLabel: () => `删除 ${item().title}`,
                  size: ctlHeight,
                  disabled: () => item().removeKind === 'none',
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onClick: () => props.store.removeOrCancelItem(item()),
                }),
            }),
          ),
      });

    const buildBatchCheckbox = (): LimChild =>
      Show({
        when: props.store.batchMode,
        children: (cbScope) =>
          BatchCheckboxButton(cbScope, {
            label: () => `选择 ${item().title}`,
            selected,
            size: ctlHeight,
            palette,
            interactions: props.interactions,
            onToggle: () => props.store.toggleSelect(item().id),
          }),
      });

    const bodyVisual = (): VisualSpec => ({
      hit: HitMode.Auto,
      ...(bodyInteractive.pressed() ? { layer: { opacity: 0.78 } } : {}),
    });

    const normalLayout = (normalScope: Scope): LimChild =>
      Row(
        normalScope,
        {
          width: '100%',
          align: 'center',
          gap: 12,
          shrink: 0,
        },
        buildBatchCheckbox(),
        Row(
          normalScope,
          {
            grow: 1,
            shrink: 1,
            minWidth: 0,
            align: 'center',
            gap: 14,
            visual: bodyVisual,
            attach: bodyInteractive.attach,
          },
          buildThumbnail(normalScope),
          Column(
            normalScope,
            {
              grow: 1,
              shrink: 1,
              minWidth: 0,
              gap: 4,
              justify: 'center',
            },
            buildTitleText(normalScope),
            buildStatusBlock(normalScope),
          ),
        ),
        buildRightActions(),
      );

    const smallLayout = (smallScope: Scope): LimChild =>
      Column(
        smallScope,
        {
          width: '100%',
          gap: 8,
          shrink: 0,
        },
        Row(
          smallScope,
          {
            width: '100%',
            height: 44,
            align: 'center',
            gap: 10,
            shrink: 0,
          },
          buildBatchCheckbox(),
          Row(
            smallScope,
            {
              grow: 1,
              shrink: 1,
              minWidth: 0,
              align: 'center',
              gap: 10,
              visual: bodyVisual,
              attach: bodyInteractive.attach,
            },
            buildThumbnail(smallScope),
            Column(
              smallScope,
              {
                grow: 1,
                shrink: 1,
                minWidth: 0,
                justify: 'center',
              },
              buildTitleText(smallScope),
            ),
          ),
        ),
        Row(
          smallScope,
          {
            width: '100%',
            align: 'center',
            justify: 'between',
            gap: 10,
            shrink: 0,
          },
          buildStatusBlock(smallScope),
          buildRightActions(),
        ),
      );

    return LimNode(
      {
        style: rowStyle,
        visual: rowVisual,
      },
      Show({
        when: isSmall,
        fallback: normalLayout,
        children: smallLayout,
      }),
    );
  }

  // -------------------------------------------------------------------------
  // 4. Skeleton Card & EmptyState Card (in VirtualList footer)
  // -------------------------------------------------------------------------
  function buildSkeletonCard(footerScope: Scope): LimChild {
    const totalHeight = computed(() => skeletonRowHeight() * SKELETON_ROW_KEYS.length);
    const padX = computed(() => (isMobile() ? 14 : 16));
    const padY = computed(() => (isSmall() ? 14 : isMobile() ? 13 : 14));
    const thumbW = computed(() => (isSmall() ? 72 : 104));
    const thumbH = computed(() => thumbW() * VIDEO_ASPECT_RATIO);
    const thumbR = computed(() => (isSmall() ? 8 : 10));
    const copyW = computed(() => {
      const inner = Math.max(80, contentWidth() - padX() * 2);
      if (isSmall()) return Math.max(40, inner - thumbW() - 10);
      return Math.max(40, inner - thumbW() - 14 - ctlHeight() - 12);
    });

    return Card(
      footerScope,
      {
        palette,
        width: contentWidth,
        height: totalHeight,
        radius: DOWNLOADS_CARD_RADIUS,
        outlined: true,
        style: fixed({ flexShrink: 0 }),
      },
      ...SKELETON_ROW_KEYS.map((rowIdx) =>
        LimNode(
          {
            style: () => ({
              display: t.Display.Flex,
              position: t.Position.Relative,
              flexDirection: t.FlexDirection.Column,
              justifyContent: t.JustifyContent.Center,
              flexShrink: 0,
              size: {
                width: t.Dimension.length(contentWidth()),
                height: t.Dimension.length(skeletonRowHeight()),
              },
              padding: {
                left: t.LengthPercentage.length(padX()),
                right: t.LengthPercentage.length(padX()),
                top: t.LengthPercentage.length(padY()),
                bottom: t.LengthPercentage.length(padY()),
              },
            }),
            visual: (): VisualSpec => ({
              hit: HitMode.IgnoreSubtree,
              ...(rowIdx > 0
                ? {
                    underlay: [
                      {
                        op: 'shape',
                        geometry: {
                          kind: 'Rect',
                          rect: {
                            x: 16,
                            y: 0,
                            width: Math.max(0, contentWidth() - 16),
                            height: 1,
                          },
                        },
                        paint: { color: color4f(palette().line) },
                      },
                    ],
                  }
                : {}),
            }),
          },
          Show({
            when: isSmall,
            fallback: (normalSkelScope) =>
              Row(
                normalSkelScope,
                {
                  width: '100%',
                  align: 'center',
                  gap: 14,
                  shrink: 0,
                },
                Skeleton(normalSkelScope, {
                  width: thumbW,
                  height: thumbH,
                  radius: thumbR,
                  color: () => color4f(palette().soft),
                }),
                Column(
                  normalSkelScope,
                  {
                    grow: 1,
                    shrink: 1,
                    minWidth: 0,
                    gap: 8,
                    justify: 'center',
                  },
                  Skeleton(normalSkelScope, {
                    width: () => copyW() * 0.78,
                    height: fixed(14),
                    radius: fixed(6),
                    color: () => color4f(palette().soft),
                  }),
                  Skeleton(normalSkelScope, {
                    width: () => copyW() * 0.52,
                    height: fixed(14),
                    radius: fixed(6),
                    color: () => color4f(palette().soft),
                  }),
                  Skeleton(normalSkelScope, {
                    width: () => copyW() * 0.38,
                    height: fixed(12),
                    radius: fixed(6),
                    color: () => color4f(palette().soft),
                  }),
                ),
                Skeleton(normalSkelScope, {
                  width: ctlHeight,
                  height: ctlHeight,
                  radius: () => ctlHeight() * 0.5,
                  color: () => color4f(palette().soft),
                }),
              ),
            children: (smallSkelScope) =>
              Column(
                smallSkelScope,
                {
                  width: '100%',
                  gap: 8,
                  shrink: 0,
                },
                Row(
                  smallSkelScope,
                  {
                    width: '100%',
                    height: 44,
                    align: 'center',
                    gap: 10,
                    shrink: 0,
                  },
                  Skeleton(smallSkelScope, {
                    width: thumbW,
                    height: thumbH,
                    radius: thumbR,
                    color: () => color4f(palette().soft),
                  }),
                  Column(
                    smallSkelScope,
                    {
                      grow: 1,
                      shrink: 1,
                      minWidth: 0,
                      gap: 6,
                      justify: 'center',
                    },
                    Skeleton(smallSkelScope, {
                      width: () => copyW() * 0.85,
                      height: fixed(14),
                      radius: fixed(6),
                      color: () => color4f(palette().soft),
                    }),
                    Skeleton(smallSkelScope, {
                      width: () => copyW() * 0.55,
                      height: fixed(14),
                      radius: fixed(6),
                      color: () => color4f(palette().soft),
                    }),
                  ),
                ),
                Row(
                  smallSkelScope,
                  {
                    width: '100%',
                    align: 'center',
                    justify: 'between',
                    gap: 10,
                    shrink: 0,
                  },
                  Skeleton(smallSkelScope, {
                    width: () =>
                      Math.min(160, Math.max(60, contentWidth() - padX() * 2 - ctlHeight() - 16)),
                    height: fixed(12),
                    radius: fixed(6),
                    color: () => color4f(palette().soft),
                  }),
                  Skeleton(smallSkelScope, {
                    width: ctlHeight,
                    height: ctlHeight,
                    radius: () => ctlHeight() * 0.5,
                    color: () => color4f(palette().soft),
                  }),
                ),
              ),
          }),
        ),
      ),
    );
  }

  function buildEmptyCard(footerScope: Scope): LimChild {
    return Card(
      footerScope,
      {
        palette,
        width: contentWidth,
        height: fixed(DOWNLOADS_EMPTY_CARD_HEIGHT),
        radius: DOWNLOADS_CARD_RADIUS,
        outlined: true,
        style: fixed({
          flexShrink: 0,
          justifyContent: t.JustifyContent.Center,
        }),
      },
      EmptyState(footerScope, {
        icon: fixed('downloads'),
        title: props.store.emptyTitle,
        description: props.store.emptyHint,
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
      }),
    );
  }

  // -------------------------------------------------------------------------
  // Root VirtualList (header: storage card + tabs toolbar, body: sliced items)
  // -------------------------------------------------------------------------
  return VirtualList(scope, {
    items: listItems,
    keyOf: (item) => item.id,
    itemHeight: (item) => computeDownloadItemHeight(props.width(), props.store.coarse(), item),
    viewportHeight: props.viewportHeight,
    primary: true,
    width: props.width,
    overscan: 3,
    padding: pagePadding,
    onController: props.onListController,
    style: fixed({
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
    }),
    header: (headerScope) =>
      Column(
        headerScope,
        {
          width: contentWidth,
          gap: 18,
          padding: { bottom: 18 },
          shrink: 0,
        },
        Show({
          when: refreshFailure,
          children: (bannerScope) =>
            RetryState(bannerScope, {
              failure: refreshFailure,
              onRetry: () => props.store.retry('refresh'),
              busy: props.store.loading,
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
        }),
        buildStorageSummaryCard(headerScope),
        buildFilterToolbar(),
      ),
    renderItem: renderDownloadRow,
    footer: () =>
      LimNode(
        {
          style: () => ({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Column,
            flexShrink: 0,
            size: { width: t.Dimension.length(contentWidth()) },
          }),
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            ...(contentFadeSlot.active() ? { layer: { opacity: contentFadeSlot.handle } } : {}),
          }),
        },
        Show({
          when: initialFailure,
          children: (retryScope) =>
            RetryState(retryScope, {
              failure: initialFailure,
              onRetry: () => props.store.retry('initial'),
              busy: props.store.loading,
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
        }),
        Show({
          when: () => initialFailure() === null && props.store.showSkeleton(),
          children: buildSkeletonCard,
        }),
        Show({
          when: () =>
            initialFailure() === null &&
            !props.store.showSkeleton() &&
            props.store.visibleItems().length === 0,
          children: buildEmptyCard,
        }),
        Show({
          when: appendFailure,
          children: (appendScope) =>
            RetryState(appendScope, {
              failure: appendFailure,
              onRetry: () => props.store.retry('append'),
              busy: props.store.loading,
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
              style: fixed({
                margin: { top: t.LengthPercentageAuto.length(12) },
              }),
            }),
        }),
      ),
  });
}

function toDownloadsProjection(address: DownloadsPageAddress): DownloadsProjection {
  const data = address.snapshot?.downloadsData;
  if (data !== undefined && data !== null) {
    return data;
  }
  return {
    ...DEFAULT_DOWNLOADS_PROJECTION,
    known: false,
    loading: address.loading,
    tab: normalizeDownloadTab(address.params?.tab),
    usageRatio: 0,
    warning: false,
    totalCount: 0,
    doneCount: 0,
    activeCount: 0,
    queueVisible: address.queueVisible?.() ?? false,
    coarse: address.coarse === true,
  };
}

function readDownloadsFrame(address: DownloadsPageAddress): M2PageFrame {
  const f = address.snapshot?.frame;
  if (f !== undefined) {
    return {
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      top: f.top,
      bottom: f.bottom,
    };
  }
  const edge = edgeMargin(address.w);
  return {
    x: edge,
    y: address.top,
    width: Math.max(1, address.w - edge * 2),
    height: Math.max(1, address.h - address.top),
    top: 0,
    bottom: address.bottom + address.mini,
  };
}

export function mountDownloadsPage(scope: Scope, ctx: DownloadsPageContext): MountedDownloadsPage {
  const initial = untrack(ctx.address);
  const store = createDownloadsPageStore(
    emitUiIntent,
    toDownloadsProjection(initial),
    normalizeLoadFailure(initial.loadFailure),
  );
  const node = DownloadsView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readDownloadsFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: DownloadsPageAddress) {
      store.sync(toDownloadsProjection(address), normalizeLoadFailure(address.loadFailure));
    },
  };
}
