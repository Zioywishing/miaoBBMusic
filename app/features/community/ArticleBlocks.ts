/**
 * Shared article/dynamic rich block renderer (`ArticleBlocks`) supporting all 7
 * `ArticleBlockProjection` kinds (`heading`, `quote`, `list`, `image`, `code`,
 * `divider`, `text`) for `Dynamic` and `Article` detail views.
 */

import { HitMode, taffy } from '@lim/ui-core';
import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Column,
  Divider,
  Image,
  RichText,
  Row,
  ScrollView,
  Text,
  type RichLinkTarget,
} from '../../components';
import type { ArticleBlockProjection } from '../../contracts/dynamic';
import { HIT_TARGET_MIN, RADIUS, color4f, type ThemePalette } from '../../theme/tokens';
import { resolveAccentInk } from './DynamicPostCard';

export interface ArticleBlocksProps {
  readonly blocks: Accessor<readonly ArticleBlockProjection[]>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly onOpenImage: (galleryIndex: number) => void;
  readonly onOpenRichLink: (blockIndex: number, urlIndex: number) => void;
  readonly onOpenAuthor: (mid: string) => void;
  readonly onOpenVideoLink: (videoId: string) => void;
}

const IMAGE_MAX_HEIGHT = 480;
const IMAGE_DEFAULT_RATIO = 9 / 16;

interface IndexedBlock {
  readonly key: string;
  readonly index: number;
  readonly block: ArticleBlockProjection;
}

function computeArticleImageBox(
  availWidth: number,
  rawWidth: number,
  rawHeight: number,
): { readonly width: number; readonly height: number } {
  const maxW = Math.max(HIT_TARGET_MIN, availWidth);
  const ratio =
    rawWidth > 0 && rawHeight > 0
      ? Math.max(0.35, Math.min(1.8, rawHeight / rawWidth))
      : IMAGE_DEFAULT_RATIO;
  const rawH = Math.min(maxW * ratio, IMAGE_MAX_HEIGHT);
  const width = Math.max(HIT_TARGET_MIN, Math.min(maxW, Math.round(rawH / ratio)));
  const height = Math.max(HIT_TARGET_MIN, Math.round(rawH));
  return { width, height };
}

function renderQuoteBlock(
  scope: Scope,
  text: Accessor<string>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();
  return LimNode(
    {
      style: fixed({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Stretch,
        gap: { width: t.LengthPercentage.length(12), height: t.LengthPercentage.length(0) },
        padding: {
          top: t.LengthPercentage.length(10),
          bottom: t.LengthPercentage.length(10),
          left: t.LengthPercentage.length(12),
          right: t.LengthPercentage.length(14),
        },
        size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
        minSize: { width: t.Dimension.length(0) },
      }),
      visual: () => ({
        shape: { kind: 'SelfRRect', radius: 10 },
        hit: HitMode.PassThroughSelf,
        underlay: [
          {
            op: 'shape',
            paint: { color: color4f(palette().soft), antiAlias: true },
          },
        ],
      }),
    },
    LimNode({
      style: fixed({
        flexShrink: 0,
        size: { width: t.Dimension.length(3), height: t.Dimension.auto() },
        minSize: { height: t.Dimension.length(16) },
      }),
      visual: () => ({
        shape: { kind: 'SelfRRect', radius: 1.5 },
        hit: HitMode.IgnoreSubtree,
        content: [
          {
            op: 'shape',
            paint: { color: color4f(palette().strong), antiAlias: true },
          },
        ],
      }),
    }),
    Text(scope, {
      text,
      fontSize: fixed(14),
      lineHeight: fixed(14 * 1.65),
      color: () => color4f(palette().secondary),
      style: fixed({ flexGrow: 1, flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
    }),
  );
}

function renderListBlock(
  scope: Scope,
  ordered: Accessor<boolean>,
  items: Accessor<readonly string[]>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();
  const rows = computed(() =>
    items().map((text, idx) => ({
      key: `${idx}:${text.slice(0, 16)}`,
      idx,
      text,
    })),
  );
  return Column(
    scope,
    {
      width: '100%',
      minWidth: 0,
      gap: 7,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    For({
      each: rows,
      key: (row) => row.key,
      children: (rowScope, row) =>
        Row(
          rowScope,
          {
            width: '100%',
            minWidth: 0,
            align: 'start',
            gap: 8,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Text(rowScope, {
            text: () => (ordered() ? `${row().idx + 1}.` : '•'),
            fontSize: fixed(14.5),
            lineHeight: fixed(14.5 * 1.65),
            color: () => color4f(palette().muted),
            align: fixed('right'),
            style: fixed({
              flexShrink: 0,
              minSize: { width: t.Dimension.length(20) },
            }),
          }),
          Text(rowScope, {
            text: () => row().text,
            fontSize: fixed(14.5),
            lineHeight: fixed(14.5 * 1.68),
            color: () => color4f(palette().ink),
            style: fixed({
              flexGrow: 1,
              flexShrink: 1,
              minSize: { width: t.Dimension.length(0) },
            }),
          }),
        ),
    }),
  );
}

function renderImageBlock(
  scope: Scope,
  block: Accessor<Extract<ArticleBlockProjection, { readonly kind: 'image' }>>,
  props: ArticleBlocksProps,
): LimChild {
  const t = taffy();

  const box = computed(() => {
    const b = block();
    return computeArticleImageBox(props.contentWidth(), b.width, b.height);
  });

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      props.onOpenImage(untrack(block).galleryIndex);
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: block().caption.trim() || `查看第 ${block().galleryIndex + 1} 张配图`,
    }),
  });

  return Column(
    scope,
    {
      width: '100%',
      align: 'center',
      gap: 6,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    LimNode(
      {
        style: () => {
          const dim = box();
          return {
            position: t.Position.Relative,
            flexShrink: 0,
            size: {
              width: t.Dimension.length(dim.width),
              height: t.Dimension.length(dim.height),
            },
            minSize: {
              width: t.Dimension.length(HIT_TARGET_MIN),
              height: t.Dimension.length(HIT_TARGET_MIN),
            },
          };
        },
        visual: () => {
          const p = props.palette();
          return {
            shape: { kind: 'SelfRRect', radius: RADIUS.thumb },
            hit: HitMode.Auto,
            overlay: [
              {
                op: 'shape',
                geometry: { kind: 'SelfRRect', radius: RADIUS.thumb, inset: 0.5 },
                paint: {
                  style: 'Stroke',
                  strokeWidth: 1,
                  color: color4f(p.line, 0.35),
                  antiAlias: true,
                },
              },
            ],
            ...(interactive.pressed() ? { layer: { opacity: 0.9 } } : {}),
          };
        },
        attach: interactive.attach,
      },
      Image(scope, {
        assetKey: () => block().assetKey,
        role: fixed('photo'),
        width: () => box().width,
        height: () => box().height,
        radius: fixed(RADIUS.thumb),
        fit: fixed('cover'),
        backdrop: () => color4f(props.palette().soft),
      }),
    ),
    Show({
      when: () => {
        const cap = block().caption.trim();
        return cap.length > 0 ? cap : null;
      },
      children: (capScope, capText) =>
        Text(capScope, {
          text: capText,
          fontSize: fixed(12),
          lineHeight: fixed(12 * 1.45),
          color: () => color4f(props.palette().muted),
          align: fixed('center'),
        }),
    }),
  );
}

function renderCodeBlock(
  scope: Scope,
  content: Accessor<string>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();
  return LimNode(
    {
      style: fixed({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Column,
        padding: {
          top: t.LengthPercentage.length(13),
          bottom: t.LengthPercentage.length(13),
          left: t.LengthPercentage.length(15),
          right: t.LengthPercentage.length(15),
        },
        size: { width: t.Dimension.percent(1), height: t.Dimension.auto() },
        minSize: { width: t.Dimension.length(0) },
      }),
      visual: () => {
        const p = palette();
        return {
          shape: { kind: 'SelfRRect', radius: 10 },
          hit: HitMode.PassThroughSelf,
          underlay: [
            {
              op: 'shape',
              paint: { color: color4f(p.soft), antiAlias: true },
            },
            {
              op: 'shape',
              geometry: { kind: 'SelfRRect', radius: 10, inset: 0.5 },
              paint: {
                style: 'Stroke',
                strokeWidth: 1,
                color: color4f(p.line),
                antiAlias: true,
              },
            },
          ],
        };
      },
    },
    ScrollView(
      scope,
      {
        axes: 'horizontal',
        width: fixed('100%'),
      },
      Text(scope, {
        text: content,
        fontFamily: fixed('monospace'),
        fontSize: fixed(12.8),
        lineHeight: fixed(12.8 * 1.55),
        color: () => color4f(palette().ink),
        style: fixed({ flexShrink: 0 }),
      }),
    ),
  );
}

export function ArticleBlocks(scope: Scope, props: ArticleBlocksProps): LimChild {
  const t = taffy();

  const indexedBlocks = computed<readonly IndexedBlock[]>(() =>
    props.blocks().map((block, index) => ({
      key: `${index}:${block.kind}`,
      index,
      block,
    })),
  );

  return Column(
    scope,
    {
      width: '100%',
      minWidth: 0,
      gap: 12,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    For({
      each: indexedBlocks,
      key: (entry) => entry.key,
      children: (blockScope, entry) => {
        const kind = untrack(entry).block.kind;
        switch (kind) {
          case 'heading':
            return Text(blockScope, {
              text: () => {
                const b = entry().block;
                return b.kind === 'heading' ? b.text : '';
              },
              fontSize: fixed(16),
              fontWeight: fixed(600),
              lineHeight: fixed(16 * 1.45),
              color: () => color4f(props.palette().ink),
              a11yRole: fixed(A11yRole.Heading),
              a11yLevel: fixed(2),
              style: () => ({
                margin: { top: t.LengthPercentageAuto.length(entry().index > 0 ? 4 : 0) },
              }),
            });

          case 'quote':
            return renderQuoteBlock(
              blockScope,
              () => {
                const b = entry().block;
                return b.kind === 'quote' ? b.text : '';
              },
              props.palette,
            );

          case 'list':
            return renderListBlock(
              blockScope,
              () => {
                const b = entry().block;
                return b.kind === 'list' ? b.ordered : false;
              },
              () => {
                const b = entry().block;
                return b.kind === 'list' ? b.items : [];
              },
              props.palette,
            );

          case 'image':
            return renderImageBlock(
              blockScope,
              computed(() => {
                const b = entry().block;
                if (b.kind === 'image') return b;
                return {
                  kind: 'image',
                  assetKey: '',
                  width: 0,
                  height: 0,
                  caption: '',
                  galleryIndex: 0,
                };
              }),
              props,
            );

          case 'code':
            return renderCodeBlock(
              blockScope,
              () => {
                const b = entry().block;
                return b.kind === 'code' ? b.content : '';
              },
              props.palette,
            );

          case 'divider':
            return Divider(blockScope, {
              palette: props.palette,
              verticalMargin: fixed(8),
            });

          case 'text': {
            const handleLink = (target: RichLinkTarget): void => {
              switch (target.kind) {
                case 'mention':
                  props.onOpenAuthor(target.mid);
                  break;
                case 'video':
                  props.onOpenVideoLink(target.videoId);
                  break;
                case 'url':
                  props.onOpenRichLink(untrack(entry).index, target.urlIndex);
                  break;
              }
            };
            return RichText(blockScope, {
              text: () => {
                const b = entry().block;
                return b.kind === 'text' ? b.text : '';
              },
              emotes: () => {
                const b = entry().block;
                return b.kind === 'text'
                  ? b.emotes.filter((e) => e.isText !== true && e.assetKey.trim().length > 0)
                  : [];
              },
              mentions: () => {
                const b = entry().block;
                return b.kind === 'text' ? b.mentions : {};
              },
              fontSize: fixed(15),
              lineHeight: fixed(15 * 1.65),
              color: () => color4f(props.palette().ink),
              linkColor: () => resolveAccentInk(props.palette()),
              videoColor: () => resolveAccentInk(props.palette()),
              interactions: props.interactions,
              onLinkClick: handleLink,
            });
          }
        }
      },
    }),
  );
}
