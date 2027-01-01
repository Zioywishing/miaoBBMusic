import {
  For,
  Show,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Avatar,
  Button,
  Card,
  Column,
  CoverCard,
  Grid,
  Icon,
  ListRow,
  RetryState,
  Row,
  ScrollView,
  Skeleton,
  Text,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { MeStore } from '../../stores/me';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  WIDE_BREAKPOINT,
  color4f,
  edgeMargin,
  resolvePalette,
} from '../../theme/tokens';

export interface MeFrame {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly top: number;
  readonly bottom: number;
}

export interface MeViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<MeFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: MeStore;
  readonly interactions: InteractionRegistry;
}

export const ME_SHORTCUT_CARD_HEIGHT = 96;
export const ME_RECENT_HEADER_HEIGHT = 40;
export const ME_RECENT_TITLE_BLOCK_HEIGHT = 54;
export const ME_SETTINGS_ROW_HEIGHT = 60;

const RECENT_SKELETON_KEYS = [0, 1, 2, 3] as const;

export function computeRecentShelfMetrics(
  width: number,
  contentWidth: number,
): {
  readonly columns: number;
  readonly cardWidth: number;
  readonly coverHeight: number;
  readonly shelfHeight: number;
  readonly sectionHeight: number;
  readonly gap: number;
} {
  const phone = width <= NARROW_BREAKPOINT;
  const columns = width < WIDE_BREAKPOINT ? 4 : 5;
  const cardWidth = phone ? 156 : Math.max(1, (contentWidth - (columns - 1) * 16) / columns);
  const coverHeight = (cardWidth * 9) / 16;
  const shelfHeight = coverHeight + ME_RECENT_TITLE_BLOCK_HEIGHT;
  const gap = phone ? 12 : 16;
  return {
    columns,
    cardWidth,
    coverHeight,
    shelfHeight,
    sectionHeight: ME_RECENT_HEADER_HEIGHT + shelfHeight,
    gap,
  };
}

export function MeView(scope: Scope, props: MeViewProps): LimChild {
  const t = taffy();

  const palette = computed(() => resolvePalette(props.dark()));
  const isPhone = computed(() => props.width() <= NARROW_BREAKPOINT);
  const isWide = computed(() => props.width() >= WIDE_BREAKPOINT);
  const contentWidth = computed(() => Math.max(1, props.frame().width));
  const sectionGap = computed(() => (isWide() ? SPACING.xxxl : SPACING.xxl));
  const profileHeight = computed(() => (isPhone() ? 64 : 72));
  const shortcutCellWidth = computed(() => {
    const count = Math.max(1, props.store.shortcuts().length);
    return contentWidth() / count;
  });

  const recentMetrics = computed(() => computeRecentShelfMetrics(props.width(), contentWidth()));
  const recentCardWidth = computed(() => recentMetrics().cardWidth);
  const recentCoverHeight = computed(() => recentMetrics().coverHeight);
  const recentShelfHeight = computed(() => recentMetrics().shelfHeight);
  const recentGap = computed(() => recentMetrics().gap);
  const settingsCardHeight = computed(
    () => props.store.settingsLinks().length * ME_SETTINGS_ROW_HEIGHT,
  );
  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'refresh' ? f : null;
  });
  const initialFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'initial' && !props.store.hasLoadedData() ? f : null;
  });

  const pageContentStyle = computed<TaffyStyle>(() => {
    const f = props.frame();
    const w = props.width();
    const rightPad = Math.max(0, w - f.x - f.width);
    const topPad = f.y + (isPhone() ? 12 : 16);
    const bottomPad = f.bottom + edgeMargin(w);
    return {
      padding: {
        left: t.LengthPercentage.length(f.x),
        right: t.LengthPercentage.length(rightPad),
        top: t.LengthPercentage.length(topPad),
        bottom: t.LengthPercentage.length(bottomPad),
      },
      gap: {
        height: t.LengthPercentage.length(sectionGap()),
      },
    };
  });

  const profileInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.store.openProfile(),
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => {
      const p = props.store.profile();
      return {
        role: A11yRole.Button,
        label: p.title,
        description: p.caption,
      };
    },
  });

  const profileVisual = (): VisualSpec => {
    const spec: VisualSpec = { hit: HitMode.Auto };
    if (profileInteractive.pressed()) {
      spec.layer = { opacity: 0.72 };
    }
    return spec;
  };

  const profileSection = Row(
    scope,
    {
      width: contentWidth,
      height: profileHeight,
      align: 'center',
      shrink: 0,
      visual: profileVisual,
      attach: profileInteractive.attach,
    },
    Avatar(scope, {
      size: profileHeight,
      variant: fixed('profile'),
      assetKey: () => props.store.profile().avatarAsset,
      palette,
    }),
    Column(
      scope,
      {
        grow: 1,
        shrink: 1,
        minWidth: 0,
        justify: 'center',
        gap: 4,
        style: fixed({
          margin: {
            left: t.LengthPercentageAuto.length(16),
            right: t.LengthPercentageAuto.length(12),
          },
        }),
      },
      Text(scope, {
        text: () => props.store.profile().title,
        fontSize: fixed(TYPOGRAPHY.h1),
        fontWeight: fixed(700),
        color: () => color4f(palette().ink),
        maxLines: fixed(1),
      }),
      Text(scope, {
        text: () => props.store.profile().caption,
        fontSize: fixed(TYPOGRAPHY.label),
        fontWeight: fixed(400),
        color: () => color4f(palette().muted),
        maxLines: fixed(1),
      }),
    ),
    Icon(scope, {
      name: fixed('chevron'),
      size: fixed(20),
      color: () => color4f(palette().muted),
    }),
  );

  const shortcutsSection = Card(
    scope,
    {
      palette,
      width: contentWidth,
      height: ME_SHORTCUT_CARD_HEIGHT,
      radius: RADIUS.card,
      style: fixed({ flexShrink: 0 }),
    },
    Grid(
      scope,
      {
        columns: 4,
        width: contentWidth,
        height: ME_SHORTCUT_CARD_HEIGHT,
      },
      For({
        each: props.store.shortcuts,
        key: (item) => item.dest,
        children: (cellScope, item) => {
          const cellInteractive = useInteractive(cellScope, props.interactions, {
            onClick: () => props.store.openShortcut(item().dest),
            trackPress: true,
            trackHover: true,
            pressInScroll: true,
            a11y: () => ({
              role: A11yRole.Button,
              label: item().label,
            }),
          });

          return Column(
            cellScope,
            {
              align: 'center',
              padding: { top: 22 },
              gap: 6,
              height: ME_SHORTCUT_CARD_HEIGHT,
              visual: (): VisualSpec => ({
                hit: HitMode.Auto,
                ...(cellInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
              }),
              attach: cellInteractive.attach,
            },
            Icon(cellScope, {
              name: () => item().icon,
              size: fixed(26),
              color: () => color4f(palette().ink),
            }),
            Text(cellScope, {
              text: () => item().label,
              fontSize: () => (shortcutCellWidth() < 65 ? TYPOGRAPHY.micro : TYPOGRAPHY.label),
              fontWeight: fixed(400),
              color: () => color4f(palette().ink),
              align: fixed('center'),
              maxLines: fixed(1),
            }),
          );
        },
      }),
    ),
  );

  const recentSection = Show({
    when: props.store.showRecent,
    children: (recentScope) =>
      Column(
        recentScope,
        {
          width: contentWidth,
          shrink: 0,
        },
        Row(
          recentScope,
          {
            width: contentWidth,
            height: ME_RECENT_HEADER_HEIGHT,
            align: 'center',
            justify: 'between',
            padding: { bottom: 12 },
            shrink: 0,
          },
          Text(recentScope, {
            text: fixed('最近观看'),
            fontSize: fixed(TYPOGRAPHY.h2),
            fontWeight: fixed(700),
            color: () => color4f(palette().ink),
            maxLines: fixed(1),
            a11yRole: fixed(A11yRole.Heading),
            a11yLevel: fixed(2),
          }),
          Show({
            when: props.store.recentPending,
            fallback: (readyScope) =>
              Button(readyScope, {
                variant: 'ghost',
                label: fixed('全部'),
                trailingIcon: fixed('chevron'),
                minHitHeight: HIT_TARGET_MIN,
                fontSize: fixed(TYPOGRAPHY.caption),
                iconSize: fixed(16),
                color: () => palette().muted,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                onClick: () => props.store.openAllHistory(),
              }),
            children: (skelScope) =>
              Skeleton(skelScope, {
                width: fixed(48),
                height: fixed(14),
                radius: fixed(6),
                color: () => color4f(palette().soft),
              }),
          }),
        ),
        ScrollView(
          recentScope,
          {
            axes: 'horizontal',
            width: contentWidth,
            height: recentShelfHeight,
          },
          Row(
            recentScope,
            {
              gap: recentGap,
              height: recentShelfHeight,
              align: 'start',
              shrink: 0,
            },
            Show({
              when: props.store.recentPending,
              fallback: () =>
                For({
                  each: props.store.recentItems,
                  key: (item) => item.id,
                  children: (cardScope, item, idx) =>
                    CoverCard(cardScope, {
                      width: recentCardWidth,
                      coverAsset: () => item().coverAsset,
                      title: () => item().title,
                      mediaKey: () => {
                        const cur = item();
                        return cur.target.kind === 'detail' ? cur.target.videoId : undefined;
                      },
                      mediaTitle: () => item().title,
                      mediaInstanceKey: () => `me:recent:${idx()}`,
                      progress: () => {
                        const cur = item();
                        return cur.durationMs > 0
                          ? Math.min(Math.max(0, cur.positionMs), cur.durationMs) / cur.durationMs
                          : null;
                      },
                      progressTrackColor: fixed(color4f('#ffffff', 110 / 255)),
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onClick: () => props.store.openRecent(item()),
                    }),
                }),
              children: (loadingScope) =>
                RECENT_SKELETON_KEYS.map(() =>
                  Column(
                    loadingScope,
                    {
                      width: recentCardWidth,
                      height: recentShelfHeight,
                      shrink: 0,
                    },
                    Skeleton(loadingScope, {
                      width: recentCardWidth,
                      height: recentCoverHeight,
                      radius: fixed(RADIUS.cover),
                      color: () => color4f(palette().soft),
                    }),
                    Skeleton(loadingScope, {
                      width: () => recentCardWidth() * 0.88,
                      height: fixed(14),
                      radius: fixed(6),
                      color: () => color4f(palette().soft),
                      style: fixed({
                        margin: { top: t.LengthPercentageAuto.length(8) },
                      }),
                    }),
                    Skeleton(loadingScope, {
                      width: () => recentCardWidth() * 0.56,
                      height: fixed(14),
                      radius: fixed(6),
                      color: () => color4f(palette().soft),
                      style: fixed({
                        margin: { top: t.LengthPercentageAuto.length(6) },
                      }),
                    }),
                  ),
                ),
            }),
          ),
        ),
      ),
  });

  const settingsSection = Card(
    scope,
    {
      palette,
      width: contentWidth,
      height: settingsCardHeight,
      radius: RADIUS.card,
      style: fixed({ flexShrink: 0 }),
    },
    Column(
      scope,
      { width: '100%' },
      For({
        each: props.store.settingsLinks,
        key: (item) => item.dest,
        children: (rowScope, item, index) =>
          ListRow(rowScope, {
            icon: () => item().icon,
            label: () => item().label,
            height: ME_SETTINGS_ROW_HEIGHT,
            showDivider: () => index() + 1 < props.store.settingsLinks().length,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onClick: () => props.store.openSettingsLink(item().dest),
          }),
      }),
    ),
  );

  return ScrollView(
    scope,
    {
      axes: 'vertical',
      primary: true,
      width: props.width,
      height: props.viewportHeight,
      style: fixed({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
      }),
      contentStyle: pageContentStyle,
    },
    Show({
      when: refreshFailure,
      children: (bannerScope) =>
        RetryState(bannerScope, {
          failure: refreshFailure,
          onRetry: () => props.store.retry('refresh'),
          busy: props.store.pending,
          width: contentWidth,
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: true,
        }),
    }),
    profileSection,
    shortcutsSection,
    Show({
      when: initialFailure,
      fallback: () => recentSection,
      children: (retryScope) =>
        RetryState(retryScope, {
          failure: initialFailure,
          onRetry: () => props.store.retry('initial'),
          busy: props.store.pending,
          width: contentWidth,
          palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: true,
        }),
    }),
    settingsSection,
  );
}
