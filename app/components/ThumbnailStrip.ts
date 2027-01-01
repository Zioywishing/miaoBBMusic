/**
 * Pure UI thumbnail layout primitive (`ThumbnailStrip`) shared across comment
 * picture attachments (wrapping 84dp height strip, 2:3..16:9 aspect clamp) and
 * dynamic post galleries (1 / 2 / 4 / 3-column grid, 12dp radius).
 *
 * Strictly zero business/store/feature imports.
 */

import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import {
  For,
  LimNode,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { color4f, type ThemePalette } from '../theme/tokens';
import { resolveMaybeProp, type MaybeProp } from './Flex';
import { Image } from './Image';

export interface ThumbnailItem {
  readonly assetKey: string;
  readonly width: number;
  readonly height: number;
  readonly caption?: string | undefined;
}

export interface ThumbnailStripProps {
  readonly items: Accessor<readonly ThumbnailItem[]>;
  readonly mode: 'comment' | 'gallery';
  readonly maxWidth: MaybeProp<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly onSelect: (index: number) => void;
}

const GAP = 8;
const RADIUS = 12;
const COMMENT_H = 84;

function clampAspect(width: number, height: number): number {
  if (width > 0 && height > 0) {
    return Math.max(2 / 3, Math.min(16 / 9, width / height));
  }
  return 1;
}

export interface CommentThumbnailLayout {
  readonly rows: number;
  readonly height: number;
  readonly widths: readonly number[];
}

/**
 * Pure row-wrapping layout solver for comment thumbnail strips matching
 * `0.4.0 @ 6d8dfca:src/social_ui.rs::comment_pictures` (84 dp height, 2:3..16:9
 * aspect clamp, 8 dp gap, zero redundant width deduction).
 */
export function layoutCommentThumbnails(
  items: readonly Pick<ThumbnailItem, 'width' | 'height'>[],
  maxWidth: number,
): CommentThumbnailLayout {
  const availW = Math.max(84, maxWidth);
  if (items.length === 0) {
    return { rows: 0, height: 0, widths: [] };
  }
  const widths: number[] = [];
  let rows = 0;
  let rowX = 0;
  for (let i = 0; i < items.length; i++) {
    const item = items[i]!;
    const ratio = clampAspect(item.width, item.height);
    const w = Math.max(44, Math.min(availW, Math.round(COMMENT_H * ratio)));
    widths.push(w);
    if (rows === 0) {
      rows = 1;
      rowX = w;
    } else if (rowX + GAP + w > availW) {
      rows += 1;
      rowX = w;
    } else {
      rowX += GAP + w;
    }
  }
  const height = rows > 0 ? rows * COMMENT_H + (rows - 1) * GAP : 0;
  return { rows, height, widths };
}

interface SizedThumb {
  readonly key: string;
  readonly index: number;
  readonly assetKey: string;
  readonly width: number;
  readonly height: number;
  readonly caption: string;
}

export function ThumbnailStrip(scope: Scope, props: ThumbnailStripProps): LimChild {
  const t = taffy();

  const layout = computed(() => {
    const raw = props.items();
    const availW = Math.max(84, resolveMaybeProp(props.maxWidth) ?? 320);
    if (raw.length === 0) {
      return { cols: 1, items: [] as readonly SizedThumb[], wrap: true, containerW: availW };
    }
    if (props.mode === 'comment') {
      const solved = layoutCommentThumbnails(raw, availW);
      const sized: SizedThumb[] = raw.map((item, index) => ({
        key: `${index}:${item.assetKey}`,
        index,
        assetKey: item.assetKey,
        width: solved.widths[index] ?? COMMENT_H,
        height: COMMENT_H,
        caption: item.caption ?? '',
      }));
      return { cols: 0, items: sized, wrap: true, containerW: availW };
    }

    // Dynamic gallery mode: 1-image aspect fit, 2/4 -> 2 cols, else 3 cols.
    const count = raw.length;
    if (count === 1) {
      const first = raw[0]!;
      const maxW = Math.min(availW, 384);
      const maxH = 336;
      let cellW: number;
      let cellH: number;
      if (first.width > 0 && first.height > 0) {
        const ratio = clampAspect(first.width, first.height);
        cellW = Math.max(Math.min(120, maxW), Math.min(maxW, maxH * ratio));
        cellH = Math.min(maxH, cellW / ratio);
      } else {
        cellW = Math.min(maxW, 280);
        cellH = Math.min(maxH, cellW * 0.75);
      }
      return {
        cols: 1,
        wrap: false,
        containerW: cellW,
        items: [
          {
            key: `0:${first.assetKey}`,
            index: 0,
            assetKey: first.assetKey,
            width: Math.round(cellW),
            height: Math.round(cellH),
            caption: first.caption ?? '',
          },
        ],
      };
    }

    const cols = count === 2 || count === 4 ? 2 : 3;
    const maxW = cols === 2 ? 392 : 464;
    const gridW = Math.min(availW, maxW);
    const cell = Math.max(44, Math.floor((gridW - GAP * (cols - 1)) / cols));
    const sized: SizedThumb[] = raw.map((item, index) => ({
      key: `${index}:${item.assetKey}`,
      index,
      assetKey: item.assetKey,
      width: cell,
      height: cell,
      caption: item.caption ?? '',
    }));
    return {
      cols,
      wrap: false,
      containerW: cols * cell + GAP * (cols - 1),
      items: sized,
    };
  });

  const containerStyle = computed<TaffyStyle>(() => {
    const info = layout();
    if (info.wrap) {
      return {
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        flexWrap: t.FlexWrap.Wrap,
        gap: {
          width: t.LengthPercentage.length(GAP),
          height: t.LengthPercentage.length(GAP),
        },
        size: {
          width: t.Dimension.percent(1),
          height: t.Dimension.auto(),
        },
      };
    }
    return {
      display: t.Display.Grid,
      gridTemplateColumns: Array.from({ length: info.cols }, () => t.TrackSizing.fr(1)),
      gap: {
        width: t.LengthPercentage.length(GAP),
        height: t.LengthPercentage.length(GAP),
      },
      size: {
        width: t.Dimension.length(info.containerW),
        height: t.Dimension.auto(),
      },
    };
  });

  return LimNode(
    {
      style: containerStyle,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    For({
      each: () => layout().items,
      key: (item) => item.key,
      children: (itemScope, item) => {
        const interactive = useInteractive(itemScope, props.interactions, {
          onClick: () => {
            props.onSelect(item().index);
          },
          trackPress: false,
          trackHover: true,
          a11y: () => ({
            role: A11yRole.Button,
            label: item().caption || `查看第 ${item().index + 1} 张图片`,
          }),
        });
        return LimNode(
          {
            style: () => ({
              position: t.Position.Relative,
              flexShrink: 0,
              size: {
                width: t.Dimension.length(item().width),
                height: t.Dimension.length(item().height),
              },
            }),
            visual: () => {
              const p = props.palette();
              return {
                hit: HitMode.Auto,
                shape: { kind: 'SelfRRect', radius: RADIUS },
                ...(props.mode !== 'comment'
                  ? {
                      overlay: [
                        {
                          op: 'shape',
                          geometry: { kind: 'SelfRRect', radius: RADIUS, inset: 0.5 },
                          paint: {
                            color: color4f(p.line, 0.35),
                            style: 'stroke',
                            strokeWidth: 1,
                            antiAlias: true,
                          },
                        },
                      ],
                    }
                  : {}),
              };
            },
            attach: interactive.attach,
          },
          Image(itemScope, {
            assetKey: () => item().assetKey,
            role: fixed('thumbnail'),
            width: () => item().width,
            height: () => item().height,
            radius: fixed(RADIUS),
            fit: fixed('cover'),
            backdrop: () => color4f(props.palette().soft),
          }),
        );
      },
    }),
  );
}
