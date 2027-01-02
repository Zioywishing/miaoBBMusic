/**
 * Unified native overlay / modal / edge-sheet / lightbox container (`ModalSheet`).
 *
 * Strictly enforces `docs/motion-guidelines.md` driven purely by native `lim-motion` tweens
 * and versioned `onSettled` completion callbacks (zero per-frame JS re-entry):
 * - `'dialog'`       : synced scrim fade + `scale 0.98 -> 1.0` + `translateY +8 -> 0 dp` + fade
 * - `'bottom-sheet'` : pure axial bottom-edge slide `translateY(sheetHeight -> 0)`, no scale
 * - `'side-sheet'`   : pure axial right-edge slide `translateX(sheetWidth -> 0)`, clipped
 * - `'lightbox'`     : dark scrim + `scale 0.96 -> 1.0` + fade
 * - Independent `matrixSlot` & `opacitySlot` per instance (Invariant #3: layer isolation)
 * - In-flight retargeting from current live tween state (Invariant #4)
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
  type SlotHandle,
  type TaffyStyle,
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
import {
  A11yAction,
  A11yRole,
  useInteractive,
  type InteractionRegistry,
  type LimA11yNodeSpec,
} from '@lim/signals-widgets';
import { createMatrixTweenController, createScalarTweenController } from '../native/motion';
import { DURATION } from '../theme/motion';
import { color4f, type ThemePalette } from '../theme/tokens';

// Native input uses this role description to distinguish the backdrop from dialog controls.
export function modalBackdropA11y(disabled: boolean): LimA11yNodeSpec {
  return {
    role: A11yRole.Button,
    roleDescription: '模态遮罩',
    label: '关闭浮层',
    disabled,
    actions: disabled ? [] : [A11yAction.Click],
  };
}

export type ModalSheetVariant = 'dialog' | 'bottom-sheet' | 'side-sheet' | 'lightbox';

export interface ModalSheetProps {
  readonly open: Accessor<boolean>;
  readonly variant: Accessor<ModalSheetVariant>;
  readonly presentationKey?: Accessor<string | number> | undefined;
  readonly sheetWidth?: Accessor<number> | undefined;
  readonly sheetHeight?: Accessor<number> | undefined;
  readonly bottomInset?: Accessor<number> | undefined;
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
  readonly bottomInset: number;
  readonly showScrim: boolean;
  readonly embedded: boolean;
}

const STANDARD_DURATION_SECS = DURATION.standard / 1000;
const OPEN_MATRIX: Vec4 = [1, 1, 0, 0];
const LIGHTBOX_SCRIM_HEX = '#000000e6';

function encodePresentationKey(key: string | number | undefined): string {
  return key === undefined ? 'default' : `${typeof key}:${String(key)}`;
}

function closedMatrixAndPivot(geom: FrozenSheetGeometry): {
  readonly closed: Vec4;
  readonly pivot: Vec2;
} {
  switch (geom.variant) {
    case 'bottom-sheet':
      return { closed: [1, 1, 0, geom.sheetHeight], pivot: [0, 0] };
    case 'side-sheet':
      return { closed: [1, 1, geom.sheetWidth, 0], pivot: [0, 0] };
    case 'lightbox':
      return {
        closed: [0.96, 0.96, 0, 0],
        pivot: [geom.viewportWidth * 0.5, geom.viewportHeight * 0.5],
      };
    case 'dialog':
      return {
        closed: [0.98, 0.98, 0, 8],
        pivot: [geom.viewportWidth * 0.5, geom.viewportHeight * 0.5],
      };
  }
}

export function ModalSheet(scope: Scope, props: ModalSheetProps): ModalSheetHandle {
  const t = taffy();

  const readGeometry = (): FrozenSheetGeometry => {
    const variant = props.variant();
    const viewportWidth = Math.max(0, props.viewportWidth());
    const viewportHeight = Math.max(0, props.viewportHeight());
    const embedded = props.embedded?.() ?? false;
    const rawSheetW = props.sheetWidth?.() ?? Math.min(viewportWidth * 0.9, 416);
    const rawSheetH = props.sheetHeight?.() ?? viewportHeight * 0.82;
    const bottomInset = Math.max(0, Math.min(viewportHeight, props.bottomInset?.() ?? 0));
    const sheetWidth = Math.max(0, Math.min(viewportWidth, rawSheetW));
    const sheetHeight = Math.max(0, Math.min(Math.max(0, viewportHeight - bottomInset), rawSheetH));
    const showScrim = props.showScrim !== undefined ? props.showScrim() : !embedded;
    return {
      variant,
      viewportWidth,
      viewportHeight,
      sheetWidth,
      sheetHeight,
      bottomInset,
      showScrim,
      embedded,
    };
  };

  const initialGeom = untrack(readGeometry);
  const initialSpec = closedMatrixAndPivot(initialGeom);

  const matrixSlotRef = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const opacitySlotRef = createSlot(scope, SlotKind.Scalar, 0);

  const matrixTween = createMatrixTweenController(scope, matrixSlotRef.handle, {
    pivot: initialSpec.pivot,
    initial: initialSpec.closed,
    curve: 'ease',
    durationSecs: STANDARD_DURATION_SECS,
  });
  const opacityTween = createScalarTweenController(scope, opacitySlotRef.handle, {
    initial: 0,
    curve: 'ease',
    durationSecs: STANDARD_DURATION_SECS,
  });

  let phase: MotionPhase = 'closed';
  let activeKeyRaw: string | number | undefined = undefined;
  let hasActiveKey = false;

  const mountedKey = signal<string | null>(null);
  const closingSig = signal(false);
  const frozenGeom = signal<FrozenSheetGeometry>(initialGeom);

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
      activeKeyRaw = undefined;
      hasActiveKey = false;
      closingSig(false);
      mountedKey(null);
    });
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
      const { closed, pivot } = closedMatrixAndPivot(nextGeom);

      if (isReduced) {
        phase = 'open';
        activeKeyRaw = nextKey;
        hasActiveKey = true;
        closingSig(false);
        mountedKey(encoded);
        matrixTween.snap(OPEN_MATRIX, pivot);
        opacityTween.snap(1);
        return;
      }

      if (phase === 'closed' || keyChanged) {
        phase = 'opening';
        activeKeyRaw = nextKey;
        hasActiveKey = true;
        closingSig(false);
        mountedKey(encoded);
        matrixTween.start(OPEN_MATRIX, {
          durationSecs: STANDARD_DURATION_SECS,
          curve: 'ease',
          pivot,
          from: closed,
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
        // Interrupted exit: smoothly retarget from live tween state back to open.
        phase = 'opening';
        activeKeyRaw = nextKey;
        hasActiveKey = true;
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

    const frozen = untrack(frozenGeom);
    const { closed, pivot } = closedMatrixAndPivot(frozen);
    const curOpacity = opacityTween.current();

    if (isReduced || curOpacity <= 1e-4) {
      batch(() => {
        phase = 'closed';
        activeKeyRaw = undefined;
        hasActiveKey = false;
        closingSig(false);
        mountedKey(null);
      });
      matrixTween.snap(closed, pivot);
      opacityTween.snap(0);
      return;
    }

    if (phase !== 'closing') {
      // Freeze sheet/dialog geometry for the entire 160 ms exit animation.
      phase = 'closing';
      closingSig(true);
      matrixTween.start(closed, {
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
          reducedMotion: false,
        },
        handleCloseSettled,
      );
    }
  };

  untrack(() => {
    const initialOpen = props.open();
    const initialKey = props.presentationKey?.();
    const initialReduced = props.reduced();
    if (initialOpen) {
      syncTransition(true, initialKey, initialReduced);
    } else {
      matrixTween.snap(initialSpec.closed, initialSpec.pivot);
      opacityTween.snap(0);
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
        matrixTween.setPivot(closedMatrixAndPivot(nextGeom).pivot);
      }
    },
    { equals: shallowArrayEqual },
  );

  const node = Show({
    when: mountedKey,
    keyed: true,
    children: (childScope) => {
      const backdropInteractive = useInteractive(childScope, props.interactions, {
        a11y: () => modalBackdropA11y(closingSig() || !!props.blockDismiss?.() || !props.onDismiss),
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
          const top = Math.max(0, g.viewportHeight - g.bottomInset - g.sheetHeight);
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
    active: () =>
      phase === 'opening' ||
      phase === 'closing' ||
      opacityTween.isActive() ||
      matrixTween.isActive(),
    isClosing: () => closingSig(),
    progress: () => opacityTween.current(),
    matrixSlot: matrixSlotRef.handle,
    opacitySlot: opacitySlotRef.handle,
  };
}
