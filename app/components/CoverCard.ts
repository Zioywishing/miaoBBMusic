import {
  LimNode,
  computed,
  createSlot,
  fixed,
  shallowArrayEqual,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  taffy,
  type Color4f,
  type NodeShape,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { registerTransientCaptureMask } from '../native/interactions';
import { bindCoverDecorSpec, type CoverOverlayDecorSpec } from '../native/mediaImage';
import { createMatrixTweenController } from '../native/motion';
import { DURATION, SCALE } from '../theme/motion';
import { RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../theme/tokens';
import {
  COVER_DECOR_ME_PROGRESS_TRACK,
  CoverOverlayDecor,
  createCoverFrame,
  resolveCoverHairlineBorder,
} from './CoverOverlayDecor';
import { Column, resolveMaybeProp, type MaybeProp } from './Flex';
import { Image } from './Image';
import { Text } from './Text';

export interface CoverCardProps {
  readonly width: Accessor<number>;
  readonly aspectRatio?: number | undefined;
  readonly radius?: number | undefined;
  readonly coverAsset: Accessor<string>;
  readonly title: Accessor<string>;
  readonly mediaKey?: Accessor<string | undefined> | undefined;
  readonly mediaTitle?: Accessor<string | undefined> | undefined;
  readonly mediaInstanceKey?: Accessor<string | undefined> | undefined;
  readonly progress?: Accessor<number | null> | undefined;
  readonly progressTrackColor?: MaybeProp<Color4f | undefined> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onClick: () => void;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

const DEFAULT_ASPECT_RATIO = 16 / 9;
const TITLE_BLOCK_HEIGHT = 54;
const DEFAULT_PROGRESS_TRACK_COLOR = COVER_DECOR_ME_PROGRESS_TRACK;
const SCALE_DURATION_SECS = DURATION.micro / 1000;

export function CoverCard(scope: Scope, props: CoverCardProps): LimChild {
  const t = taffy();
  const aspectRatio = props.aspectRatio ?? DEFAULT_ASPECT_RATIO;
  const radius = props.radius ?? RADIUS.cover;

  const cardWidth = computed(() => Math.max(1, props.width()));
  const coverHeight = computed(() => cardWidth() / aspectRatio);
  const totalHeight = computed(() => coverHeight() + TITLE_BLOCK_HEIGHT);
  const mediaKeyText = computed(() => {
    const raw = props.mediaKey?.();
    return raw !== null && raw !== undefined ? raw.trim() : '';
  });
  const mediaTitleText = computed(() => {
    const explicit = props.mediaTitle?.();
    return explicit !== undefined && explicit.length > 0 ? explicit : props.title();
  });
  const mediaInstanceKeyText = computed(() => {
    const raw = props.mediaInstanceKey?.();
    return raw !== null && raw !== undefined ? raw.trim() : '';
  });
  const progressRatio = computed<number | null>(() => {
    const ratio = props.progress?.();
    if (ratio === null || ratio === undefined || !Number.isFinite(ratio)) return null;
    return Math.max(0, Math.min(1, ratio));
  });
  const resolvedProgressTrackColor = computed<Color4f>(
    () => resolveMaybeProp(props.progressTrackColor) ?? DEFAULT_PROGRESS_TRACK_COLOR,
  );
  const coverFrame = createCoverFrame(scope);
  const coverDecorSpec = computed<CoverOverlayDecorSpec>(() => {
    const borderColor = resolveCoverHairlineBorder(props.palette());
    const prog = progressRatio();
    return {
      ...(prog !== null && prog > 0
        ? {
            progress: prog,
            progressColor: color4f('#ffffff'),
            progressTrackColor: resolvedProgressTrackColor(),
            progressHeight: 2,
            progressInsetX: 10,
            progressBottom: 4,
            progressRadius: 1,
          }
        : {}),
      borderColor,
    };
  });

  bindCoverDecorSpec(
    scope,
    () => [mediaInstanceKeyText(), mediaKeyText(), props.coverAsset()],
    coverDecorSpec,
    () => ({ width: cardWidth(), height: coverHeight(), radius }),
  );

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onClick(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.title(),
    }),
  });

  const coverScaleSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const coverScaleTween = createMatrixTweenController(scope, coverScaleSlot.handle, {
    pivot: [untrack(cardWidth) * 0.5, untrack(coverHeight) * 0.5],
    initial: [SCALE.rest, SCALE.rest, 0, 0],
    curve: 'ease',
    durationSecs: SCALE_DURATION_SECS,
  });

  registerTransientCaptureMask(scope, () => {
    const savedScale = coverScaleSlot.disposed ? null : coverScaleSlot.get();
    if (!coverScaleSlot.disposed) {
      coverScaleSlot.set(skia().Matrix.identity());
    }
    return () => {
      if (savedScale !== null && !coverScaleSlot.disposed) {
        coverScaleSlot.set(savedScale);
      }
    };
  });

  watch(
    scope,
    () => [cardWidth(), coverHeight()] as const,
    ([w, h]) => {
      coverScaleTween.setPivot([w * 0.5, h * 0.5]);
    },
    { equals: shallowArrayEqual },
  );

  watch(
    scope,
    () => [interactive.pressed(), interactive.hovered(), props.reduced()] as const,
    ([pressed, hovered, isReduced]) => {
      const target = isReduced
        ? SCALE.rest
        : pressed
          ? SCALE.press
          : hovered
            ? SCALE.hover
            : SCALE.rest;
      const pivot: readonly [number, number] = [
        untrack(cardWidth) * 0.5,
        untrack(coverHeight) * 0.5,
      ];
      if (isReduced) {
        coverScaleTween.snap([target, target, 0, 0], pivot);
      } else {
        coverScaleTween.start([target, target, 0, 0], {
          durationSecs: SCALE_DURATION_SECS,
          curve: 'ease',
          pivot,
          reducedMotion: false,
        });
      }
    },
    { equals: shallowArrayEqual },
  );

  const coverContainerStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    position: t.Position.Relative,
    flexShrink: 0,
    size: {
      width: t.Dimension.length(cardWidth()),
      height: t.Dimension.length(coverHeight()),
    },
  }));

  const coverContainerVisual = computed<VisualSpec>(() => {
    const w = cardWidth();
    const h = coverHeight();
    const r = Math.min(radius, w * 0.5, h * 0.5);
    const shape: NodeShape =
      r > 0
        ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius: r }
        : { kind: 'SelfBox' };
    return {
      shape,
      clip: ClipScope.ContentAndChildren,
      hit: HitMode.IgnoreSubtree,
      transform: coverScaleSlot.handle,
      ...coverFrame.visual,
    };
  });

  return Column(
    scope,
    {
      width: cardWidth,
      height: totalHeight,
      shrink: 0,
      ...(props.style !== undefined ? { style: props.style } : {}),
      visual: fixed({ hit: HitMode.Auto }),
      attach: interactive.attach,
    },
    LimNode(
      {
        style: coverContainerStyle,
        visual: coverContainerVisual,
      },
      Image(scope, {
        assetKey: props.coverAsset,
        role: fixed('cover'),
        width: cardWidth,
        height: coverHeight,
        radius: fixed(radius),
        fit: fixed('cover'),
        visibilitySlot: coverFrame.visibilitySlot,
        ...(props.mediaKey !== undefined ? { mediaKey: mediaKeyText } : {}),
        ...(props.mediaKey !== undefined || props.mediaTitle !== undefined
          ? { mediaTitle: mediaTitleText }
          : {}),
        ...(props.mediaInstanceKey !== undefined ? { mediaInstanceKey: mediaInstanceKeyText } : {}),
      }),
      CoverOverlayDecor(scope, {
        width: cardWidth,
        height: coverHeight,
        radius: fixed(radius),
        spec: coverDecorSpec,
        palette: props.palette,
      }),
    ),
    Text(scope, {
      text: props.title,
      fontSize: fixed(TYPOGRAPHY.label),
      fontWeight: fixed(400),
      lineHeight: fixed(TYPOGRAPHY.label * TYPOGRAPHY.lineHeightRatio),
      color: () => color4f(props.palette().ink),
      maxWidth: cardWidth,
      maxLines: fixed(2),
      style: () => ({
        flexShrink: 0,
        margin: { top: t.LengthPercentageAuto.length(8) },
        size: { width: t.Dimension.length(cardWidth()) },
      }),
    }),
  );
}
