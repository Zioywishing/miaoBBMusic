/**
 * Pure-TS 120 Hz shared cover transition overlay (`CoverTransitionOverlay`).
 *
 * Replaces legacy Rust `PosterDraw` + `CoverDecor` with four native `Slot`-driven
 * LIM layers (zero per-frame JS re-entry, zero `PictureRecorder` allocations):
 * 1. Outer viewport clip container (`clipRectSlot`, `SlotRRect` radius `0`) +
 *    inner flying frame container (`frameRectSlot`, `frameRadiusSlot`,
 *    `frameAlphaSlot`, `SlotRRect` + `ClipScope.ContentAndChildren` + black backdrop).
 * 2. Departing start visual layer (`startImageSlot` + `startMatrixSlot` + `startAlphaSlot`):
 *    - `cover-out`: frozen departing stage slice (retaining live video, brightness,
 *      color matrix, aspect, mirror, danmaku, subtitles, controls, scrim, pause glass),
 *      fading smoothly `1 -> 0` over the first 120 ms.
 *    - `cover-in`: static source card cover when provided directly via `startImageSlot`.
 * 3. Target/source card cover layer (`coverImageSlot` + `coverMatrixSlot` + `coverAlphaSlot`):
 *    - `cover-out`: strictly bound to the real target card cover artwork (never a video
 *      frame), held at full opacity (`1.0`) underneath `startImageSlot` so fading the
 *      departing stage slice (`1 -> 0`) produces zero dark-backdrop luminance dip.
 *    - `cover-in`: morphs from card cover crop to stage contain crop, or carries the
 *      live video frame underneath the fading card cover during live handoff.
 * 4. Shared `<CoverOverlayDecor>` subtree wrapped by `decorMatrixSlot` + `decorAlphaSlot`
 *    at the card's original layout dimensions (`cardWidth × cardHeight`) scaled uniformly
 *    without reflow so badges, progress bar, tint, and 1px stroke match static cards 1:1.
 *
 * Also exposes `readingAlphaSlot` (`Slot<Scalar>`) derived from fullscreen progress
 * during fullscreen transitions (`1 -> 0` enter, `0 -> 1` exit, `1` idle).
 */

import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  taffy,
  type SlotHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  Show,
  computed,
  createSlot,
  fixed,
  signal,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { CoverOverlayDecor, type CoverOverlayDecorSpec } from '../components/CoverOverlayDecor';
import { lookupCoverDecorEntry } from '../native/mediaImage';
import { color4f, type ThemePalette } from '../theme/tokens';

export interface CoverTransitionOverlaySlots {
  readonly clipRectSlot: SlotHandle<SlotKind.Vec4>;
  readonly frameRectSlot: SlotHandle<SlotKind.Vec4>;
  readonly frameRadiusSlot: SlotHandle<SlotKind.Scalar>;
  readonly frameAlphaSlot: SlotHandle<SlotKind.Scalar>;
  readonly placeholderAlphaSlot: SlotHandle<SlotKind.Scalar>;
  readonly startImageSlot: SlotHandle<SlotKind.Image>;
  readonly startMatrixSlot: SlotHandle<SlotKind.Matrix>;
  readonly startAlphaSlot: SlotHandle<SlotKind.Scalar>;
  readonly coverImageSlot: SlotHandle<SlotKind.Image>;
  readonly coverMatrixSlot: SlotHandle<SlotKind.Matrix>;
  readonly coverAlphaSlot: SlotHandle<SlotKind.Scalar>;
  readonly decorMatrixSlot: SlotHandle<SlotKind.Matrix>;
  readonly decorAlphaSlot: SlotHandle<SlotKind.Scalar>;
  readonly readingAlphaSlot: SlotHandle<SlotKind.Scalar>;
}

export interface CoverTransitionOverlayPayload {
  /** Serializable pure-TS cover decoration spec matching the static card. */
  readonly decor: CoverOverlayDecorSpec | null;
  /** Original static card cover width in logical dp (never reflowed during flight). */
  readonly cardWidth: number;
  /** Original static card cover height in logical dp (never reflowed during flight). */
  readonly cardHeight: number;
  /** Original static card cover corner radius in logical dp. */
  readonly cardRadius: number;
}

export interface CoverTransitionOverlayFallbackSize {
  readonly width: number;
  readonly height: number;
  readonly radius: number;
}

export interface CoverTransitionOverlayProps {
  readonly placeholder?: Accessor<string | null>;
  /** Stage textures use antialiasing at fractional letterbox boundaries. */
  readonly stageTexture?: Accessor<boolean>;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
}

export interface CoverTransitionOverlayHandle {
  readonly node: LimChild;
  readonly slots: CoverTransitionOverlaySlots;
  readonly setPayload: (payload: CoverTransitionOverlayPayload | null) => void;
  readonly setPayloadFromRegistry: (
    keys: readonly (string | null | undefined)[],
    fallbackSize?: CoverTransitionOverlayFallbackSize,
  ) => boolean;
  readonly active: () => boolean;
}

const ZERO_RECT: readonly [number, number, number, number] = [0, 0, 0, 0];
const UNIT_DST = Object.freeze({ x: 0, y: 0, width: 1, height: 1 });
const AUTO_BOUNDS = Object.freeze({ kind: 'Auto' as const });

function sanitizePositive(val: number, fallback: number): number {
  return Number.isFinite(val) && val > 0 ? val : fallback;
}

function sanitizeNonNegative(val: number, fallback = 0): number {
  return Number.isFinite(val) && val >= 0 ? val : fallback;
}

export function CoverTransitionOverlay(
  scope: Scope,
  props: CoverTransitionOverlayProps,
): CoverTransitionOverlayHandle {
  const t = taffy();

  // Layer 1: viewport clip & flying frame slots
  const clipRectSlot = createSlot(scope, SlotKind.Vec4, ZERO_RECT);
  const frameRectSlot = createSlot(scope, SlotKind.Vec4, ZERO_RECT);
  const frameRadiusSlot = createSlot(scope, SlotKind.Scalar, 0);
  const frameAlphaSlot = createSlot(scope, SlotKind.Scalar, 0);
  const placeholderAlphaSlot = createSlot(scope, SlotKind.Scalar, 0);

  // Layer 2: departing visual slice (cover-out stage snapshot / optional cover-in source)
  const startImageSlot = createSlot(scope, SlotKind.Image, null);
  const startMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const startAlphaSlot = createSlot(scope, SlotKind.Scalar, 0);

  // Layer 3: target/source real card cover image
  const coverImageSlot = createSlot(scope, SlotKind.Image, null);
  const coverMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const coverAlphaSlot = createSlot(scope, SlotKind.Scalar, 0);

  // Layer 4: shared pure-TS <CoverOverlayDecor> transform & opacity
  const decorMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const decorAlphaSlot = createSlot(scope, SlotKind.Scalar, 0);

  // Companion reading-area fade slot driven during fullscreen enter/exit (1 -> 0 -> 1)
  const readingAlphaSlot = createSlot(scope, SlotKind.Scalar, 1);

  const payloadSig = signal<CoverTransitionOverlayPayload | null>(null);

  const setPayload = (payload: CoverTransitionOverlayPayload | null): void => {
    if (payload === null) {
      payloadSig(null);
      // Only end the resource lease. The transition mapping owns all numeric
      // outputs, including the final pose while a new lease is being attached.
      startImageSlot.set(null);
      coverImageSlot.set(null);
      return;
    }
    payloadSig({
      decor: payload.decor,
      cardWidth: sanitizePositive(payload.cardWidth, 1),
      cardHeight: sanitizePositive(payload.cardHeight, 1),
      cardRadius: sanitizeNonNegative(payload.cardRadius, 0),
    });
  };

  const setPayloadFromRegistry = (
    keys: readonly (string | null | undefined)[],
    fallbackSize?: CoverTransitionOverlayFallbackSize,
  ): boolean => {
    const entry = lookupCoverDecorEntry(keys);
    if (entry === null) {
      if (fallbackSize !== undefined) {
        setPayload({
          decor: null,
          cardWidth: fallbackSize.width,
          cardHeight: fallbackSize.height,
          cardRadius: fallbackSize.radius,
        });
      } else {
        setPayload(null);
      }
      return false;
    }
    setPayload({
      decor: entry.spec,
      cardWidth: sanitizePositive(entry.width ?? fallbackSize?.width ?? 1, 1),
      cardHeight: sanitizePositive(entry.height ?? fallbackSize?.height ?? 1, 1),
      cardRadius: sanitizeNonNegative(entry.radius ?? fallbackSize?.radius ?? 0, 0),
    });
    return true;
  };

  const viewportStyle = computed<TaffyStyle>(() => ({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
    },
    size: {
      width: t.Dimension.length(Math.max(1, props.width())),
      height: t.Dimension.length(Math.max(1, props.height())),
    },
  }));

  const outerClipVisual = fixed<VisualSpec>({
    hit: HitMode.IgnoreSubtree,
    shape: { kind: 'SlotRRect', rect: clipRectSlot.handle, radius: 0 },
    clip: ClipScope.Children,
  });

  // Use the flying frame's own geometry for missing artwork. The fallback
  // fades into the destination without clipping either page around the anchor.
  const frameVisual = computed<VisualSpec>(() => {
    const placeholder = props.placeholder?.();
    return {
      hit: HitMode.IgnoreSubtree,
      shape: {
        kind: 'SlotRRect',
        rect: frameRectSlot.handle,
        radius: frameRadiusSlot.handle,
      },
      clip: ClipScope.ContentAndChildren,
      layer: { opacity: placeholder ? placeholderAlphaSlot.handle : frameAlphaSlot.handle },
      // Clip the matte and textures together, just like the source card and stage.
      content: [
        {
          op: 'shape',
          geometry: { kind: 'SlotRRect', rect: frameRectSlot.handle, radius: 0 },
          paint: { color: color4f(placeholder ?? '#000000') },
          bounds: AUTO_BOUNDS,
        },
      ],
    };
  });

  const coverImageVisual = computed<VisualSpec>(() => ({
    shape: { kind: 'SelfBox' },
    clip: ClipScope.None,
    hit: HitMode.IgnoreSubtree,
    transform: coverMatrixSlot.handle,
    transformBounds: AUTO_BOUNDS,
    layer: { opacity: coverAlphaSlot.handle },
    content: [
      {
        op: 'image',
        source: coverImageSlot.handle,
        // Match the stage texture's fractional contain edges at handoff.
        ...(props.stageTexture?.() ? { paint: { antiAlias: true } } : {}),
        dst: UNIT_DST,
        sampling: 'linear',
        bounds: AUTO_BOUNDS,
      },
    ],
  }));

  const startImageVisual = fixed<VisualSpec>({
    shape: { kind: 'SelfBox' },
    clip: ClipScope.None,
    hit: HitMode.IgnoreSubtree,
    transform: startMatrixSlot.handle,
    transformBounds: AUTO_BOUNDS,
    layer: { opacity: startAlphaSlot.handle },
    content: [
      {
        op: 'image',
        source: startImageSlot.handle,
        dst: UNIT_DST,
        sampling: 'linear',
        bounds: AUTO_BOUNDS,
      },
    ],
  });

  const decorPayload = computed<CoverTransitionOverlayPayload | null>(() => {
    const p = payloadSig();
    return p !== null && p.decor !== null ? p : null;
  });

  const node = LimNode(
    {
      style: viewportStyle,
      visual: outerClipVisual,
    },
    // Layer 1b: rounded flying frame with black letterbox backdrop
    LimNode(
      {
        style: viewportStyle,
        visual: frameVisual,
      },
      // Layer 3: real card cover artwork (underneath departing stage slice so crossfade has zero dark dip)
      LimNode({
        style: viewportStyle,
        visual: coverImageVisual,
      }),
      // Layer 2: departing frozen stage slice on cover-out (fades 1 -> 0 in first 120 ms)
      LimNode({
        style: viewportStyle,
        visual: startImageVisual,
      }),
      // Layer 4: shared <CoverOverlayDecor> at resting card dimensions, scaled via decorMatrixSlot
      Show({
        when: decorPayload,
        children: (decorScope, currentPayload) =>
          LimNode(
            {
              style: computed<TaffyStyle>(() => {
                const p = currentPayload();
                return {
                  position: t.Position.Absolute,
                  inset: {
                    left: t.LengthPercentageAuto.length(0),
                    top: t.LengthPercentageAuto.length(0),
                  },
                  size: {
                    width: t.Dimension.length(p.cardWidth),
                    height: t.Dimension.length(p.cardHeight),
                  },
                };
              }),
              visual: fixed<VisualSpec>({
                hit: HitMode.IgnoreSubtree,
                transform: decorMatrixSlot.handle,
                transformBounds: AUTO_BOUNDS,
              }),
            },
            CoverOverlayDecor(decorScope, {
              width: () => currentPayload().cardWidth,
              height: () => currentPayload().cardHeight,
              radius: () => currentPayload().cardRadius,
              spec: () => currentPayload().decor,
              palette: props.palette,
              opacitySlot: decorAlphaSlot.handle,
            }),
          ),
      }),
    ),
  );

  const slots: CoverTransitionOverlaySlots = {
    clipRectSlot: clipRectSlot.handle,
    frameRectSlot: frameRectSlot.handle,
    frameRadiusSlot: frameRadiusSlot.handle,
    frameAlphaSlot: frameAlphaSlot.handle,
    placeholderAlphaSlot: placeholderAlphaSlot.handle,
    startImageSlot: startImageSlot.handle,
    startMatrixSlot: startMatrixSlot.handle,
    startAlphaSlot: startAlphaSlot.handle,
    coverImageSlot: coverImageSlot.handle,
    coverMatrixSlot: coverMatrixSlot.handle,
    coverAlphaSlot: coverAlphaSlot.handle,
    decorMatrixSlot: decorMatrixSlot.handle,
    decorAlphaSlot: decorAlphaSlot.handle,
    readingAlphaSlot: readingAlphaSlot.handle,
  };

  return {
    node,
    slots,
    setPayload,
    setPayloadFromRegistry,
    active: () => untrack(payloadSig) !== null,
  };
}
