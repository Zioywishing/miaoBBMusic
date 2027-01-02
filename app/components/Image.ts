/**
 * Native media image surface primitive (`Image`) bound to `globalThis.__lim_media_image`.
 *
 * Owns `Slot<Image>` and `Slot<Scalar>` (alpha fade) inside `scope`, binds the Rust media
 * decoder/cache pipeline on mount, updates on `assetKey`/`role`/`fit` changes, and disposes
 * deterministically in `unbind -> removeNode -> destroyPicture -> destroySlot` order.
 */

import { ClipScope, HitMode, NodeShapeKind, SlotKind, skia, taffy } from '@lim/ui-core';
import type {
  Color4f,
  NodeHandle,
  NodeShape,
  ReactivePaintHandle,
  ReactivePictureHandle,
  SlotHandle,
  TaffyStyle,
  TaffyStyleFull,
  VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  NativeResourcePhase,
  computed,
  createSlot,
  deferDisposePicture,
  deferDisposeReactive,
  readProp,
  readPropOr,
  shallowArrayEqual,
  signal,
  watch,
} from '@lim/signals-runtime';
import type { LimChild, NodeAttachment, Prop, Scope } from '@lim/signals-runtime';
import { autoBounds, makeVisual, pictureOp, rrectShape, shapeOp } from '@lim/signals-widgets';
import { hostMediaImage, imageReveal } from '../native/mediaImage';
import type { MediaImageFit, MediaImageRole } from '../native/mediaImage';
import { mergeTaffyStyle } from './Flex';

export interface ImageProps {
  readonly assetKey: Prop<string>;
  readonly role?: Prop<MediaImageRole | undefined> | undefined;
  readonly width: Prop<number>;
  readonly height: Prop<number>;
  readonly radius?: Prop<number | undefined> | undefined;
  readonly fit?: Prop<MediaImageFit | undefined> | undefined;
  readonly backdrop?: Prop<Color4f | null | undefined> | undefined;
  /** Shared with sibling decorations when the source is hidden for capture. */
  readonly visibilitySlot?: SlotHandle<SlotKind.Scalar> | undefined;
  /** Optional opaque video/media ID exposing this mounted cover node as a shared transition anchor. */
  readonly mediaKey?: Prop<string | undefined> | undefined;
  /** Optional display title paired with `mediaKey` for hero poster fallback. */
  readonly mediaTitle?: Prop<string | undefined> | undefined;
  /** Optional instance key disambiguating multiple visible cards sharing the same `mediaKey`. */
  readonly mediaInstanceKey?: Prop<string | undefined> | undefined;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

export function Image(scope: Scope, props: ImageProps): LimChild {
  const imageSlot = createSlot(scope, SlotKind.Image, null);
  const alphaSlot = createSlot(scope, SlotKind.Scalar, 1);

  const visibility =
    props.visibilitySlot ??
    (props.mediaKey === undefined ? undefined : createSlot(scope, SlotKind.Scalar, 1).handle);

  const assetKeyVal = () => readProp(props.assetKey);
  const roleVal = (): MediaImageRole => readPropOr(props.role, 'photo');
  const widthVal = () => Math.max(0, readProp(props.width));
  const heightVal = () => Math.max(0, readProp(props.height));
  const radiusVal = () => Math.max(0, readPropOr(props.radius, 0));
  const fitVal = (): MediaImageFit => readPropOr(props.fit, 'cover');
  const backdropVal = (): Color4f | null => readPropOr(props.backdrop, null);
  const mediaKeyVal = (): string => readPropOr(props.mediaKey, '');
  const mediaTitleVal = (): string => readPropOr(props.mediaTitle, '');
  const mediaInstanceKeyVal = (): string => readPropOr(props.mediaInstanceKey, '');

  const pictureSig = signal<ReactivePictureHandle | null>(null);
  let paint: ReactivePaintHandle | undefined;
  let bindingId: number | null = null;
  let boundPicture: ReactivePictureHandle | null = null;

  const releaseBinding = (): void => {
    if (bindingId !== null) {
      const id = bindingId;
      hostMediaImage()?.unbind(id);
      bindingId = null;
    }
  };

  // Phase 2 (`Reactive`): unbind the media binding strictly BEFORE `destroyPicture` (Phase 2
  // Picture) and `destroySlot` (Phase 3 Slot), preserving `bindingId` if `unbind` throws so
  // subsequent retries via `scope.dispose()` / `flushDeferredDisposals()` succeed cleanly.
  scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
    releaseBinding();
    if (paint !== undefined) {
      skia().destroyReactive(paint);
      paint = undefined;
    }
  });

  // Phase 2 (`Picture`): destroy the reactive picture strictly AFTER `removeNode` (Phase 1b)
  // and strictly BEFORE `destroySlot` (Phase 3) so `SlotInUse` / `PictureInUse` can never trigger.
  // Preserve `boundPicture` if `destroyPicture` throws so disposal retries recover cleanly.
  scope.onResourceDispose(NativeResourcePhase.Picture, () => {
    if (boundPicture !== null) {
      const pic = boundPicture;
      skia().destroyPicture(pic);
      boundPicture = null;
      pictureSig(null);
    }
  });

  const attachImage: NodeAttachment = (handle: NodeHandle) => {
    const mediaApi = hostMediaImage();
    if (mediaApi !== null) {
      const w = widthVal();
      const h = heightVal();
      const r = radiusVal();
      const mk = mediaKeyVal();
      const mt = mediaTitleVal();
      const mik = mediaInstanceKeyVal();
      const res = mediaApi.bind(
        handle,
        assetKeyVal(),
        roleVal(),
        imageSlot.handle,
        alphaSlot.handle,
        {
          reveal: imageReveal,
          visibilitySlot: visibility,
          fit: fitVal(),
          width: w,
          height: h,
          radius: r,
          ...(mk.length > 0 ? { mediaKey: mk } : {}),
          ...(mt.length > 0 ? { mediaTitle: mt } : {}),
          ...(mik.length > 0 ? { mediaInstanceKey: mik } : {}),
        },
      );
      bindingId = res.id;
      paint = res.paint;
      boundPicture = res.picture;
      pictureSig(res.picture);
    }

    return () => {
      if (!scope.closing && !scope.disposed) {
        let unbindErr: unknown = undefined;
        let hasUnbindErr = false;
        try {
          releaseBinding();
        } catch (err) {
          unbindErr = err;
          hasUnbindErr = true;
        }
        if (paint !== undefined) {
          deferDisposeReactive(paint);
          paint = undefined;
        }
        if (boundPicture !== null) {
          const pic = boundPicture;
          pictureSig(null);
          deferDisposePicture(pic);
          boundPicture = null;
        }
        if (hasUnbindErr) {
          throw unbindErr;
        }
      }
    };
  };

  watch(
    scope,
    () =>
      [
        assetKeyVal(),
        roleVal(),
        fitVal(),
        widthVal(),
        heightVal(),
        radiusVal(),
        mediaKeyVal(),
        mediaTitleVal(),
        mediaInstanceKeyVal(),
      ] as const,
    ([assetKey, role, fit, width, height, radius, mediaKey, mediaTitle, mediaInstanceKey]) => {
      if (bindingId === null) return;
      hostMediaImage()?.update(bindingId, assetKey, role, {
        fit,
        width,
        height,
        radius,
        ...(mediaKey.length > 0 ? { mediaKey } : {}),
        ...(mediaTitle.length > 0 ? { mediaTitle } : {}),
        ...(mediaInstanceKey.length > 0 ? { mediaInstanceKey } : {}),
      });
    },
    { equals: shallowArrayEqual },
  );

  const effectiveStyle = computed<TaffyStyleFull>(() => {
    const t = taffy();
    const st = t.Style.default();
    mergeTaffyStyle(st, readProp(props.style));
    st.flexShrink = 0;
    st.size.width = t.Dimension.length(widthVal());
    st.size.height = t.Dimension.length(heightVal());
    return st;
  });

  const effectiveVisual = computed<VisualSpec>(() => {
    const w = widthVal();
    const h = heightVal();
    const rawR = radiusVal();
    const r = Math.min(rawR, w * 0.5, h * 0.5);
    const shape: NodeShape = r > 0 ? rrectShape(w, h, r) : { kind: NodeShapeKind.SelfBox };
    const bg = backdropVal();
    const pic = pictureSig();

    return makeVisual({
      shape,
      clip: props.visibilitySlot ? ClipScope.None : ClipScope.Content,
      hit: HitMode.IgnoreSubtree,
      ...(props.visibilitySlot || !visibility
        ? { layer: { opacity: alphaSlot.handle } }
        : visibility
          ? { layer: { opacity: visibility } }
          : {}),
      ...(bg !== null ? { underlay: [shapeOp({ color: bg }, { bounds: autoBounds() })] } : {}),
      ...(pic !== null
        ? {
            content: [
              pictureOp(pic, {
                paint: props.visibilitySlot || !visibility ? undefined : paint,
                bounds: autoBounds(),
              }),
            ],
          }
        : {}),
    });
  });

  return LimNode({
    style: effectiveStyle,
    visual: effectiveVisual,
    attach: attachImage,
  });
}
