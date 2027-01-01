/**
 * Collections & favorites folder grid sub-section for `Space`
 * (`collections` and `favorites` tabs).
 */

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
import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import { A11yRole, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Card,
  Column,
  CoverOverlayBadge,
  EmptyState,
  Grid,
  Icon,
  Image,
  Row,
  Skeleton,
  Text,
} from '../../components';
import type { SpaceFolderItem } from '../../contracts/space';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';
import { clamp } from '../../utils/collections';

export interface SpaceFoldersSectionProps {
  readonly folders: Accessor<readonly SpaceFolderItem[]>;
  readonly isFavorites: Accessor<boolean>;
  readonly isSelf: Accessor<boolean>;
  readonly loading: Accessor<boolean>;
  readonly appending: Accessor<boolean>;
  readonly hasMore: Accessor<boolean>;
  readonly viewportWidth: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onOpenFolder: (index: number) => void;
}

const FOLDER_MIN_COL_WIDTH = 244;
const FOLDER_COL_GAP = 18;
const COVER_RATIO = 9 / 16;
const SKELETON_KEYS = [0, 1, 2, 3] as const;

export function computeFolderGridMetrics(viewportWidth: number, contentWidth: number) {
  const mobile = viewportWidth <= NARROW_BREAKPOINT;
  const safeContent = Math.max(1, contentWidth);
  if (mobile) {
    return {
      mobile: true,
      columns: 1,
      columnGap: 0,
      rowGap: 14,
      cardWidth: safeContent,
      coverWidth: viewportWidth <= 360 ? 104 : 120,
      coverHeight: Math.round((viewportWidth <= 360 ? 104 : 120) * COVER_RATIO),
    };
  }
  const rawCols = Math.floor(
    (safeContent + FOLDER_COL_GAP) / (FOLDER_MIN_COL_WIDTH + FOLDER_COL_GAP),
  );
  const columns = clamp(rawCols, 2, 4);
  const cardWidth = Math.max(1, (safeContent - FOLDER_COL_GAP * (columns - 1)) / columns);
  return {
    mobile: false,
    columns,
    columnGap: FOLDER_COL_GAP,
    rowGap: 20,
    cardWidth,
    coverWidth: cardWidth,
    coverHeight: Math.round(cardWidth * COVER_RATIO),
  };
}

function folderSubtitle(folder: SpaceFolderItem, favorites: boolean): string {
  if (favorites) {
    return `共 ${folder.count} 个视频`;
  }
  const desc = folder.description.trim();
  if (desc.length > 0) return desc;
  return folder.kind === 'season' ? '合集' : '视频列表';
}

function FolderCoverBox(
  scope: Scope,
  props: {
    readonly folder: Accessor<SpaceFolderItem>;
    readonly isFavorites: Accessor<boolean>;
    readonly coverWidth: Accessor<number>;
    readonly coverHeight: Accessor<number>;
    readonly palette: Accessor<ThemePalette>;
  },
): LimChild {
  const t = taffy();
  const radius = RADIUS.thumb;

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        display: t.Display.Flex,
        position: t.Position.Relative,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        flexShrink: 0,
        size: {
          width: t.Dimension.length(props.coverWidth()),
          height: t.Dimension.length(props.coverHeight()),
        },
      })),
      visual: () => ({
        shape: { kind: 'SelfRRect', radius },
        hit: HitMode.IgnoreSubtree,
        underlay: [
          { op: 'shape', paint: { color: color4f(props.palette().soft), antiAlias: true } },
        ],
      }),
    },
    Show({
      when: () => {
        const asset = props.folder().coverAsset.trim();
        return asset.length > 0 ? asset : null;
      },
      fallback: (iconScope) =>
        Icon(iconScope, {
          name: () => (props.isFavorites() ? 'favorites' : 'folder'),
          size: fixed(24),
          color: () => color4f(props.palette().tertiary),
        }),
      children: (imgScope, assetAcc) =>
        Image(imgScope, {
          assetKey: assetAcc,
          role: fixed('cover'),
          width: props.coverWidth,
          height: props.coverHeight,
          radius: fixed(radius),
          fit: fixed('cover'),
        }),
    }),
    Show({
      when: () => !props.isFavorites(),
      children: (badgeScope) =>
        CoverOverlayBadge(badgeScope, {
          text: () => `共 ${props.folder().count} 集`,
          position: { right: 6, bottom: 6 },
        }),
    }),
    Show({
      when: () => props.folder().isPrivate,
      children: (privScope) =>
        CoverOverlayBadge(privScope, {
          text: fixed('私密'),
          position: { left: 6, top: 6 },
        }),
    }),
  );
}

export function SpaceFoldersSection(scope: Scope, props: SpaceFoldersSectionProps): LimChild {
  const t = taffy();
  const metrics = computed(() =>
    computeFolderGridMetrics(props.viewportWidth(), props.contentWidth()),
  );
  const softColor = computed(() => color4f(props.palette().soft));

  const emptyMessage = computed(() => {
    const prefix = props.isSelf() ? '' : '该 UP 主';
    return `${prefix}${props.isFavorites() ? '暂无公开收藏夹' : '暂无合集或视频列表'}`;
  });

  const footerText = computed(() => {
    const len = props.folders().length;
    if (len === 0) return '';
    if (props.appending()) return '正在加载…';
    if (props.hasMore()) return '';
    return `共 ${len} 个${props.isFavorites() ? '公开收藏夹' : '合集'}`;
  });

  return Column(
    scope,
    {
      width: props.contentWidth,
      shrink: 0,
      gap: SPACING.lg,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: () => props.folders().length === 0 && props.loading(),
      children: (skelScope) =>
        Grid(
          skelScope,
          {
            columns: () => metrics().columns,
            columnGap: () => metrics().columnGap,
            rowGap: () => metrics().rowGap,
            width: props.contentWidth,
            style: fixed({ flexShrink: 0 }),
          },
          ...SKELETON_KEYS.map((_idx) =>
            Card(
              skelScope,
              {
                palette: props.palette,
                radius: RADIUS.card,
                outlined: true,
                padding: 12,
                style: fixed({
                  flexShrink: 0,
                  size: { width: t.Dimension.percent(1) },
                }),
              },
              Row(
                skelScope,
                {
                  width: '100%',
                  gap: 12,
                  align: 'center',
                  visual: fixed({ hit: HitMode.IgnoreSubtree }),
                },
                Skeleton(skelScope, {
                  width: fixed(112),
                  height: fixed(63),
                  radius: fixed(RADIUS.thumb),
                  color: softColor,
                }),
                Column(
                  skelScope,
                  { gap: 8, grow: 1, shrink: 1, minWidth: 0 },
                  Skeleton(skelScope, {
                    width: fixed(140),
                    height: fixed(14),
                    radius: fixed(6),
                    color: softColor,
                  }),
                  Skeleton(skelScope, {
                    width: fixed(92),
                    height: fixed(12),
                    radius: fixed(6),
                    color: softColor,
                  }),
                ),
              ),
            ),
          ),
        ),
    }),
    Show({
      when: () => props.folders().length === 0 && !props.loading(),
      children: (emptyScope) =>
        EmptyState(emptyScope, {
          icon: () => (props.isFavorites() ? 'favorites' : 'folder'),
          title: emptyMessage,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
    }),
    Show({
      when: () => props.folders().length > 0,
      children: (gridScope) =>
        Grid(
          gridScope,
          {
            columns: () => metrics().columns,
            columnGap: () => metrics().columnGap,
            rowGap: () => metrics().rowGap,
            width: props.contentWidth,
            style: fixed({ flexShrink: 0 }),
          },
          For({
            each: () => props.folders().map((item, index) => ({ item, index })),
            key: (entry) => `${entry.item.kind}:${entry.item.id}:${entry.index}`,
            children: (itemScope, entryAcc) => {
              const folderAcc = computed(() => entryAcc().item);
              const coverW = computed(() => metrics().coverWidth);
              const coverH = computed(() => metrics().coverHeight);
              const mobile = computed(() => metrics().mobile);

              return Card(
                itemScope,
                {
                  palette: props.palette,
                  radius: RADIUS.card,
                  outlined: true,
                  padding: () => (mobile() ? 12 : 12),
                  interactions: props.interactions,
                  pressInScroll: true,
                  a11y: () => ({
                    role: A11yRole.Button,
                    label: folderAcc().title || '合集',
                  }),
                  onClick: () => props.onOpenFolder(untrack(entryAcc).index),
                  style: computed<TaffyStyle>(() => ({
                    display: t.Display.Flex,
                    flexDirection: mobile() ? t.FlexDirection.Row : t.FlexDirection.Column,
                    alignItems: mobile() ? t.AlignItems.Center : t.AlignItems.Stretch,
                    flexShrink: 0,
                    gap: {
                      width: t.LengthPercentage.length(12),
                      height: t.LengthPercentage.length(10),
                    },
                    size: { width: t.Dimension.length(metrics().cardWidth) },
                    minSize: { height: t.Dimension.length(HIT_TARGET_MIN) },
                  })),
                },
                FolderCoverBox(itemScope, {
                  folder: folderAcc,
                  isFavorites: props.isFavorites,
                  coverWidth: () => (mobile() ? coverW() : Math.max(1, metrics().cardWidth - 24)),
                  coverHeight: () =>
                    mobile()
                      ? coverH()
                      : Math.round(Math.max(1, metrics().cardWidth - 24) * COVER_RATIO),
                  palette: props.palette,
                }),
                Column(
                  itemScope,
                  {
                    gap: 4,
                    grow: 1,
                    shrink: 1,
                    minWidth: 0,
                    visual: fixed({ hit: HitMode.IgnoreSubtree }),
                  },
                  Text(itemScope, {
                    text: () => folderAcc().title || (props.isFavorites() ? '默认收藏夹' : '合集'),
                    fontSize: fixed(TYPOGRAPHY.label),
                    fontWeight: fixed(600),
                    lineHeight: fixed(20),
                    maxLines: fixed(2),
                    ellipsis: fixed(true),
                    color: () => color4f(props.palette().ink),
                  }),
                  Text(itemScope, {
                    text: () => folderSubtitle(folderAcc(), props.isFavorites()),
                    fontSize: fixed(TYPOGRAPHY.micro),
                    fontWeight: fixed(400),
                    lineHeight: fixed(18),
                    maxLines: fixed(1),
                    ellipsis: fixed(true),
                    color: () => color4f(props.palette().muted),
                  }),
                ),
              );
            },
          }),
        ),
    }),
    Show({
      when: () => {
        const text = footerText();
        return text.length > 0 ? text : null;
      },
      children: (endScope, textAcc) =>
        Row(
          endScope,
          {
            width: props.contentWidth,
            align: 'center',
            justify: 'center',
            padding: { top: 8, bottom: 8 },
            shrink: 0,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Text(endScope, {
            text: textAcc,
            fontSize: fixed(TYPOGRAPHY.micro),
            fontWeight: fixed(400),
            color: () => color4f(props.palette().muted),
            align: fixed('center'),
            maxLines: fixed(1),
          }),
        ),
    }),
  );
}
