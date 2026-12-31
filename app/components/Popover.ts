/**
 * Pure anchor-positioned floating surface primitive (`Popover`).
 *
 * Aligns geometry placement, corner-pivot scaling (`0.98 -> 1.0`), vertical lift (`-4 -> 0 dp`),
 * fade (`0 -> 1`, `160 ms` `ease`), exit-freeze semantics, and in-flight retargeting with
 * `src/menu_ui.rs::place` and `docs/motion-guidelines.md`, driven purely by native `lim-motion`
 * tweens and versioned `onSettled` completion callbacks with zero per-frame JS re-entry.
 *
 * Strictly zero store/feature/layout/router imports.
 */

import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  taffy,
  type DrawOp,
  type Vec2,
  type Vec4,
  type VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  Show,
  batch,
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
import { useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { createMatrixTweenController, createScalarTweenController } from '../native/motion';
import { DURATION } from '../theme/motion';
import { color4f, type ThemePalette } from '../theme/tokens';

export interface RectBox {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

export type PopoverAlign = 'start' | 'end' | 'auto';

export interface PopoverPlacement {
  readonly panel: RectBox;
  readonly pivotX: number;
  readonly pivotY: number;
  readonly flippedUp: boolean;
}

export interface PopoverProps {
  readonly open: Accessor<boolean>;
  readonly presentationKey: Accessor<string | number>;
  readonly placement: Accessor<PopoverPlacement>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly viewportWidth: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly radius?: number | undefined;
  readonly zIndex?: number | undefined;
  readonly onDismiss?: (() => void) | undefined;
  readonly nowMs?: (() => number) | undefined;
  readonly children: (scope: Scope) => LimChild;
}

export interface PopoverHandle {
  readonly node: LimChild;
  readonly active: () => boolean;
  readonly isClosing: () => boolean;
}

type MotionPhase = 'closed' | 'opening' | 'open' | 'closing';

const DEFAULT_GAP = 6;
const DEFAULT_RADIUS = 12;
const DETAIL_GAP = Math.trunc(5.6 * 64) / 64;
const STANDARD_DURATION_SECS = DURATION.standard / 1000;
const CLOSED_MATRIX: Vec4 = [0.98, 0.98, 0, -4];
const OPEN_MATRIX: Vec4 = [1, 1, 0, 0];
const IMMEDIATE_CLOSE_MIN_ALPHA = 0.01;

function clamp(value: number, min: number, max: number): number {
  if (value < min) return min;
  if (value > max) return max;
  return value;
}

function encodePresentationKey(key: string | number): string {
  return `${typeof key}:${String(key)}`;
}

function pivotOf(placement: PopoverPlacement): Vec2 {
  return [placement.pivotX, placement.pivotY];
}

/**
 * Pure anchor placement & real panel-corner pivot solver matching `src/menu_ui.rs::place`
 * and anchor corner resolution.
 */
export function computePopoverPlacement(opts: {
  readonly anchor: RectBox;
  readonly viewport: RectBox;
  readonly viewportHeight: number;
  readonly panelWidth: number;
  readonly panelHeight: number;
  readonly align?: PopoverAlign;
  readonly gap?: number;
  readonly roundPosition?: boolean;
  readonly detailRules?: boolean;
  readonly selectRules?: { readonly itemCount: number } | null;
}): PopoverPlacement {
  const { anchor, viewport, viewportHeight } = opts;
  const viewLeft = viewport.x;
  const viewTop = viewport.y;
  const viewWidth = Math.max(0, viewport.width);
  const viewHeight = Math.max(0, viewport.height);
  const viewRight = viewLeft + viewWidth;
  const viewBottom = viewTop + viewHeight;

  const anchorLeft = anchor.x;
  const anchorTop = anchor.y;
  const anchorWidth = Math.max(0, anchor.width);
  const anchorHeight = Math.max(0, anchor.height);
  const anchorRight = anchorLeft + anchorWidth;
  const anchorBottom = anchorTop + anchorHeight;

  const width = Math.max(0, opts.panelWidth);
  const natural = Math.max(0, opts.panelHeight);
  const isSelect = opts.selectRules !== undefined && opts.selectRules !== null;
  const isDetail = opts.detailRules === true;
  const align: PopoverAlign = opts.align ?? (isSelect ? 'start' : 'end');
  const shouldRound = opts.roundPosition ?? (!isSelect && !isDetail);

  const endLeft = anchorRight - width;
  let rawLeft: number;
  if (align === 'start') {
    rawLeft = anchorLeft;
  } else if (align === 'auto') {
    if (anchorWidth === 0) {
      rawLeft = anchorLeft;
    } else if (endLeft < viewLeft && anchorLeft + width <= viewRight) {
      rawLeft = anchorLeft;
    } else {
      rawLeft = endLeft;
    }
  } else {
    rawLeft = endLeft;
  }

  const maxLeft = Math.max(viewLeft, viewRight - width);
  const left = clamp(rawLeft, viewLeft, maxLeft);

  let top: number;
  let height: number;
  let flippedUp: boolean;

  if (isSelect) {
    const gap = opts.gap ?? DEFAULT_GAP;
    const below = viewBottom - anchorBottom - gap;
    const above = anchorTop - viewTop - gap;
    const count = Math.max(0, opts.selectRules.itemCount);
    const needed = Math.min(320, count * 40 + 8);
    flippedUp = Math.max(0, below) < needed && Math.max(0, above) > Math.max(0, below);
    const available = flippedUp ? above : below;
    const maxH = Math.min(clamp(available, 32, 320), viewHeight);
    height = Math.min(natural, maxH);
    if (flippedUp) {
      const bottomLimit = clamp(anchorTop - gap, Math.min(viewTop + maxH, viewBottom), viewBottom);
      top = bottomLimit - height;
    } else {
      top = clamp(anchorBottom + gap, viewTop, Math.max(viewTop, viewBottom - maxH));
    }
  } else if (isDetail) {
    const gap = opts.gap ?? DETAIL_GAP;
    const maxDetailH = Math.min(384, Math.max(0, viewportHeight - 24));
    height = Math.min(natural, maxDetailH, viewHeight);
    const belowWindow = viewportHeight - anchorBottom;
    flippedUp = belowWindow < 340 && anchorTop > belowWindow;
    const rawTop = flippedUp ? anchorTop - gap - height : anchorBottom + gap;
    top = clamp(rawTop, viewTop, Math.max(viewTop, viewBottom - height));
  } else {
    const gap = opts.gap ?? DEFAULT_GAP;
    const below = viewBottom - anchorBottom - gap;
    const above = anchorTop - viewTop - gap;
    height = Math.min(natural, viewHeight);
    flippedUp = below < height && above > below;
    const rawTop = flippedUp ? anchorTop - gap - height : anchorBottom + gap;
    top = clamp(rawTop, viewTop, Math.max(viewTop, viewBottom - height));
  }

  const panelX = shouldRound ? Math.round(left) : left;
  const panelY = shouldRound ? Math.round(top) : top;
  const panel: RectBox = { x: panelX, y: panelY, width, height };

  const anchorCenterX = anchorLeft + anchorWidth * 0.5;
  const anchorCenterY = anchorTop + anchorHeight * 0.5;
  const panelLeft = panel.x;
  const panelRight = panel.x + panel.width;
  const panelTop = panel.y;
  const panelBottom = panel.y + panel.height;

  const pivotX =
    Math.abs(anchorCenterX - panelLeft) <= Math.abs(anchorCenterX - panelRight)
      ? panelLeft
      : panelRight;
  const pivotY =
    panelTop >= anchorCenterY
      ? panelTop
      : panelBottom <= anchorCenterY
        ? panelBottom
        : clamp(anchorCenterY, panelTop, panelBottom);

  return {
    panel,
    pivotX,
    pivotY,
    flippedUp,
  };
}

export function Popover(scope: Scope, props: PopoverProps): PopoverHandle {
  const t = taffy();
  const radius = Math.max(0, props.radius ?? DEFAULT_RADIUS);
  const initialPlacement = untrack(() => props.placement());

  const matrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const opacitySlot = createSlot(scope, SlotKind.Scalar, 0);

  const matrixTween = createMatrixTweenController(scope, matrixSlot.handle, {
    pivot: pivotOf(initialPlacement),
    initial: CLOSED_MATRIX,
    curve: 'ease',
    durationSecs: STANDARD_DURATION_SECS,
  });
  const opacityTween = createScalarTweenController(scope, opacitySlot.handle, {
    initial: 0,
    curve: 'ease',
    durationSecs: STANDARD_DURATION_SECS,
  });

  let phase: MotionPhase = 'closed';
  let activeKeyRaw: string | number | null = null;

  const mountedKey = signal<string | null>(null);
  const closingSig = signal(false);
  const frozenPlacement = signal<PopoverPlacement>(initialPlacement);

  const handleOpenSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (phase === 'opening') {
      phase = 'open';
    }
  };

  const handleCloseSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (phase !== 'closing') return;
    batch(() => {
      phase = 'closed';
      activeKeyRaw = null;
      closingSig(false);
      mountedKey(null);
    });
  };

  const syncTransition = (isOpen: boolean, nextKey: string | number, isReduced: boolean): void => {
    if (isOpen) {
      const nextPlacement = untrack(() => props.placement());
      frozenPlacement(nextPlacement);
      const encoded = encodePresentationKey(nextKey);
      const keyChanged = activeKeyRaw !== null && !Object.is(activeKeyRaw, nextKey);
      const pivot = pivotOf(nextPlacement);

      if (isReduced) {
        phase = 'open';
        activeKeyRaw = nextKey;
        closingSig(false);
        mountedKey(encoded);
        matrixTween.snap(OPEN_MATRIX, pivot);
        opacityTween.snap(1);
        return;
      }

      if (phase === 'closed' || keyChanged) {
        phase = 'opening';
        activeKeyRaw = nextKey;
        closingSig(false);
        mountedKey(encoded);
        matrixTween.start(OPEN_MATRIX, {
          durationSecs: STANDARD_DURATION_SECS,
          curve: 'ease',
          pivot,
          from: CLOSED_MATRIX,
          reducedMotion: false,
        });
        opacityTween.start(
          1,
          {
            durationSecs: STANDARD_DURATION_SECS,
            curve: 'ease',
            from: 0,
            reducedMotion: false,
          },
          handleOpenSettled,
        );
      } else if (phase === 'closing') {
        // Interrupted exit with the same presentation key: smoothly retarget from current live state.
        // Calling start() replaces runId immediately, so any stale close completion is ignored.
        phase = 'opening';
        activeKeyRaw = nextKey;
        closingSig(false);
        mountedKey(encoded);
        matrixTween.start(OPEN_MATRIX, {
          durationSecs: STANDARD_DURATION_SECS,
          curve: 'ease',
          pivot,
          reducedMotion: false,
        });
        opacityTween.start(
          1,
          {
            durationSecs: STANDARD_DURATION_SECS,
            curve: 'ease',
            reducedMotion: false,
          },
          handleOpenSettled,
        );
      }
      return;
    }

    // isOpen === false
    if (phase === 'closed') {
      return;
    }

    const frozen = untrack(frozenPlacement);
    const pivot = pivotOf(frozen);

    if (isReduced) {
      phase = 'closed';
      activeKeyRaw = null;
      closingSig(false);
      mountedKey(null);
      matrixTween.snap(CLOSED_MATRIX, pivot);
      opacityTween.snap(0);
      return;
    }

    if (phase !== 'closing') {
      // Freeze placement & content geometry for the full exit animation.
      // Guard t=0 same-frame immediate close so non-reduced toggles still enter exit freeze.
      phase = 'closing';
      closingSig(true);
      const curOpacity = opacityTween.current();
      const fromOpacity = curOpacity <= 1e-4 ? IMMEDIATE_CLOSE_MIN_ALPHA : undefined;
      matrixTween.start(CLOSED_MATRIX, {
        durationSecs: STANDARD_DURATION_SECS,
        curve: 'ease',
        pivot,
        reducedMotion: false,
      });
      opacityTween.start(
        0,
        {
          durationSecs: STANDARD_DURATION_SECS,
          curve: 'ease',
          ...(fromOpacity !== undefined ? { from: fromOpacity } : {}),
          reducedMotion: false,
        },
        handleCloseSettled,
      );
    }
  };

  // Synchronous initial state setup.
  untrack(() => {
    const initialOpen = props.open();
    const initialKey = props.presentationKey();
    const initialReduced = props.reduced();
    if (initialOpen) {
      syncTransition(true, initialKey, initialReduced);
    } else {
      matrixTween.snap(CLOSED_MATRIX, pivotOf(initialPlacement));
      opacityTween.snap(0);
    }
  });

  watch(
    scope,
    () => [props.open(), props.presentationKey(), props.reduced()] as const,
    ([isOpen, key, isReduced]) => {
      syncTransition(isOpen, key, isReduced);
    },
    { equals: shallowArrayEqual },
  );

  // Keep placement synced while open/opening, but strictly frozen during closing.
  watch(
    scope,
    () => props.placement(),
    (nextPlacement) => {
      if (phase === 'opening' || phase === 'open') {
        frozenPlacement(nextPlacement);
        matrixTween.setPivot(pivotOf(nextPlacement));
      }
    },
  );

  const node = Show({
    when: mountedKey,
    keyed: true,
    children: (childScope) => {
      const dismissInteractive = useInteractive(childScope, props.interactions, {
        onClick: () => {
          if (!untrack(closingSig)) {
            props.onDismiss?.();
          }
        },
        trackPress: false,
        trackHover: false,
      });

      const rootStyle = () => ({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
        size: {
          width: t.Dimension.length(Math.max(0, props.viewportWidth())),
          height: t.Dimension.length(Math.max(0, props.viewportHeight())),
        },
      });

      const backdropVisual = (): VisualSpec => ({
        hit: closingSig() ? HitMode.IgnoreSubtree : HitMode.SelfOnly,
      });

      const animatedLayerVisual = (): VisualSpec => ({
        hit: closingSig() ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
        transform: matrixSlot.handle,
        layer: { opacity: opacitySlot.handle },
      });

      const panelStyle = () => {
        const { panel } = frozenPlacement();
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(panel.x),
            top: t.LengthPercentageAuto.length(panel.y),
          },
          size: {
            width: t.Dimension.length(Math.max(0, panel.width)),
            height: t.Dimension.length(Math.max(0, panel.height)),
          },
        };
      };

      const panelVisual = (): VisualSpec => {
        const palette = props.palette();
        const { panel } = frozenPlacement();
        const w = Math.max(0, panel.width);
        const h = Math.max(0, panel.height);
        const r = Math.min(radius, w * 0.5, h * 0.5);
        const shadowHex = palette.dark ? '#000000' : '#0f172a';
        const underlay: DrawOp[] = [];

        if (w > 0 && h > 0) {
          underlay.push(
            {
              op: 'shape',
              geometry: {
                kind: 'RRect',
                rect: { x: 0, y: 4, width: w, height: h },
                radius: r,
              },
              paint: {
                color: color4f(shadowHex, palette.dark ? 0.28 : 0.08),
                antiAlias: true,
              },
              bounds: { kind: 'Envelope', rect: [-2, -1, w + 2, h + 6] },
            },
            {
              op: 'shape',
              geometry: {
                kind: 'RRect',
                rect: { x: 0, y: 1, width: w, height: h },
                radius: r,
              },
              paint: {
                color: color4f(shadowHex, palette.dark ? 0.16 : 0.05),
                antiAlias: true,
              },
              bounds: { kind: 'Envelope', rect: [-1, 0, w + 1, h + 3] },
            },
          );
        }

        underlay.push({
          op: 'shape',
          paint: {
            color: color4f(palette.surfaceElevated),
            antiAlias: true,
          },
        });

        if (w > 1 && h > 1) {
          underlay.push({
            op: 'shape',
            geometry: {
              kind: 'RRect',
              rect: { x: 0.5, y: 0.5, width: w - 1, height: h - 1 },
              radius: Math.max(0, r - 0.5),
            },
            paint: {
              style: 'Stroke',
              strokeWidth: 1,
              color: color4f(palette.strong),
              antiAlias: true,
            },
          });
        }

        return {
          shape:
            w > 0 && h > 0
              ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius: r }
              : { kind: 'SelfBox' },
          clip: ClipScope.Children,
          hit: HitMode.Auto,
          underlay,
        };
      };

      return LimNode(
        {
          style: rootStyle,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
          ...(props.zIndex !== undefined ? { zIndex: fixed(props.zIndex) } : {}),
        },
        LimNode({
          style: rootStyle,
          visual: backdropVisual,
          attach: dismissInteractive.attach,
        }),
        LimNode(
          {
            style: rootStyle,
            visual: animatedLayerVisual,
          },
          LimNode(
            {
              style: panelStyle,
              visual: panelVisual,
            },
            props.children(childScope),
          ),
        ),
      );
    },
  });

  return {
    node,
    active: () =>
      phase === 'opening' ||
      phase === 'closing' ||
      opacityTween.isActive() ||
      matrixTween.isActive(),
    isClosing: () => closingSig(),
  };
}
