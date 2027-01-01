/**
 * Fixed page TopBar and status-bar fade scrim aligned 1:1 with `src/chrome.rs::fixed_header`
 * and `src/chrome.rs::fade_mask`.
 *
 * Uses native `PaintSpec.gradient` (`LinearGradient`, zero SkSL compilation and zero offscreen
 * `SaveLayer`) with stops `[1, 0.70, 0.26, 0.04, 0]` to blend scrolling content cleanly under the
 * fixed header or status bar.
 */

import { HitMode, taffy, type Color4f, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import {
  LimNode,
  Show,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  A11yRole,
  envelopeBounds,
  rectShape,
  shapeOp,
  useInteractive,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import { Icon } from '../components/Icon';
import { Text } from '../components/Text';
import { emitUiIntent } from '../native/uiIntents';
import { color4f, resolvePalette } from '../theme/tokens';

export interface TopBarProps {
  readonly width: Accessor<number>;
  readonly safeTop: Accessor<number>;
  readonly safeLeft: Accessor<number>;
  readonly safeRight: Accessor<number>;
  readonly contentX: Accessor<number>;
  readonly title: Accessor<string>;
  readonly showBar: Accessor<boolean>;
  readonly showStatusFade: Accessor<boolean>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onBack?: (() => void) | undefined;
}

const BAR_HEIGHT_DP = 52;
const FADE_TAIL_DP = 6;
const BACK_BUTTON_SIZE_DP = 44;
const BACK_ICON_SIZE_DP = 20;

type TopBarMode = 'bar' | 'statusFade' | 'hidden';

interface TopBarMetrics {
  readonly mode: TopBarMode;
  readonly width: number;
  readonly safeTop: number;
  readonly solidH: number;
  readonly fadeH: number;
  readonly totalH: number;
  readonly rowLeft: number;
  readonly rowWidth: number;
  readonly backWidth: number;
  readonly titleWidth: number;
}

function clampNonNegative(v: number): number {
  return Number.isFinite(v) && v > 0 ? v : 0;
}

export function TopBar(scope: Scope, props: TopBarProps): LimChild {
  const t = taffy();

  const palette = computed(() => resolvePalette(props.dark()));
  const inkColor = computed<Color4f>(() => color4f(palette().ink));

  const metrics = computed<TopBarMetrics>((prev) => {
    const w = clampNonNegative(props.width());
    const top = clampNonNegative(props.safeTop());
    const safeLeft = clampNonNegative(props.safeLeft());
    const safeRight = clampNonNegative(props.safeRight());

    let mode: TopBarMode = 'hidden';
    let solidH = 0;
    let fadeH = 0;
    let totalH = 0;

    if (props.showBar()) {
      mode = 'bar';
      solidH = top + BAR_HEIGHT_DP;
      fadeH = FADE_TAIL_DP;
      totalH = solidH + fadeH;
    } else if (props.showStatusFade() && top > 0) {
      mode = 'statusFade';
      fadeH = Math.min(top, FADE_TAIL_DP);
      solidH = Math.max(0, top - fadeH);
      totalH = top;
    }

    // Exact parity with `src/chrome.rs::fixed_header` + `src/components.rs::TopBar::layout`.
    const safeRightEdge = Math.max(safeLeft + 1, w - safeRight);
    const rowLeft = Math.max(props.contentX() - 10, safeLeft);
    const rowWidth = Math.max(0, safeRightEdge - rowLeft - 16);
    const backWidth = Math.min(BACK_BUTTON_SIZE_DP, rowWidth * 0.5);
    const titleWidth = Math.max(0, rowWidth - backWidth);

    if (
      prev !== undefined &&
      prev.mode === mode &&
      prev.width === w &&
      prev.safeTop === top &&
      prev.solidH === solidH &&
      prev.fadeH === fadeH &&
      prev.totalH === totalH &&
      prev.rowLeft === rowLeft &&
      prev.rowWidth === rowWidth &&
      prev.backWidth === backWidth &&
      prev.titleWidth === titleWidth
    ) {
      return prev;
    }

    return {
      mode,
      width: w,
      safeTop: top,
      solidH,
      fadeH,
      totalH,
      rowLeft,
      rowWidth,
      backWidth,
      titleWidth,
    };
  });

  const rootStyle = computed<TaffyStyle>(() => {
    const m = metrics();
    return {
      display: t.Display.Flex,
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
      size: {
        width: t.Dimension.length(m.width),
        height: t.Dimension.length(m.totalH),
      },
    };
  });

  const rootVisual = computed<VisualSpec>(() => ({
    hit: metrics().mode === 'hidden' ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
  }));

  const fadeStyle = computed<TaffyStyle>(() => {
    const m = metrics();
    return {
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
      size: {
        width: t.Dimension.length(m.width),
        height: t.Dimension.length(m.totalH),
      },
    };
  });

  const fadeVisual = computed<VisualSpec>(() => {
    const m = metrics();
    if (m.mode === 'hidden' || m.width <= 0 || m.totalH <= 0) {
      return { hit: HitMode.IgnoreSubtree };
    }
    const bg = palette().bg;
    const content = [];
    if (m.solidH > 0) {
      content.push(
        shapeOp(
          { color: color4f(bg) },
          {
            geometry: rectShape(0, 0, m.width, m.solidH),
            bounds: envelopeBounds([0, 0, m.width, m.solidH]),
          },
        ),
      );
    }
    if (m.fadeH > 0) {
      content.push(
        shapeOp(
          {
            gradient: {
              kind: 'linear',
              start: [0, m.solidH],
              end: [0, m.totalH],
              colors: [
                color4f(bg, 1),
                color4f(bg, 0.7),
                color4f(bg, 0.26),
                color4f(bg, 0.04),
                color4f(bg, 0),
              ],
              positions: [0, 0.26, 0.58, 0.84, 1],
              tileMode: 'clamp',
            },
          },
          {
            geometry: rectShape(0, m.solidH, m.width, m.fadeH),
            bounds: envelopeBounds([0, m.solidH, m.width, m.totalH]),
          },
        ),
      );
    }
    return {
      hit: HitMode.IgnoreSubtree,
      content,
    };
  });

  // Consumes pointer hits on the solid header/status area so clicks do not leak to the list below.
  const hitShieldStyle = computed<TaffyStyle>(() => {
    const m = metrics();
    const shieldH = m.mode === 'bar' ? m.solidH : m.mode === 'statusFade' ? m.safeTop : 0;
    return {
      display: t.Display.Flex,
      position: t.Position.Relative,
      size: {
        width: t.Dimension.length(m.width),
        height: t.Dimension.length(shieldH),
      },
    };
  });

  const hitShieldVisual = computed<VisualSpec>(() => ({
    hit: metrics().mode === 'hidden' ? HitMode.IgnoreSubtree : HitMode.Auto,
  }));

  const barContent = Show({
    when: () => metrics().mode === 'bar',
    children: (barScope) => {
      const backInteractive = useInteractive(barScope, props.interactions, {
        onClick: () => {
          if (props.onBack !== undefined) {
            props.onBack();
          } else {
            emitUiIntent({ kind: 'back' });
          }
        },
        trackPress: true,
        trackHover: true,
        a11y: {
          role: A11yRole.Button,
          label: '返回',
        },
      });

      const rowStyle = computed<TaffyStyle>(() => {
        const m = metrics();
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(m.rowLeft),
            top: t.LengthPercentageAuto.length(m.safeTop + 4),
          },
          size: {
            width: t.Dimension.length(m.rowWidth),
            height: t.Dimension.length(BACK_BUTTON_SIZE_DP),
          },
        };
      });

      const backStyle = computed<TaffyStyle>(() => ({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        flexShrink: 0,
        size: {
          width: t.Dimension.length(metrics().backWidth),
          height: t.Dimension.length(BACK_BUTTON_SIZE_DP),
        },
      }));

      const backVisual = computed<VisualSpec>(() => {
        const p = palette();
        const pressed = backInteractive.pressed();
        const hovered = !props.reduced() && backInteractive.hovered();
        const spec: VisualSpec = {
          hit: HitMode.Auto,
          ...(hovered
            ? {
                shape: { kind: 'SelfRRect', radius: 9999 },
                underlay: [{ op: 'shape', paint: { color: color4f(p.hover), antiAlias: true } }],
              }
            : {}),
        };
        if (pressed) {
          spec.layer = { opacity: 0.68 };
        }
        return spec;
      });

      const titleContainerStyle = computed<TaffyStyle>(() => ({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.FlexStart,
        flexGrow: 1,
        flexShrink: 1,
        padding: {
          top: t.LengthPercentage.length(7),
        },
        size: {
          width: t.Dimension.length(metrics().titleWidth),
          height: t.Dimension.length(BACK_BUTTON_SIZE_DP),
        },
      }));

      return LimNode(
        {
          style: rowStyle,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        LimNode(
          {
            style: backStyle,
            visual: backVisual,
            attach: backInteractive.attach,
          },
          Icon(barScope, {
            name: fixed('back'),
            size: fixed(BACK_ICON_SIZE_DP),
            color: inkColor,
          }),
        ),
        LimNode(
          {
            style: titleContainerStyle,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Text(barScope, {
            text: props.title,
            fontSize: fixed(20),
            fontWeight: fixed(700),
            lineHeight: fixed(28),
            color: inkColor,
            maxLines: fixed(1),
            maxWidth: () => metrics().titleWidth,
            ellipsis: fixed(true),
            a11yRole: fixed(A11yRole.Heading),
            a11yLevel: fixed(1),
          }),
        ),
      );
    },
  });

  return LimNode(
    {
      style: rootStyle,
      visual: rootVisual,
    },
    LimNode({
      style: fadeStyle,
      visual: fadeVisual,
    }),
    LimNode(
      {
        style: hitShieldStyle,
        visual: hitShieldVisual,
      },
      barContent,
    ),
  );
}
