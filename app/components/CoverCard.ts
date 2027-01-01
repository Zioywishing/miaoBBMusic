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
  HitMode,
  taffy,
  type Color4f,
  type DrawOp,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import type { MediaCoverDecorSpec } from '../native/mediaImage';
import { createTactileScale } from '../native/motion';
import { SCALE } from '../theme/motion';
import { RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../theme/tokens';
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
const DEFAULT_PROGRESS_TRACK_COLOR = color4f('#ffffff', 0.34);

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
  const coverDecor = computed<MediaCoverDecorSpec>(() => {
    const p = props.palette();
    const borderColor = p.dark ? color4f('#ffffff', 20 / 255) : color4f('#0f172a', 20 / 255);
    const prog = progressRatio();
    return {
      ...(prog !== null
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

  const tactileScale = createTactileScale(scope, {
    width: cardWidth,
    height: coverHeight,
    pressed: () => !props.reduced() && interactive.pressed(),
    hovered: () => !props.reduced() && interactive.hovered(),
    reduced: props.reduced,
    pressScale: SCALE.press,
    hoverScale: SCALE.hover,
  });

  const coverContainerStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    position: t.Position.Relative,
    flexShrink: 0,
    size: {
      width: t.Dimension.length(cardWidth()),
      height: t.Dimension.length(coverHeight()),
    },
  }));

  const coverContainerVisual = fixed<VisualSpec>({
    hit: HitMode.IgnoreSubtree,
    transform: tactileScale.handle,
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
        backdrop: () => color4f(props.palette().soft),
        ...(props.mediaKey !== undefined ? { mediaKey: mediaKeyText } : {}),
        ...(props.mediaKey !== undefined || props.mediaTitle !== undefined
          ? { mediaTitle: mediaTitleText }
          : {}),
        ...(props.mediaInstanceKey !== undefined ? { mediaInstanceKey: mediaInstanceKeyText } : {}),
        coverDecor,
      }),
      Show({
        when: progressRatio,
        children: (_progressScope, ratio) => {
          const trackWidth = computed(() => Math.max(0, cardWidth() - 20));
          return LimNode({
            style: () => ({
              position: t.Position.Absolute,
              inset: {
                left: t.LengthPercentageAuto.length(10),
                bottom: t.LengthPercentageAuto.length(4),
              },
              size: {
                width: t.Dimension.length(trackWidth()),
                height: t.Dimension.length(2),
              },
            }),
            visual: (): VisualSpec => {
              const w = trackWidth();
              const clamped = Math.max(0, Math.min(1, ratio()));
              const fillW = w * clamped;
              const content: DrawOp[] = [];
              if (w > 0) {
                content.push({
                  op: 'shape',
                  geometry: {
                    kind: 'RRect',
                    rect: { x: 0, y: 0, width: w, height: 2 },
                    radius: 1,
                  },
                  paint: {
                    color: resolvedProgressTrackColor(),
                    antiAlias: true,
                  },
                });
                if (fillW > 0) {
                  content.push({
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: 0, y: 0, width: fillW, height: 2 },
                      radius: 1,
                    },
                    paint: {
                      color: color4f('#ffffff'),
                      antiAlias: true,
                    },
                  });
                }
              }
              return {
                hit: HitMode.IgnoreSubtree,
                content,
              };
            },
          });
        },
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
