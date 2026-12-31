/**
 * Pure UI retry / load-failure state component (`RetryState`).
 *
 * Supports three phase-tailored layouts driven by `LoadFailure['phase']`:
 * - `'initial'`: centered full-view card/empty state with 56x56 soft danger medallion, heading,
 *   clamped error message, and primary retry button.
 * - `'refresh'`: compact responsive banner with soft danger tint + 1dp danger border, leading
 *   alert icon, heading/message stack, and right-aligned retry button.
 * - `'append'`: compact horizontal footer bar for pagination append failures with message and
 *   secondary retry button.
 *
 * Zero nodes are mounted while `props.failure()` is `null`. All rounded surfaces use Taffy Flex
 * layout with `observeNodeLayout`-managed RRect bounds and clean up strictly on scope disposal.
 */

import {
  LimNode,
  Show,
  fixed,
  signal,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  taffy,
  type Color4f,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, type InteractionRegistry } from '@lim/signals-widgets';
import type { LoadFailure, LoadFailurePhase } from '../contracts/loadFailure';
import { observeNodeLayout } from '../native/layoutMeasure';
import {
  HIT_TARGET_MIN,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  color4f,
  type ThemePalette,
} from '../theme/tokens';
import { Button, type ButtonVariant } from './Button';
import {
  Column,
  Row,
  applyPadding,
  mergeTaffyStyle,
  resolveMaybeProp,
  toTaffyDim,
  type DimensionInput,
  type MaybeProp,
  type SpacingInput,
} from './Flex';
import { Icon } from './Icon';
import { Text } from './Text';

export interface RetryStateProps {
  readonly failure: Accessor<LoadFailure | null>;
  readonly onRetry: () => void;
  readonly title?: MaybeProp<string | undefined> | undefined;
  readonly retryLabel?: MaybeProp<string | undefined> | undefined;
  readonly busy?: Accessor<boolean> | undefined;
  readonly width?: MaybeProp<DimensionInput | undefined> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly pressInScroll?: boolean | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

const DEFAULT_TITLES: Readonly<Record<LoadFailurePhase, string>> = {
  initial: '加载失败',
  refresh: '刷新失败',
  append: '加载更多失败',
};

const DEFAULT_RETRY_LABEL = '重试';
const INITIAL_CARD_MAX_WIDTH = 448;
const INITIAL_MESSAGE_MAX_WIDTH = 380;
const MEDALLION_SIZE = 56;
const MEDALLION_RADIUS = 28;
const MEDALLION_ICON_SIZE = 26;
const MEDALLION_BG_ALPHA = 0.12;
const REFRESH_BG_ALPHA_LIGHT = 0.08;
const REFRESH_BG_ALPHA_DARK = 0.14;
const REFRESH_BORDER_ALPHA_LIGHT = 0.24;
const REFRESH_BORDER_ALPHA_DARK = 0.34;
const APPEND_PADDING: SpacingInput = {
  top: SPACING.md,
  bottom: SPACING.md,
  left: SPACING.lg,
  right: SPACING.lg,
};

function resolveNonBlankText(
  prop: MaybeProp<string | undefined> | undefined,
  fallback: string,
): string {
  const value = resolveMaybeProp(prop);
  if (value === undefined) {
    return fallback;
  }
  return value.trim().length > 0 ? value : fallback;
}

interface RoundedSurfaceOptions {
  readonly radius: number;
  readonly fill: Accessor<Color4f>;
  readonly stroke?: Accessor<Color4f | null> | undefined;
  readonly buildStyle: () => TaffyStyleFull;
}

function RoundedSurface(opts: RoundedSurfaceOptions, ...children: readonly LimChild[]): LimChild {
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
  let unobserveLayout: (() => void) | undefined;

  const cleanupObserver = (): void => {
    unobserveLayout?.();
    unobserveLayout = undefined;
  };

  const visual = (): VisualSpec => {
    const box = measured();
    const hasBounds = box !== null && box.width > 0 && box.height > 0;
    const radius = Math.max(0, opts.radius);

    const shape: NodeShape =
      radius > 0 && hasBounds
        ? {
            kind: 'RRect',
            rect: { x: 0, y: 0, width: box.width, height: box.height },
            radius,
          }
        : { kind: 'SelfBox' };

    const underlay: DrawOp[] = [
      {
        op: 'shape',
        paint: {
          color: opts.fill(),
          antiAlias: true,
        },
      },
    ];

    const strokeColor = opts.stroke?.() ?? null;
    if (strokeColor !== null) {
      const strokePaint = {
        style: 'Stroke' as const,
        strokeWidth: 1,
        color: strokeColor,
        antiAlias: true,
      };
      if (hasBounds && box.width > 1 && box.height > 1) {
        const strokeGeometry: NodeShape =
          radius > 0
            ? {
                kind: 'RRect',
                rect: { x: 0.5, y: 0.5, width: box.width - 1, height: box.height - 1 },
                radius: Math.max(0, radius - 0.5),
              }
            : {
                kind: 'Rect',
                rect: { x: 0.5, y: 0.5, width: box.width - 1, height: box.height - 1 },
              };
        underlay.push({
          op: 'shape',
          geometry: strokeGeometry,
          paint: strokePaint,
        });
      } else {
        underlay.push({
          op: 'shape',
          paint: strokePaint,
        });
      }
    }

    return {
      shape,
      hit: HitMode.PassThroughSelf,
      underlay,
    };
  };

  const onMountNode = (handle: NodeHandle): void => {
    cleanupObserver();
    unobserveLayout = observeNodeLayout(handle, (box) => {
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
      style: opts.buildStyle,
      visual,
      onMountNode,
      onUnmountNode: () => {
        cleanupObserver();
        measured(null);
      },
    },
    ...children,
  );
}

function applyOuterWidthAndStyle(
  st: TaffyStyleFull,
  props: Pick<RetryStateProps, 'width' | 'style'>,
): TaffyStyle | undefined {
  const t = taffy();
  const extra = resolveMaybeProp(props.style);
  mergeTaffyStyle(st, extra);

  const explicitWidth = resolveMaybeProp(props.width);
  if (explicitWidth !== undefined) {
    st.size.width = toTaffyDim(explicitWidth);
  } else if (extra?.size?.width === undefined) {
    st.size.width = t.Dimension.percent(1);
  }
  return extra;
}

function buildRetryButton(
  props: RetryStateProps,
  failure: Accessor<LoadFailure>,
  variant: ButtonVariant,
  extraStyle?: TaffyStyle | undefined,
): LimChild {
  return Show({
    when: () => failure().retryable,
    children: (btnScope) =>
      Button(btnScope, {
        variant,
        label: () => resolveNonBlankText(props.retryLabel, DEFAULT_RETRY_LABEL),
        icon: fixed('refresh'),
        minHitHeight: HIT_TARGET_MIN,
        disabled: props.busy,
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        pressInScroll: props.pressInScroll ?? true,
        onClick: () => props.onRetry(),
        ...(extraStyle !== undefined ? { style: fixed(extraStyle) } : {}),
      }),
  });
}

function renderInitialPhase(
  scope: Scope,
  props: RetryStateProps,
  failure: Accessor<LoadFailure>,
): LimChild {
  const t = taffy();

  const medallionStyle = fixed<TaffyStyle>({
    display: t.Display.Flex,
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
    flexShrink: 0,
    size: {
      width: t.Dimension.length(MEDALLION_SIZE),
      height: t.Dimension.length(MEDALLION_SIZE),
    },
    margin: {
      bottom: t.LengthPercentageAuto.length(SPACING.xs),
    },
  });

  const medallionVisual = (): VisualSpec => ({
    shape: {
      kind: 'RRect',
      rect: { x: 0, y: 0, width: MEDALLION_SIZE, height: MEDALLION_SIZE },
      radius: MEDALLION_RADIUS,
    },
    hit: HitMode.IgnoreSubtree,
    underlay: [
      {
        op: 'shape',
        paint: {
          color: color4f(props.palette().danger, MEDALLION_BG_ALPHA),
          antiAlias: true,
        },
      },
    ],
  });

  const outerStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = applyOuterWidthAndStyle(st, props);
    st.display = t.Display.Flex;
    if (extra?.flexDirection === undefined) {
      st.flexDirection = t.FlexDirection.Column;
    }
    if (extra?.alignItems === undefined) {
      st.alignItems = t.AlignItems.Center;
    }
    if (extra?.justifyContent === undefined) {
      st.justifyContent = t.JustifyContent.Center;
    }
    if (extra?.padding === undefined) {
      applyPadding(st, { top: SPACING.xxl, right: 0, bottom: SPACING.xxl, left: 0 });
    }
    return st;
  };

  const cardStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Column;
    st.alignItems = t.AlignItems.Center;
    st.justifyContent = t.JustifyContent.Center;
    st.size.width = t.Dimension.percent(1);
    st.maxSize.width = t.Dimension.length(INITIAL_CARD_MAX_WIDTH);
    st.gap.width = t.LengthPercentage.length(SPACING.md);
    st.gap.height = t.LengthPercentage.length(SPACING.md);
    applyPadding(st, {
      top: SPACING.xxxl,
      right: SPACING.xxl,
      bottom: SPACING.xxxl,
      left: SPACING.xxl,
    });
    return st;
  };

  return LimNode(
    {
      style: outerStyle,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    RoundedSurface(
      {
        radius: RADIUS.card,
        fill: () => color4f(props.palette().surface),
        stroke: () => color4f(props.palette().line),
        buildStyle: cardStyle,
      },
      LimNode(
        {
          style: medallionStyle,
          visual: medallionVisual,
        },
        Icon(scope, {
          name: fixed('alert-circle'),
          size: fixed(MEDALLION_ICON_SIZE),
          color: () => color4f(props.palette().danger),
        }),
      ),
      Text(scope, {
        text: () => resolveNonBlankText(props.title, DEFAULT_TITLES.initial),
        fontSize: fixed(TYPOGRAPHY.h2),
        fontWeight: fixed(600),
        color: () => color4f(props.palette().ink),
        align: fixed('center'),
        maxLines: fixed(2),
        a11yRole: fixed(A11yRole.Heading),
        a11yLevel: fixed(2),
      }),
      Show({
        when: () => {
          const msg = failure().message.trim();
          return msg.length > 0 ? msg : null;
        },
        children: (msgScope, msgText) =>
          Text(msgScope, {
            text: msgText,
            fontSize: fixed(TYPOGRAPHY.label),
            fontWeight: fixed(400),
            color: () => color4f(props.palette().muted),
            align: fixed('center'),
            maxWidth: fixed(INITIAL_MESSAGE_MAX_WIDTH),
            maxLines: fixed(3),
          }),
      }),
      buildRetryButton(props, failure, 'primary', {
        margin: { top: t.LengthPercentageAuto.length(SPACING.xs) },
      }),
    ),
  );
}

function renderRefreshPhase(
  scope: Scope,
  props: RetryStateProps,
  failure: Accessor<LoadFailure>,
): LimChild {
  const t = taffy();

  const bannerStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = applyOuterWidthAndStyle(st, props);
    st.display = t.Display.Flex;
    if (extra?.flexDirection === undefined) {
      st.flexDirection = t.FlexDirection.Row;
    }
    if (extra?.alignItems === undefined) {
      st.alignItems = t.AlignItems.Center;
    }
    if (extra?.justifyContent === undefined) {
      st.justifyContent = t.JustifyContent.SpaceBetween;
    }
    if (extra?.flexWrap === undefined) {
      st.flexWrap = t.FlexWrap.Wrap;
    }
    if (extra?.gap?.width === undefined) {
      st.gap.width = t.LengthPercentage.length(SPACING.md);
    }
    if (extra?.gap?.height === undefined) {
      st.gap.height = t.LengthPercentage.length(SPACING.sm);
    }
    if (extra?.padding === undefined) {
      applyPadding(st, APPEND_PADDING);
    }
    return st;
  };

  return RoundedSurface(
    {
      radius: RADIUS.thumb,
      fill: () => {
        const pal = props.palette();
        return color4f(pal.danger, pal.dark ? REFRESH_BG_ALPHA_DARK : REFRESH_BG_ALPHA_LIGHT);
      },
      stroke: () => {
        const pal = props.palette();
        return color4f(
          pal.danger,
          pal.dark ? REFRESH_BORDER_ALPHA_DARK : REFRESH_BORDER_ALPHA_LIGHT,
        );
      },
      buildStyle: bannerStyle,
    },
    Row(
      scope,
      {
        align: 'center',
        gap: SPACING.md,
        grow: 1,
        shrink: 1,
        minWidth: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Icon(scope, {
        name: fixed('alert-circle'),
        size: fixed(20),
        color: () => color4f(props.palette().danger),
      }),
      Column(
        scope,
        {
          gap: SPACING.xs,
          grow: 1,
          shrink: 1,
          minWidth: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Text(scope, {
          text: () => resolveNonBlankText(props.title, DEFAULT_TITLES.refresh),
          fontSize: fixed(TYPOGRAPHY.label),
          fontWeight: fixed(600),
          color: () => color4f(props.palette().ink),
          maxLines: fixed(1),
          a11yRole: fixed(A11yRole.Heading),
          a11yLevel: fixed(3),
          style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
        }),
        Show({
          when: () => {
            const msg = failure().message.trim();
            return msg.length > 0 ? msg : null;
          },
          children: (msgScope, msgText) =>
            Text(msgScope, {
              text: msgText,
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(400),
              color: () => color4f(props.palette().secondary),
              maxLines: fixed(2),
              style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
            }),
        }),
      ),
    ),
    buildRetryButton(props, failure, 'secondary'),
  );
}

function renderAppendPhase(
  scope: Scope,
  props: RetryStateProps,
  failure: Accessor<LoadFailure>,
): LimChild {
  const t = taffy();

  const barStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = applyOuterWidthAndStyle(st, props);
    st.display = t.Display.Flex;
    if (extra?.flexDirection === undefined) {
      st.flexDirection = t.FlexDirection.Row;
    }
    if (extra?.alignItems === undefined) {
      st.alignItems = t.AlignItems.Center;
    }
    if (extra?.justifyContent === undefined) {
      st.justifyContent = t.JustifyContent.Center;
    }
    if (extra?.flexWrap === undefined) {
      st.flexWrap = t.FlexWrap.Wrap;
    }
    if (extra?.gap?.width === undefined) {
      st.gap.width = t.LengthPercentage.length(SPACING.md);
    }
    if (extra?.gap?.height === undefined) {
      st.gap.height = t.LengthPercentage.length(SPACING.sm);
    }
    if (extra?.padding === undefined) {
      applyPadding(st, APPEND_PADDING);
    }
    return st;
  };

  return RoundedSurface(
    {
      radius: RADIUS.thumb,
      fill: () => color4f(props.palette().surface),
      stroke: () => color4f(props.palette().line),
      buildStyle: barStyle,
    },
    Row(
      scope,
      {
        align: 'center',
        gap: SPACING.sm,
        shrink: 1,
        minWidth: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Icon(scope, {
        name: fixed('alert-circle'),
        size: fixed(18),
        color: () => color4f(props.palette().danger),
      }),
      Column(
        scope,
        {
          gap: SPACING.xs,
          shrink: 1,
          minWidth: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Text(scope, {
          text: () => resolveNonBlankText(props.title, DEFAULT_TITLES.append),
          fontSize: fixed(TYPOGRAPHY.caption),
          fontWeight: fixed(600),
          color: () => color4f(props.palette().ink),
          maxLines: fixed(1),
          a11yRole: fixed(A11yRole.Heading),
          a11yLevel: fixed(3),
          style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
        }),
        Show({
          when: () => {
            const msg = failure().message.trim();
            return msg.length > 0 ? msg : null;
          },
          children: (msgScope, msgText) =>
            Text(msgScope, {
              text: msgText,
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(400),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(2),
              style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
            }),
        }),
      ),
    ),
    buildRetryButton(props, failure, 'secondary'),
  );
}

export function RetryState(_scope: Scope, props: RetryStateProps): LimChild {
  return Show({
    when: props.failure,
    key: (f) => f.phase,
    children: (branchScope, failure) => {
      const phase = untrack(failure).phase;
      switch (phase) {
        case 'initial':
          return renderInitialPhase(branchScope, props, failure);
        case 'refresh':
          return renderRefreshPhase(branchScope, props, failure);
        case 'append':
          return renderAppendPhase(branchScope, props, failure);
      }
    },
  });
}
