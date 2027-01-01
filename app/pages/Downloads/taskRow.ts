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
  type DrawOp,
  type NodeShape,
  type SlotHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Card,
  Column,
  CoverOverlayBadge,
  Divider,
  Icon,
  IconActionButton,
  Image,
  PillButton,
  ProgressBar,
  Row,
  Skeleton,
  Text,
} from '../../components';
import {
  isDownloadItemCompleted,
  isDownloadItemFailed,
  isDownloadItemPaused,
  isDownloadItemTrackable,
  type DownloadItemView,
  type DownloadsPageStore,
} from '../../stores/downloads';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';

export const DOWNLOADS_CARD_RADIUS = 16;
export const DOWNLOADS_MOBILE_BREAKPOINT = 600;
export const DOWNLOADS_SMALL_BREAKPOINT = 420;
export const DOWNLOADS_TINY_BREAKPOINT = 380;

const SKELETON_ROW_KEYS = [0, 1, 2, 3] as const;
const VIDEO_ASPECT_RATIO = 9 / 16;
const PLAY_BADGE_BG_HEX = '#0e0f12';
const PLAY_BADGE_ALPHA_IDLE = 128 / 255;
const PLAY_BADGE_ALPHA_HOVER = 184 / 255;

export interface TaskRowContext {
  readonly width: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly store: DownloadsPageStore;
  readonly interactions: InteractionRegistry;
  readonly contentFadeActive: Accessor<boolean>;
  readonly contentFadeHandle: SlotHandle<'scalar'>;
}

export function computeDownloadControlHeight(width: number, coarse: boolean): number {
  return coarse || width <= DOWNLOADS_MOBILE_BREAKPOINT ? 44 : 36;
}

export function computeDownloadItemHeight(
  width: number,
  coarse: boolean,
  item?: Pick<DownloadItemView, 'status'>,
): number {
  const small = width <= DOWNLOADS_SMALL_BREAKPOINT;
  const mobile = width <= DOWNLOADS_MOBILE_BREAKPOINT;
  const ctl = computeDownloadControlHeight(width, coarse);
  const py = small ? 14 : mobile ? 13 : 14;
  const failed = item !== undefined && isDownloadItemFailed(item);
  const trackable = item !== undefined && isDownloadItemTrackable(item);
  if (small) {
    const firstBand = 44;
    const statusBand = failed ? 36 : trackable ? 30 : 20;
    const secondBand = Math.max(ctl, statusBand);
    return py * 2 + firstBand + 8 + secondBand;
  }
  const thumbH = 104 * VIDEO_ASPECT_RATIO;
  const copyH = 42 + 4 + (failed ? 36 : trackable ? 28 : 18);
  const bodyH = Math.max(thumbH, copyH, ctl);
  return Math.ceil(py * 2 + bodyH);
}

interface BatchCheckboxProps {
  readonly label: Accessor<string>;
  readonly selected: Accessor<boolean>;
  readonly size: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly onToggle: () => void;
}

function BatchCheckboxButton(scope: Scope, props: BatchCheckboxProps): LimChild {
  const t = taffy();
  const circleSize = 22;

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => props.onToggle(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.label(),
      selected: props.selected(),
      toggled: props.selected(),
    }),
  });

  const outerStyle = computed<TaffyStyle>(() => {
    const sz = props.size();
    return {
      display: t.Display.Flex,
      flexDirection: t.FlexDirection.Row,
      alignItems: t.AlignItems.Center,
      justifyContent: t.JustifyContent.Center,
      flexShrink: 0,
      size: {
        width: t.Dimension.length(sz),
        height: t.Dimension.length(sz),
      },
    };
  });

  const boxVisual = (): VisualSpec => {
    const p = props.palette();
    const checked = props.selected();
    const r = circleSize * 0.5;
    const underlay: DrawOp[] = checked
      ? [{ op: 'shape', paint: { color: color4f(p.cta), antiAlias: true } }]
      : [
          {
            op: 'shape',
            geometry: { kind: 'SelfRRect', radius: r, inset: 0.75 },
            paint: {
              style: 'Stroke',
              strokeWidth: 1.5,
              color: color4f(p.strong),
              antiAlias: true,
            },
          },
        ];
    return {
      shape: { kind: 'SelfRRect', radius: r },
      hit: HitMode.IgnoreSubtree,
      underlay,
    };
  };

  return LimNode(
    {
      style: outerStyle,
      visual: () => ({
        hit: HitMode.Auto,
        ...(interactive.pressed() ? { layer: { opacity: 0.72 } } : {}),
      }),
      attach: interactive.attach,
    },
    LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          size: {
            width: t.Dimension.length(circleSize),
            height: t.Dimension.length(circleSize),
          },
        }),
        visual: boxVisual,
      },
      Show({
        when: props.selected,
        children: (iconScope) =>
          Icon(iconScope, {
            name: fixed('check'),
            size: fixed(13),
            color: () => color4f(props.palette().onCta),
          }),
      }),
    ),
  );
}

export function renderDownloadRow(
  itemScope: Scope,
  item: Accessor<DownloadItemView>,
  index: Accessor<number>,
  ctx: TaskRowContext,
): LimChild {
  const t = taffy();
  const isMobile = computed(() => ctx.width() <= DOWNLOADS_MOBILE_BREAKPOINT);
  const isSmall = computed(() => ctx.width() <= DOWNLOADS_SMALL_BREAKPOINT);
  const ctlHeight = computed(() => computeDownloadControlHeight(ctx.width(), ctx.store.coarse()));

  const completed = computed(() => isDownloadItemCompleted(item()));
  const failed = computed(() => isDownloadItemFailed(item()));
  const paused = computed(() => isDownloadItemPaused(item()));
  const trackable = computed(() => isDownloadItemTrackable(item()));
  const selected = computed(() => ctx.store.isSelected(item().id));

  const rowHeight = computed(() =>
    computeDownloadItemHeight(ctx.width(), ctx.store.coarse(), item()),
  );
  const padX = computed(() => (isMobile() ? 14 : 16));
  const padY = computed(() => (isSmall() ? 14 : isMobile() ? 13 : 14));
  const thumbW = computed(() => (isSmall() ? 72 : 104));
  const thumbH = computed(() => thumbW() * VIDEO_ASPECT_RATIO);
  const thumbRadius = computed(() => (isSmall() ? 8 : 10));
  const actionGap = computed(() => (isSmall() ? 3 : 4));

  const estimatedActionsWidth = computed(() => {
    if (ctx.store.batchMode()) return 0;
    const hitW = Math.max(HIT_TARGET_MIN, ctlHeight());
    const g = actionGap();
    if (completed()) return hitW;
    if (failed()) return hitW + g + 78;
    return hitW * 2 + g;
  });

  const copyMaxWidth = computed(() => {
    const inner = Math.max(80, ctx.contentWidth() - padX() * 2);
    const batchW = ctx.store.batchMode() ? ctlHeight() + 10 : 0;
    if (isSmall()) {
      return Math.max(60, inner - batchW - thumbW() - 10);
    }
    const actW = estimatedActionsWidth();
    return Math.max(60, inner - batchW - thumbW() - 14 - actW - (actW > 0 ? 12 : 0));
  });

  const statusMaxWidth = computed(() => {
    if (!isSmall()) return copyMaxWidth();
    const inner = Math.max(80, ctx.contentWidth() - padX() * 2);
    const actW = estimatedActionsWidth();
    return Math.max(60, inner - actW - (actW > 0 ? 10 : 0));
  });

  const bodyInteractive = useInteractive(itemScope, ctx.interactions, {
    onClick: () => ctx.store.openItem(item()),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const cur = item();
      const inBatch = ctx.store.batchMode();
      const isSel = selected();
      return {
        role: A11yRole.Button,
        label: cur.title,
        description: cur.metaText,
        ...(inBatch ? { selected: isSel, toggled: isSel } : {}),
      };
    },
  });

  const isCompletedHovered = computed(
    () => completed() && !ctx.store.batchMode() && !ctx.reduced() && bodyInteractive.hovered(),
  );

  const rowStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    position: t.Position.Relative,
    flexDirection: t.FlexDirection.Column,
    justifyContent: t.JustifyContent.Center,
    flexShrink: 0,
    size: {
      width: t.Dimension.length(ctx.contentWidth()),
      height: t.Dimension.length(rowHeight()),
    },
    padding: {
      left: t.LengthPercentage.length(padX()),
      right: t.LengthPercentage.length(padX()),
      top: t.LengthPercentage.length(padY()),
      bottom: t.LengthPercentage.length(padY()),
    },
  }));

  const rowVisual = (): VisualSpec => {
    const p = ctx.palette();
    const w = ctx.contentWidth();
    const h = rowHeight();
    const idx = index();
    const total = ctx.store.visibleItems().length;
    const isFirst = idx === 0;
    const isLast = idx + 1 >= total;
    const r = DOWNLOADS_CARD_RADIUS;

    const shape: NodeShape =
      isFirst && isLast
        ? { kind: 'SelfRRect', radius: r }
        : isFirst
          ? {
              kind: 'RRect',
              rect: { x: 0, y: 0, width: w, height: h },
              radii: [r, r, r, r, 0, 0, 0, 0],
            }
          : isLast
            ? {
                kind: 'RRect',
                rect: { x: 0, y: 0, width: w, height: h },
                radii: [0, 0, 0, 0, r, r, r, r],
              }
            : { kind: 'SelfBox' };

    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
    ];

    const lineColor = color4f(p.line);
    if (isFirst && isLast && w > 1 && h > 1) {
      underlay.push({
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius: r, inset: 0.5 },
        paint: { style: 'Stroke', strokeWidth: 1, color: lineColor, antiAlias: true },
      });
    } else {
      underlay.push(
        {
          op: 'shape',
          geometry: { kind: 'Rect', rect: { x: 0, y: 0, width: 1, height: h } },
          paint: { color: lineColor },
        },
        {
          op: 'shape',
          geometry: { kind: 'Rect', rect: { x: Math.max(0, w - 1), y: 0, width: 1, height: h } },
          paint: { color: lineColor },
        },
      );
      if (isFirst) {
        underlay.push({
          op: 'shape',
          geometry: {
            kind: 'Rect',
            rect: { x: r, y: 0, width: Math.max(0, w - r * 2), height: 1 },
          },
          paint: { color: lineColor },
        });
      }
      if (isLast) {
        underlay.push({
          op: 'shape',
          geometry: {
            kind: 'Rect',
            rect: { x: r, y: Math.max(0, h - 1), width: Math.max(0, w - r * 2), height: 1 },
          },
          paint: { color: lineColor },
        });
      }
    }

    if (isCompletedHovered() && w > 12 && h > 8) {
      underlay.push({
        op: 'shape',
        geometry: {
          kind: 'RRect',
          rect: { x: 6, y: 4, width: w - 12, height: h - 8 },
          radius: 12,
        },
        paint: { color: color4f(p.hover), antiAlias: true },
      });
    }

    return {
      shape,
      hit: HitMode.PassThroughSelf,
      underlay,
      ...(ctx.contentFadeActive() ? { layer: { opacity: ctx.contentFadeHandle } } : {}),
    };
  };

  const buildThumbnail = (thumbScope: Scope): LimChild =>
    LimNode(
      {
        style: () => ({
          display: t.Display.Flex,
          position: t.Position.Relative,
          flexShrink: 0,
          size: {
            width: t.Dimension.length(thumbW()),
            height: t.Dimension.length(thumbH()),
          },
        }),
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Image(thumbScope, {
        assetKey: () => item().coverAsset,
        role: fixed('thumbnail'),
        width: thumbW,
        height: thumbH,
        radius: thumbRadius,
        fit: fixed('cover'),
        backdrop: () => color4f(ctx.palette().soft),
      }),
      Show({
        when: () => item().mode === 'audio',
        children: (audioBadgeScope) =>
          CoverOverlayBadge(audioBadgeScope, {
            text: fixed('音频'),
            tone: fixed('dark'),
            fontSize: fixed(10),
            radius: fixed(5),
            paddingX: fixed(5),
            paddingY: fixed(1),
            position: { right: 4, bottom: 4 },
            palette: ctx.palette,
          }),
      }),
      Show({
        when: completed,
        children: (badgeScope) => {
          const badgeSize = computed(() => (isCompletedHovered() ? 26 : 22));
          return LimNode(
            {
              style: () => {
                const sz = badgeSize();
                return {
                  display: t.Display.Flex,
                  position: t.Position.Absolute,
                  alignItems: t.AlignItems.Center,
                  justifyContent: t.JustifyContent.Center,
                  inset: {
                    left: t.LengthPercentageAuto.length((thumbW() - sz) * 0.5),
                    top: t.LengthPercentageAuto.length((thumbH() - sz) * 0.5),
                  },
                  size: {
                    width: t.Dimension.length(sz),
                    height: t.Dimension.length(sz),
                  },
                };
              },
              visual: (): VisualSpec => {
                const sz = badgeSize();
                const alpha = isCompletedHovered() ? PLAY_BADGE_ALPHA_HOVER : PLAY_BADGE_ALPHA_IDLE;
                return {
                  shape: { kind: 'SelfRRect', radius: sz * 0.5 },
                  hit: HitMode.IgnoreSubtree,
                  underlay: [
                    {
                      op: 'shape',
                      paint: { color: color4f(PLAY_BADGE_BG_HEX, alpha), antiAlias: true },
                    },
                  ],
                };
              },
            },
            Icon(badgeScope, {
              name: fixed('play'),
              size: fixed(12),
              color: fixed(color4f('#ffffff')),
            }),
          );
        },
      }),
    );

  const buildTitleText = (textScope: Scope): LimChild =>
    Text(textScope, {
      text: () => item().title,
      fontSize: fixed(TYPOGRAPHY.label),
      fontWeight: fixed(500),
      lineHeight: fixed(20),
      color: () => color4f(ctx.palette().ink),
      maxLines: fixed(2),
      maxWidth: copyMaxWidth,
      ellipsis: fixed(true),
    });

  const buildStatusBlock = (statusScope: Scope): LimChild =>
    Column(
      statusScope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        gap: 6,
        justify: 'center',
      },
      Text(statusScope, {
        text: () => item().metaText,
        fontSize: fixed(TYPOGRAPHY.micro),
        fontWeight: fixed(400),
        lineHeight: fixed(17),
        color: () => color4f(failed() ? ctx.palette().danger : ctx.palette().muted),
        maxLines: () => (failed() ? 2 : 1),
        maxWidth: statusMaxWidth,
        ellipsis: fixed(true),
      }),
      Show({
        when: trackable,
        children: (barScope) =>
          ProgressBar(barScope, {
            progress: () => item().progress,
            height: fixed(3),
            radius: fixed(1.5),
            fillColor: () => color4f(ctx.palette().cta),
            palette: ctx.palette,
            width: statusMaxWidth,
          }),
      }),
    );

  const buildRightActions = (): LimChild =>
    Show({
      when: () => !ctx.store.batchMode(),
      children: (visibleActScope) =>
        Row(
          visibleActScope,
          {
            align: 'center',
            gap: actionGap,
            shrink: 0,
          },
          Show({
            when: completed,
            fallback: (incompleteScope) => [
              Show({
                when: failed,
                fallback: (activeCtrlScope) =>
                  IconActionButton(activeCtrlScope, {
                    icon: () => (paused() ? 'play' : 'pause'),
                    label: () => `${paused() ? '继续' : '暂停'} ${item().title}`,
                    size: fixed(HIT_TARGET_MIN),
                    visualSize: ctlHeight,
                    iconSize: fixed(16),
                    tone: fixed('ghost'),
                    palette: ctx.palette,
                    interactions: ctx.interactions,
                    reduced: ctx.reduced,
                    pressInScroll: true,
                    onClick: () => {
                      const cur = item();
                      if (isDownloadItemPaused(cur)) {
                        ctx.store.resumeItem(cur.id);
                      } else {
                        ctx.store.pauseItem(cur.id);
                      }
                    },
                  }),
                children: (retryScope) =>
                  PillButton(retryScope, {
                    label: fixed('重试'),
                    leadingIcon: fixed('retry'),
                    variant: fixed('soft'),
                    height: ctlHeight,
                    paddingX: fixed(12),
                    fontSize: fixed(TYPOGRAPHY.micro),
                    fontWeight: fixed(500),
                    a11yLabel: () => `重试 ${item().title}`,
                    palette: ctx.palette,
                    interactions: ctx.interactions,
                    reduced: ctx.reduced,
                    pressInScroll: true,
                    onClick: () => ctx.store.resumeItem(item().id),
                  }),
              }),
              IconActionButton(incompleteScope, {
                icon: fixed('close'),
                label: () => `${item().removeKind === 'remove' ? '删除' : '取消'} ${item().title}`,
                size: fixed(HIT_TARGET_MIN),
                visualSize: ctlHeight,
                iconSize: fixed(16),
                tone: fixed('ghost'),
                palette: ctx.palette,
                interactions: ctx.interactions,
                reduced: ctx.reduced,
                pressInScroll: true,
                onClick: () => ctx.store.removeOrCancelItem(item()),
              }),
            ],
            children: (doneActScope) =>
              IconActionButton(doneActScope, {
                icon: fixed('trash'),
                label: () => `删除 ${item().title}`,
                size: fixed(HIT_TARGET_MIN),
                visualSize: ctlHeight,
                iconSize: fixed(16),
                tone: fixed('ghost'),
                palette: ctx.palette,
                interactions: ctx.interactions,
                reduced: ctx.reduced,
                pressInScroll: true,
                onClick: () => ctx.store.removeOrCancelItem(item()),
              }),
          }),
        ),
    });

  const buildBatchCheckbox = (): LimChild =>
    Show({
      when: ctx.store.batchMode,
      children: (cbScope) =>
        BatchCheckboxButton(cbScope, {
          label: () => `选择 ${item().title}`,
          selected,
          size: ctlHeight,
          palette: ctx.palette,
          interactions: ctx.interactions,
          onToggle: () => ctx.store.toggleSelect(item().id),
        }),
    });

  const bodyVisual = (): VisualSpec => ({
    hit: HitMode.Auto,
    ...(bodyInteractive.pressed() ? { layer: { opacity: 0.78 } } : {}),
  });

  const normalLayout = (normalScope: Scope): LimChild =>
    Row(
      normalScope,
      {
        width: '100%',
        align: 'center',
        gap: 12,
        shrink: 0,
      },
      buildBatchCheckbox(),
      Row(
        normalScope,
        {
          grow: 1,
          shrink: 1,
          minWidth: 0,
          align: 'center',
          gap: 14,
          visual: bodyVisual,
          attach: bodyInteractive.attach,
        },
        buildThumbnail(normalScope),
        Column(
          normalScope,
          {
            grow: 1,
            shrink: 1,
            minWidth: 0,
            gap: 4,
            justify: 'center',
          },
          buildTitleText(normalScope),
          buildStatusBlock(normalScope),
        ),
      ),
      buildRightActions(),
    );

  const smallLayout = (smallScope: Scope): LimChild =>
    Column(
      smallScope,
      {
        width: '100%',
        gap: 8,
        shrink: 0,
      },
      Row(
        smallScope,
        {
          width: '100%',
          height: 44,
          align: 'center',
          gap: 10,
          shrink: 0,
        },
        buildBatchCheckbox(),
        Row(
          smallScope,
          {
            grow: 1,
            shrink: 1,
            minWidth: 0,
            align: 'center',
            gap: 10,
            visual: bodyVisual,
            attach: bodyInteractive.attach,
          },
          buildThumbnail(smallScope),
          Column(
            smallScope,
            {
              grow: 1,
              shrink: 1,
              minWidth: 0,
              justify: 'center',
            },
            buildTitleText(smallScope),
          ),
        ),
      ),
      Row(
        smallScope,
        {
          width: '100%',
          align: 'center',
          justify: 'between',
          gap: 10,
          shrink: 0,
        },
        buildStatusBlock(smallScope),
        buildRightActions(),
      ),
    );

  return LimNode(
    {
      style: rowStyle,
      visual: rowVisual,
    },
    Show({
      when: () => index() > 0,
      children: (divScope) =>
        Divider(divScope, { palette: ctx.palette, position: 'absoluteTop', inset: fixed(16) }),
    }),
    Show({
      when: isSmall,
      fallback: normalLayout,
      children: smallLayout,
    }),
  );
}

export function buildSkeletonCard(
  footerScope: Scope,
  props: {
    readonly width: Accessor<number>;
    readonly contentWidth: Accessor<number>;
    readonly palette: Accessor<ThemePalette>;
    readonly coarse: Accessor<boolean>;
  },
): LimChild {
  const t = taffy();
  const isMobile = computed(() => props.width() <= DOWNLOADS_MOBILE_BREAKPOINT);
  const isSmall = computed(() => props.width() <= DOWNLOADS_SMALL_BREAKPOINT);
  const ctlHeight = computed(() => computeDownloadControlHeight(props.width(), props.coarse()));
  const skeletonRowHeight = computed(() =>
    computeDownloadItemHeight(props.width(), props.coarse()),
  );
  const totalHeight = computed(() => skeletonRowHeight() * SKELETON_ROW_KEYS.length);
  const padX = computed(() => (isMobile() ? 14 : 16));
  const padY = computed(() => (isSmall() ? 14 : isMobile() ? 13 : 14));
  const thumbW = computed(() => (isSmall() ? 72 : 104));
  const thumbH = computed(() => thumbW() * VIDEO_ASPECT_RATIO);
  const thumbR = computed(() => (isSmall() ? 8 : 10));
  const copyW = computed(() => {
    const inner = Math.max(80, props.contentWidth() - padX() * 2);
    if (isSmall()) return Math.max(40, inner - thumbW() - 10);
    return Math.max(40, inner - thumbW() - 14 - Math.max(HIT_TARGET_MIN, ctlHeight()) - 12);
  });

  return Card(
    footerScope,
    {
      palette: props.palette,
      width: props.contentWidth,
      height: totalHeight,
      radius: DOWNLOADS_CARD_RADIUS,
      outlined: true,
      style: fixed({ flexShrink: 0 }),
    },
    ...SKELETON_ROW_KEYS.map((rowIdx) =>
      LimNode(
        {
          style: () => ({
            display: t.Display.Flex,
            position: t.Position.Relative,
            flexDirection: t.FlexDirection.Column,
            justifyContent: t.JustifyContent.Center,
            flexShrink: 0,
            size: {
              width: t.Dimension.length(props.contentWidth()),
              height: t.Dimension.length(skeletonRowHeight()),
            },
            padding: {
              left: t.LengthPercentage.length(padX()),
              right: t.LengthPercentage.length(padX()),
              top: t.LengthPercentage.length(padY()),
              bottom: t.LengthPercentage.length(padY()),
            },
          }),
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
        },
        rowIdx > 0
          ? Divider(footerScope, {
              palette: props.palette,
              position: 'absoluteTop',
              inset: fixed(16),
            })
          : null,
        Show({
          when: isSmall,
          fallback: (normalSkelScope) =>
            Row(
              normalSkelScope,
              {
                width: '100%',
                align: 'center',
                gap: 14,
                shrink: 0,
              },
              Skeleton(normalSkelScope, {
                width: thumbW,
                height: thumbH,
                radius: thumbR,
                color: () => color4f(props.palette().soft),
              }),
              Column(
                normalSkelScope,
                {
                  grow: 1,
                  shrink: 1,
                  minWidth: 0,
                  gap: 8,
                  justify: 'center',
                },
                Skeleton(normalSkelScope, {
                  width: () => copyW() * 0.78,
                  height: fixed(14),
                  radius: fixed(6),
                  color: () => color4f(props.palette().soft),
                }),
                Skeleton(normalSkelScope, {
                  width: () => copyW() * 0.52,
                  height: fixed(14),
                  radius: fixed(6),
                  color: () => color4f(props.palette().soft),
                }),
                Skeleton(normalSkelScope, {
                  width: () => copyW() * 0.38,
                  height: fixed(12),
                  radius: fixed(6),
                  color: () => color4f(props.palette().soft),
                }),
              ),
              Skeleton(normalSkelScope, {
                width: ctlHeight,
                height: ctlHeight,
                radius: () => ctlHeight() * 0.5,
                color: () => color4f(props.palette().soft),
              }),
            ),
          children: (smallSkelScope) =>
            Column(
              smallSkelScope,
              {
                width: '100%',
                gap: 8,
                shrink: 0,
              },
              Row(
                smallSkelScope,
                {
                  width: '100%',
                  height: 44,
                  align: 'center',
                  gap: 10,
                  shrink: 0,
                },
                Skeleton(smallSkelScope, {
                  width: thumbW,
                  height: thumbH,
                  radius: thumbR,
                  color: () => color4f(props.palette().soft),
                }),
                Column(
                  smallSkelScope,
                  {
                    grow: 1,
                    shrink: 1,
                    minWidth: 0,
                    gap: 6,
                    justify: 'center',
                  },
                  Skeleton(smallSkelScope, {
                    width: () => copyW() * 0.85,
                    height: fixed(14),
                    radius: fixed(6),
                    color: () => color4f(props.palette().soft),
                  }),
                  Skeleton(smallSkelScope, {
                    width: () => copyW() * 0.55,
                    height: fixed(14),
                    radius: fixed(6),
                    color: () => color4f(props.palette().soft),
                  }),
                ),
              ),
              Row(
                smallSkelScope,
                {
                  width: '100%',
                  align: 'center',
                  justify: 'between',
                  gap: 10,
                  shrink: 0,
                },
                Skeleton(smallSkelScope, {
                  width: () =>
                    Math.min(
                      160,
                      Math.max(60, props.contentWidth() - padX() * 2 - ctlHeight() - 16),
                    ),
                  height: fixed(12),
                  radius: fixed(6),
                  color: () => color4f(props.palette().soft),
                }),
                Skeleton(smallSkelScope, {
                  width: ctlHeight,
                  height: ctlHeight,
                  radius: () => ctlHeight() * 0.5,
                  color: () => color4f(props.palette().soft),
                }),
              ),
            ),
        }),
      ),
    ),
  );
}
