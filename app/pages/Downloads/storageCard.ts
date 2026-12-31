import {
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy } from '@lim/ui-core';
import { A11yRole, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Card,
  Chip,
  Column,
  Flex,
  PillButton,
  ProgressBar,
  Row,
  Skeleton,
  Text,
  createDisclosureMotion,
  type SpacingInput,
} from '../../components';
import {
  DOWNLOADS_WARNING_TEXT,
  DOWNLOAD_QUOTA_PRESETS,
  type DownloadsPageStore,
} from '../../stores/downloads';
import { NARROW_BREAKPOINT, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import {
  DOWNLOADS_CARD_RADIUS,
  DOWNLOADS_MOBILE_BREAKPOINT,
  DOWNLOADS_SMALL_BREAKPOINT,
  computeDownloadControlHeight,
} from './taskRow';

export interface StorageCardProps {
  readonly width: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly store: DownloadsPageStore;
  readonly interactions: InteractionRegistry;
}

export function computeStorageCardHeight(opts: {
  readonly width: number;
  readonly contentWidth: number;
  readonly coarse: boolean;
  readonly loading: boolean;
  readonly quotaExpanded: boolean;
  readonly warning: boolean;
  readonly canClearAll: boolean;
}): number {
  const mobile = opts.width <= DOWNLOADS_MOBILE_BREAKPOINT;
  const desktop = opts.width > NARROW_BREAKPOINT;
  const ctl = computeDownloadControlHeight(opts.width, opts.coarse);
  const py = mobile ? 16 : 18;
  const px = mobile ? 17 : 21;
  const innerW = Math.max(1, opts.contentWidth - px * 2);
  const headingH = desktop ? 52 : 20;
  const wrapTools = opts.loading
    ? opts.width <= DOWNLOADS_SMALL_BREAKPOINT
    : opts.width <= DOWNLOADS_SMALL_BREAKPOINT || innerW < (opts.canClearAll ? 360 : 250);
  const topH = wrapTools ? headingH + 10 + ctl : Math.max(headingH, ctl);
  let presetsH = 0;
  if (!opts.loading && opts.quotaExpanded) {
    const presetRows = innerW < 368 ? 2 : 1;
    presetsH = 12 + presetRows * ctl + (presetRows - 1) * 8;
  }
  const warningH = !opts.loading && opts.warning ? 28 : 0;
  return py * 2 + topH + presetsH + 14 + 6 + warningH;
}

export function buildStorageSummaryCard(scope: Scope, props: StorageCardProps): LimChild {
  const t = taffy();
  const isDesktop = computed(() => props.width() > NARROW_BREAKPOINT);
  const isMobile = computed(() => props.width() <= DOWNLOADS_MOBILE_BREAKPOINT);
  const isSmall = computed(() => props.width() <= DOWNLOADS_SMALL_BREAKPOINT);
  const ctlHeight = computed(() =>
    computeDownloadControlHeight(props.width(), props.store.coarse()),
  );

  const cardPadX = computed(() => (isMobile() ? 17 : 21));
  const cardPadY = computed(() => (isMobile() ? 16 : 18));
  const cardInnerWidth = computed(() => Math.max(1, props.contentWidth() - cardPadX() * 2));
  const storageCardPadding = computed<SpacingInput>(() => ({
    top: cardPadY(),
    bottom: cardPadY(),
    left: cardPadX(),
    right: cardPadX(),
  }));

  const quotaDisclosure = createDisclosureMotion(scope, {
    open: computed(() => !props.store.showSkeleton() && props.store.quotaExpanded()),
    reduced: props.reduced,
  });

  const storageCardHeight = computed(() =>
    computeStorageCardHeight({
      width: props.width(),
      contentWidth: props.contentWidth(),
      coarse: props.store.coarse(),
      loading: props.store.showSkeleton(),
      quotaExpanded: quotaDisclosure.mounted(),
      warning: props.store.warning(),
      canClearAll: props.store.canClearAll(),
    }),
  );

  const wrapStorageTools = computed(() => {
    if (props.store.showSkeleton()) return isSmall();
    return isSmall() || cardInnerWidth() < (props.store.canClearAll() ? 360 : 250);
  });

  const headingHeight = computed(() => (isDesktop() ? 52 : 20));
  const topBlockHeight = computed(() => {
    const h = headingHeight();
    const c = ctlHeight();
    return wrapStorageTools() ? h + 10 + c : Math.max(h, c);
  });

  const summarySkeletonContent = (skelScope: Scope): LimChild =>
    Column(
      skelScope,
      {
        width: cardInnerWidth,
        shrink: 0,
      },
      Flex(
        skelScope,
        {
          width: cardInnerWidth,
          height: topBlockHeight,
          direction: () => (wrapStorageTools() ? 'column' : 'row'),
          align: () => (wrapStorageTools() ? 'start' : 'center'),
          justify: () => (wrapStorageTools() ? 'start' : 'between'),
          gap: () => (wrapStorageTools() ? 10 : 12),
          shrink: 0,
        },
        Column(
          skelScope,
          {
            height: headingHeight,
            justify: 'center',
            gap: 6,
            shrink: 0,
          },
          Show({
            when: isDesktop,
            children: (titleScope) =>
              Text(titleScope, {
                text: fixed('离线缓存'),
                fontSize: fixed(20),
                fontWeight: fixed(700),
                lineHeight: fixed(28),
                color: () => color4f(props.palette().ink),
                maxLines: fixed(1),
                a11yRole: fixed(A11yRole.Heading),
                a11yLevel: fixed(1),
              }),
          }),
          Skeleton(skelScope, {
            width: () => Math.min(136, cardInnerWidth()),
            height: fixed(14),
            radius: fixed(6),
            color: () => color4f(props.palette().soft),
          }),
        ),
        Skeleton(skelScope, {
          width: () => Math.min(112, cardInnerWidth()),
          height: ctlHeight,
          radius: () => ctlHeight() * 0.5,
          color: () => color4f(props.palette().soft),
        }),
      ),
      Skeleton(skelScope, {
        width: cardInnerWidth,
        height: fixed(6),
        radius: fixed(3),
        color: () => color4f(props.palette().soft),
        style: fixed({
          margin: { top: t.LengthPercentageAuto.length(14) },
        }),
      }),
    );

  const summaryReadyContent = (readyScope: Scope): LimChild =>
    Column(
      readyScope,
      {
        width: cardInnerWidth,
        shrink: 0,
      },
      Flex(
        readyScope,
        {
          width: cardInnerWidth,
          height: topBlockHeight,
          direction: () => (wrapStorageTools() ? 'column' : 'row'),
          align: () => (wrapStorageTools() ? 'start' : 'center'),
          justify: () => (wrapStorageTools() ? 'start' : 'between'),
          gap: () => (wrapStorageTools() ? 10 : 12),
          shrink: 0,
        },
        Column(
          readyScope,
          {
            height: headingHeight,
            justify: 'center',
            gap: 4,
            shrink: 1,
            minWidth: 0,
          },
          Show({
            when: isDesktop,
            children: (titleScope) =>
              Text(titleScope, {
                text: fixed('离线缓存'),
                fontSize: fixed(20),
                fontWeight: fixed(700),
                lineHeight: fixed(28),
                color: () => color4f(props.palette().ink),
                maxLines: fixed(1),
                a11yRole: fixed(A11yRole.Heading),
                a11yLevel: fixed(1),
              }),
          }),
          Text(readyScope, {
            text: props.store.usageSummary,
            fontSize: fixed(TYPOGRAPHY.caption),
            fontWeight: fixed(400),
            lineHeight: fixed(20),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
          }),
        ),
        Row(
          readyScope,
          {
            align: 'center',
            justify: () => (wrapStorageTools() ? 'between' : 'end'),
            width: () => (wrapStorageTools() ? cardInnerWidth() : 'auto'),
            gap: 8,
            shrink: 0,
          },
          PillButton(readyScope, {
            label: () => `上限 ${props.store.quotaLabel()}`,
            trailingIcon: () => (props.store.quotaExpanded() ? 'up' : 'down'),
            variant: fixed('soft'),
            height: ctlHeight,
            paddingX: fixed(13),
            fontSize: fixed(TYPOGRAPHY.caption),
            fontWeight: fixed(500),
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
            onClick: () => props.store.toggleQuotaExpanded(),
          }),
          Show({
            when: props.store.canClearAll,
            children: (clearScope) =>
              PillButton(clearScope, {
                label: fixed('清空全部'),
                variant: fixed('danger'),
                height: ctlHeight,
                paddingX: fixed(13),
                fontSize: fixed(TYPOGRAPHY.caption),
                fontWeight: fixed(500),
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                onClick: () => props.store.clearAll(),
              }),
          }),
        ),
      ),
      Show({
        when: quotaDisclosure.mounted,
        children: (presetScope) => {
          const chipHitH = untrack(ctlHeight);
          return Row(
            presetScope,
            {
              width: cardInnerWidth,
              wrap: true,
              align: 'center',
              gap: 8,
              shrink: 0,
              style: fixed({
                margin: { top: t.LengthPercentageAuto.length(12) },
              }),
              visual: fixed({
                hit: HitMode.PassThroughSelf,
                transform: quotaDisclosure.transformSlot,
                layer: { opacity: quotaDisclosure.opacitySlot },
              }),
            },
            ...DOWNLOAD_QUOTA_PRESETS.map((gb) =>
              Chip(presetScope, {
                label: `${gb} GB`,
                selected: () => props.store.activeQuotaGb() === gb,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                minHitHeight: chipHitH,
                onClick: () => props.store.selectQuota(gb),
              }),
            ),
          );
        },
      }),
      ProgressBar(readyScope, {
        progress: props.store.usageRatio,
        height: fixed(6),
        radius: fixed(3),
        tone: () => (props.store.warning() ? 'warning' : 'accent'),
        fillColor: () =>
          color4f(props.store.warning() ? props.palette().danger : props.palette().cta),
        palette: props.palette,
        width: cardInnerWidth,
        style: fixed({
          margin: { top: t.LengthPercentageAuto.length(14) },
        }),
      }),
      Show({
        when: props.store.warning,
        children: (warnScope) =>
          Text(warnScope, {
            text: fixed(DOWNLOADS_WARNING_TEXT),
            fontSize: fixed(TYPOGRAPHY.micro),
            fontWeight: fixed(400),
            lineHeight: fixed(18),
            color: () => color4f(props.palette().danger),
            maxLines: fixed(1),
            style: fixed({
              margin: { top: t.LengthPercentageAuto.length(10) },
            }),
          }),
      }),
    );

  return Card(
    scope,
    {
      palette: props.palette,
      width: props.contentWidth,
      height: storageCardHeight,
      radius: DOWNLOADS_CARD_RADIUS,
      outlined: true,
      padding: storageCardPadding,
      style: fixed({ flexShrink: 0 }),
    },
    Show({
      when: props.store.showSkeleton,
      fallback: summaryReadyContent,
      children: summarySkeletonContent,
    }),
  );
}
