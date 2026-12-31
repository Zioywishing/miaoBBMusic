/**
 * Unified native overlay / modal / edge-sheet / lightbox container (`ModalSheet`).
 *
 * Strictly enforces `docs/motion-guidelines.md`:
 * - `'dialog'`       : synced scrim fade + `scale 0.98 -> 1.0` + `translateY +8 -> 0 dp` + fade
 * - `'bottom-sheet'` : pure axial bottom-edge slide `translateY(sheetHeight * (1 - p))`, no scale
 * - `'side-sheet'`   : pure axial right-edge slide `translateX(sheetWidth * (1 - p))`, clipped
 * - `'lightbox'`     : dark scrim + `scale 0.96 -> 1.0` + fade
 * - Independent `matrixSlot` & `opacitySlot` per instance (Invariant #3: layer isolation)
 * - In-flight retargeting from current progress (Invariant #4)
 * - Exit geometry freeze + `HitMode.IgnoreSubtree` during closing (Invariant #2)
 * - `reducedMotion` snaps directly to terminal state (Invariant #5)
 *
 * Strictly zero store/feature/layout/router imports.
 */

import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  taffy,
  type Matrix3,
  type SlotHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  Show,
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
import { DURATION, easeCurve } from '../theme/motion';
import { color4f, type ThemePalette } from '../theme/tokens';

export type ModalSheetVariant = 'dialog' | 'bottom-sheet' | 'side-sheet' | 'lightbox';

export interface ModalSheetProps {
  readonly open: Accessor<boolean>;
  readonly variant: Accessor<ModalSheetVariant>;
  readonly presentationKey?: Accessor<string | number> | undefined;
  readonly sheetWidth?: Accessor<number> | undefined;
  readonly sheetHeight?: Accessor<number> | undefined;
  readonly viewportWidth: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly showScrim?: Accessor<boolean> | undefined;
  readonly blockDismiss?: Accessor<boolean> | undefined;
  readonly embedded?: Accessor<boolean> | undefined;
  readonly zIndex?: number | undefined;
  readonly onDismiss?: (() => void) | undefined;
  readonly nowMs?: (() => number) | undefined;
  readonly children: (scope: Scope) => LimChild;
}

export interface ModalSheetHandle {
  readonly node: LimChild;
  readonly sample: (nowMs: number) => boolean;
  readonly active: () => boolean;
  readonly isClosing: () => boolean;
  readonly progress: Accessor<number>;
  readonly matrixSlot: SlotHandle<'matrix'>;
  readonly opacitySlot: SlotHandle<'scalar'>;
}

type MotionPhase = 'closed' | 'opening' | 'open' | 'closing';

interface FrozenSheetGeometry {
  readonly variant: ModalSheetVariant;
  readonly viewportWidth: number;
  readonly viewportHeight: number;
  readonly sheetWidth: number;
  readonly sheetHeight: number;
  readonly showScrim: boolean;
  readonly embedded: boolean;
}

const DIALOG_SCALE_DELTA = 0.02;
const DIALOG_OFFSET_Y = 8;
const LIGHTBOX_SCALE_DELTA = 0.04;
const LIGHTBOX_SCRIM_HEX = '#000000e6';

function clamp(v: number, min: number, max: number): number {
  if (v < min) return min;
  if (v > max) return max;
  return v;
}

function encodePresentationKey(key: string | number | undefined): string {
  return key === undefined ? 'default' : `${typeof key}:${String(key)}`;
}

function computeSheetMatrix(geom: FrozenSheetGeometry, progress: number): Matrix3 {
  const clamped = clamp(progress, 0, 1);
  const k = 1 - clamped;
  if (k <= 0) {
    return skia().Matrix.identity();
  }

  switch (geom.variant) {
    case 'bottom-sheet':
      return skia().Matrix.translate(0, geom.sheetHeight * k);
    case 'side-sheet':
      return skia().Matrix.translate(geom.sheetWidth * k, 0);
    case 'lightbox': {
      const scale = 1 - LIGHTBOX_SCALE_DELTA * k;
      const cx = geom.viewportWidth * 0.5;
      const cy = geom.viewportHeight * 0.5;
      return [scale, 0, cx * (1 - scale), 0, scale, cy * (1 - scale), 0, 0, 1];
    }
    case 'dialog': {
      const scale = 1 - DIALOG_SCALE_DELTA * k;
      const cx = geom.viewportWidth * 0.5;
      const cy = geom.viewportHeight * 0.5;
      return [
        scale,
        0,
        cx * (1 - scale),
        0,
        scale,
        cy * (1 - scale) + DIALOG_OFFSET_Y * k,
        0,
        0,
        1,
      ];
    }
  }
}

export function ModalSheet(scope: Scope, props: ModalSheetProps): ModalSheetHandle {
  const t = taffy();
  const matrixSlotRef = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const opacitySlotRef = createSlot(scope, SlotKind.Scalar, 0);

  const readGeometry = (): FrozenSheetGeometry => {
    const variant = props.variant();
    const viewportWidth = Math.max(0, props.viewportWidth());
    const viewportHeight = Math.max(0, props.viewportHeight());
    const embedded = props.embedded?.() ?? false;
    const rawSheetW = props.sheetWidth?.() ?? Math.min(viewportWidth * 0.9, 416);
    const rawSheetH = props.sheetHeight?.() ?? viewportHeight * 0.82;
    const sheetWidth = Math.max(0, Math.min(viewportWidth, rawSheetW));
    const sheetHeight = Math.max(0, Math.min(viewportHeight, rawSheetH));
    const showScrim = props.showScrim !== undefined ? props.showScrim() : !embedded;
    return {
      variant,
      viewportWidth,
      viewportHeight,
      sheetWidth,
      sheetHeight,
      showScrim,
      embedded,
    };
  };

  let phase: MotionPhase = 'closed';
  let currentProgress = 0;
  let originProgress = 0;
  let startedAt: number | null = null;
  let lastSampleNow: number | null = null;
  let activeKeyRaw: string | number | undefined = undefined;
  let hasActiveKey = false;

  const progressSig = signal(0);
  const mountedKey = signal<string | null>(null);
  const closingSig = signal(false);
  const frozenGeom = signal<FrozenSheetGeometry>(untrack(readGeometry));

  const resolveStartNow = (): number | null => {
    if (props.nowMs === undefined) return null;
    const raw = props.nowMs();
    if (!Number.isFinite(raw)) return null;
    return lastSampleNow !== null ? Math.max(raw, lastSampleNow) : raw;
  };

  const applySlots = (progress: number, geom: FrozenSheetGeometry): void => {
    const p = clamp(progress, 0, 1);
    currentProgress = p;
    progressSig(p);
    if (!matrixSlotRef.disposed) {
      matrixSlotRef.set(computeSheetMatrix(geom, p));
    }
    if (!opacitySlotRef.disposed) {
      opacitySlotRef.set(p);
    }
  };

  const syncTransition = (
    isOpen: boolean,
    nextKey: string | number | undefined,
    isReduced: boolean,
  ): void => {
    if (isOpen) {
      const nextGeom = untrack(readGeometry);
      frozenGeom(nextGeom);
      const encoded = encodePresentationKey(nextKey);
      const keyChanged = hasActiveKey && !Object.is(activeKeyRaw, nextKey);

      if (isReduced) {
        phase = 'open';
        originProgress = 1;
        startedAt = null;
        activeKeyRaw = nextKey;
        hasActiveKey = true;
        closingSig(false);
        mountedKey(encoded);
        applySlots(1, nextGeom);
        return;
      }

      if (phase === 'closed' || keyChanged) {
        phase = 'opening';
        originProgress = 0;
        startedAt = resolveStartNow();
        activeKeyRaw = nextKey;
        hasActiveKey = true;
        closingSig(false);
        mountedKey(encoded);
        applySlots(0, nextGeom);
      } else if (phase === 'closing') {
        // Interrupted exit: smoothly retarget from current in-flight progress back to 1.0.
        phase = 'opening';
        originProgress = currentProgress;
        startedAt = resolveStartNow();
        activeKeyRaw = nextKey;
        hasActiveKey = true;
        closingSig(false);
        mountedKey(encoded);
        applySlots(currentProgress, nextGeom);
      }
      return;
    }

    // isOpen === false
    if (phase === 'closed') {
      return;
    }

    if (isReduced) {
      phase = 'closed';
      originProgress = 0;
      startedAt = null;
      activeKeyRaw = undefined;
      hasActiveKey = false;
      closingSig(false);
      mountedKey(null);
      applySlots(0, untrack(frozenGeom));
      return;
    }

    if (phase !== 'closing') {
      // Freeze sheet/dialog geometry for the entire 160 ms exit animation.
      phase = 'closing';
      originProgress = currentProgress;
      startedAt = resolveStartNow();
      closingSig(true);
      applySlots(currentProgress, untrack(frozenGeom));
    }
  };

  untrack(() => {
    const initialOpen = props.open();
    const initialKey = props.presentationKey?.();
    const initialReduced = props.reduced();
    if (initialOpen) {
      syncTransition(true, initialKey, initialReduced);
    } else {
      applySlots(0, frozenGeom());
    }
  });

  watch(
    scope,
    () => [props.open(), props.presentationKey?.(), props.reduced()] as const,
    ([isOpen, key, isReduced]) => {
      syncTransition(isOpen, key, isReduced);
    },
    { equals: shallowArrayEqual },
  );

  // Sync live geometry only while open/opening; strictly frozen during closing.
  watch(
    scope,
    () =>
      [
        props.variant(),
        props.viewportWidth(),
        props.viewportHeight(),
        props.sheetWidth?.(),
        props.sheetHeight?.(),
        props.showScrim?.(),
        props.embedded?.(),
      ] as const,
    () => {
      if (phase === 'opening' || phase === 'open') {
        const nextGeom = untrack(readGeometry);
        frozenGeom(nextGeom);
        applySlots(currentProgress, nextGeom);
      }
    },
    { equals: shallowArrayEqual },
  );

  const sample = (nowMs: number): boolean => {
    if (scope.disposed || scope.closing) return false;
    if (Number.isFinite(nowMs)) {
      lastSampleNow = nowMs;
    }
    if (phase !== 'opening' && phase !== 'closing') {
      return false;
    }
    if (untrack(() => props.reduced())) {
      const target = phase === 'opening' ? 1 : 0;
      phase = target === 1 ? 'open' : 'closed';
      startedAt = null;
      closingSig(false);
      if (target === 0) {
        activeKeyRaw = undefined;
        hasActiveKey = false;
        mountedKey(null);
      }
      applySlots(target, untrack(frozenGeom));
      return false;
    }

    if (startedAt === null) {
      startedAt = nowMs;
    }
    const elapsed = Math.max(0, nowMs - startedAt);
    const done = elapsed >= DURATION.standard;
    const eased = done ? 1 : easeCurve(elapsed / DURATION.standard);
    const geom = untrack(frozenGeom);

    if (phase === 'opening') {
      const nextP = done ? 1 : originProgress + (1 - originProgress) * eased;
      applySlots(nextP, geom);
      if (done) {
        phase = 'open';
        startedAt = null;
        return false;
      }
      return true;
    }

    // phase === 'closing'
    const nextP = done ? 0 : originProgress * (1 - eased);
    applySlots(nextP, geom);
    if (done) {
      phase = 'closed';
      originProgress = 0;
      startedAt = null;
      activeKeyRaw = undefined;
      hasActiveKey = false;
      closingSig(false);
      mountedKey(null);
      return false;
    }
    return true;
  };

  const node = Show({
    when: mountedKey,
    keyed: true,
    children: (childScope) => {
      const backdropInteractive = useInteractive(childScope, props.interactions, {
        onClick: () => {
          if (untrack(closingSig)) return;
          if (untrack(() => props.blockDismiss?.() ?? false)) return;
          props.onDismiss?.();
        },
        trackPress: false,
        trackHover: false,
      });

      const fullViewportStyle = (): TaffyStyle => {
        const g = frozenGeom();
        return {
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(0),
            top: t.LengthPercentageAuto.length(0),
          },
          size: {
            width: t.Dimension.length(g.viewportWidth),
            height: t.Dimension.length(g.viewportHeight),
          },
        };
      };

      const backdropVisual = (): VisualSpec => {
        const g = frozenGeom();
        const palette = props.palette();
        const closing = closingSig();
        const scrimHex = g.variant === 'lightbox' ? LIGHTBOX_SCRIM_HEX : palette.scrim;
        if (!g.showScrim) {
          return {
            hit: closing ? HitMode.IgnoreSubtree : HitMode.SelfOnly,
          };
        }
        return {
          hit: closing ? HitMode.IgnoreSubtree : HitMode.SelfOnly,
          layer: { opacity: opacitySlotRef.handle },
          content: [
            {
              op: 'shape',
              paint: { color: color4f(scrimHex) },
            },
          ],
        };
      };

      const clipFrameStyle = (): TaffyStyle => {
        const g = frozenGeom();
        if (g.variant === 'bottom-sheet') {
          const top = Math.max(0, g.viewportHeight - g.sheetHeight);
          return {
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              top: t.LengthPercentageAuto.length(top),
            },
            size: {
              width: t.Dimension.length(g.viewportWidth),
              height: t.Dimension.length(g.sheetHeight),
            },
          };
        }
        if (g.variant === 'side-sheet') {
          const left = Math.max(0, g.viewportWidth - g.sheetWidth);
          return {
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(left),
              top: t.LengthPercentageAuto.length(0),
            },
            size: {
              width: t.Dimension.length(g.sheetWidth),
              height: t.Dimension.length(g.viewportHeight),
            },
          };
        }
        return fullViewportStyle();
      };

      const clipFrameVisual = (): VisualSpec => {
        const g = frozenGeom();
        const closing = closingSig();
        if (g.variant === 'side-sheet') {
          return {
            shape: {
              kind: 'Rect',
              rect: { x: 0, y: 0, width: g.sheetWidth, height: g.viewportHeight },
            },
            clip: ClipScope.Children,
            hit: closing ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
          };
        }
        if (g.variant === 'bottom-sheet') {
          return {
            shape: {
              kind: 'Rect',
              rect: { x: 0, y: 0, width: g.viewportWidth, height: g.sheetHeight },
            },
            clip: ClipScope.Children,
            hit: closing ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
          };
        }
        return {
          hit: closing ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
        };
      };

      const contentContainerStyle = (): TaffyStyle => {
        const g = frozenGeom();
        if (g.variant === 'bottom-sheet') {
          return {
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Column,
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              top: t.LengthPercentageAuto.length(0),
            },
            size: {
              width: t.Dimension.length(g.viewportWidth),
              height: t.Dimension.length(g.sheetHeight),
            },
          };
        }
        if (g.variant === 'side-sheet') {
          return {
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Column,
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              top: t.LengthPercentageAuto.length(0),
            },
            size: {
              width: t.Dimension.length(g.sheetWidth),
              height: t.Dimension.length(g.viewportHeight),
            },
          };
        }
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(0),
            top: t.LengthPercentageAuto.length(0),
          },
          size: {
            width: t.Dimension.length(g.viewportWidth),
            height: t.Dimension.length(g.viewportHeight),
          },
        };
      };

      const contentContainerVisual = (): VisualSpec => {
        const g = frozenGeom();
        const closing = closingSig();
        const isEdgeSheet = g.variant === 'bottom-sheet' || g.variant === 'side-sheet';
        const fadeContent = !isEdgeSheet;
        return {
          hit: closing
            ? HitMode.IgnoreSubtree
            : isEdgeSheet
              ? HitMode.Auto
              : HitMode.PassThroughSelf,
          transform: matrixSlotRef.handle,
          ...(fadeContent ? { layer: { opacity: opacitySlotRef.handle } } : {}),
        };
      };

      return LimNode(
        {
          style: fullViewportStyle,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
          ...(props.zIndex !== undefined ? { zIndex: fixed(props.zIndex) } : {}),
        },
        Show({
          when: () => !frozenGeom().embedded,
          children: () =>
            LimNode({
              style: fullViewportStyle,
              visual: backdropVisual,
              attach: backdropInteractive.attach,
            }),
        }),
        LimNode(
          {
            style: clipFrameStyle,
            visual: clipFrameVisual,
          },
          LimNode(
            {
              style: contentContainerStyle,
              visual: contentContainerVisual,
            },
            props.children(childScope),
          ),
        ),
      );
    },
  });

  return {
    node,
    sample,
    active: () => phase === 'opening' || phase === 'closing',
    isClosing: () => closingSig(),
    progress: () => progressSig(),
    matrixSlot: matrixSlotRef.handle,
    opacitySlot: opacitySlotRef.handle,
  };
}
