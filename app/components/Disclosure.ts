/**
 * Unified 160 ms fade + `-6 -> 0 dp` disclosure motion controller (`createDisclosureMotion`).
 *
 * Aligns with `docs/motion-guidelines.md` (Archetype 3: Switchers & Disclosures):
 * - Uses native `createScalarTweenController` + `createMatrixTweenController` over
 *   `SlotKind.Scalar` & `SlotKind.Matrix` with zero per-frame JS re-entry and zero
 *   Taffy height-reflow animations.
 * - Symmetric enter/exit with versioned `onSettled` unmount after exit completes.
 * - Smooth mid-flight interruption & retargeting from current live slot values.
 * - Immediate snap to target state under `reducedMotion`.
 *
 * Strictly zero store/feature/layout/page/router imports.
 */

import { SlotKind, skia } from '@lim/ui-core';
import type { SlotHandle, Vec4 } from '@lim/ui-core';
import {
  batch,
  createSlot,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type Scope,
} from '@lim/signals-runtime';
import { createMatrixTweenController, createScalarTweenController } from '../native/motion';
import { DURATION } from '../theme/motion';

export interface DisclosureMotionOptions {
  readonly open: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly slideY?: number | undefined;
  readonly durationMs?: number | undefined;
}

export interface DisclosureMotionHandle {
  readonly mounted: Accessor<boolean>;
  readonly opacitySlot: SlotHandle<'scalar'>;
  readonly transformSlot: SlotHandle<'matrix'>;
  readonly isActive: () => boolean;
}

type DisclosurePhase = 'closed' | 'opening' | 'open' | 'closing';

const DEFAULT_SLIDE_Y = -6;
const IMMEDIATE_CLOSE_MIN_ALPHA = 0.01;

export function createDisclosureMotion(
  scope: Scope,
  options: DisclosureMotionOptions,
): DisclosureMotionHandle {
  const slideY =
    options.slideY !== undefined && Number.isFinite(options.slideY)
      ? options.slideY
      : DEFAULT_SLIDE_Y;
  const durationMs =
    options.durationMs !== undefined && Number.isFinite(options.durationMs)
      ? Math.max(0, options.durationMs)
      : DURATION.standard;
  const durationSecs = durationMs / 1000;

  const closedMatrix: Vec4 = [1, 1, 0, slideY];
  const openMatrix: Vec4 = [1, 1, 0, 0];

  const opacitySlot = createSlot(scope, SlotKind.Scalar, 0);
  const transformSlot = createSlot(
    scope,
    SlotKind.Matrix,
    slideY === 0 ? skia().Matrix.identity() : skia().Matrix.translate(0, slideY),
  );

  const opacityTween = createScalarTweenController(scope, opacitySlot.handle, {
    initial: 0,
    curve: 'ease',
    durationSecs,
  });
  const matrixTween = createMatrixTweenController(scope, transformSlot.handle, {
    pivot: [0, 0],
    initial: closedMatrix,
    curve: 'ease',
    durationSecs,
  });

  let phase: DisclosurePhase = 'closed';
  const mountedSig = signal(false);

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
      mountedSig(false);
    });
  };

  const syncTransition = (isOpen: boolean, isReduced: boolean): void => {
    if (isOpen) {
      if (isReduced) {
        phase = 'open';
        mountedSig(true);
        opacityTween.snap(1);
        matrixTween.snap(openMatrix);
        return;
      }

      if (phase === 'closed') {
        phase = 'opening';
        mountedSig(true);
        matrixTween.start(openMatrix, {
          durationSecs,
          curve: 'ease',
          from: closedMatrix,
          reducedMotion: false,
        });
        opacityTween.start(
          1,
          {
            durationSecs,
            curve: 'ease',
            from: 0,
            reducedMotion: false,
          },
          handleOpenSettled,
        );
      } else if (phase === 'closing') {
        // Interrupted exit: smoothly retarget from current in-flight value.
        phase = 'opening';
        mountedSig(true);
        matrixTween.start(openMatrix, {
          durationSecs,
          curve: 'ease',
          reducedMotion: false,
        });
        opacityTween.start(
          1,
          {
            durationSecs,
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

    if (isReduced) {
      batch(() => {
        phase = 'closed';
        mountedSig(false);
      });
      opacityTween.snap(0);
      matrixTween.snap(closedMatrix);
      return;
    }

    if (phase !== 'closing') {
      phase = 'closing';
      const curOpacity = opacityTween.current();
      const fromOpacity = curOpacity <= 1e-4 ? IMMEDIATE_CLOSE_MIN_ALPHA : undefined;
      matrixTween.start(closedMatrix, {
        durationSecs,
        curve: 'ease',
        reducedMotion: false,
      });
      opacityTween.start(
        0,
        {
          durationSecs,
          curve: 'ease',
          ...(fromOpacity !== undefined ? { from: fromOpacity } : {}),
          reducedMotion: false,
        },
        handleCloseSettled,
      );
    }
  };

  untrack(() => {
    const initialOpen = options.open();
    const initialReduced = options.reduced();
    if (initialOpen) {
      syncTransition(true, initialReduced);
    } else {
      opacityTween.snap(0);
      matrixTween.snap(closedMatrix);
    }
  });

  watch(
    scope,
    () => [options.open(), options.reduced()] as const,
    ([isOpen, isReduced]) => {
      syncTransition(isOpen, isReduced);
    },
    { equals: shallowArrayEqual },
  );

  return {
    mounted: () => mountedSig(),
    opacitySlot: opacitySlot.handle,
    transformSlot: transformSlot.handle,
    isActive: () =>
      !scope.disposed &&
      (phase === 'opening' ||
        phase === 'closing' ||
        opacityTween.isActive() ||
        matrixTween.isActive()),
  };
}
