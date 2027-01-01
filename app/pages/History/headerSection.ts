import {
  LimNode,
  Show,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  Icon,
  IconActionButton,
  PillButton,
  Row,
  Spacer,
  Tabs,
  Text,
  TextInput,
  createDisclosureMotion,
  type DisclosureMotionHandle,
  type TabItem,
  type TextInputInstance,
} from '../../components';
import type { HistoryBusinessId, HistoryStore, HistoryTabId } from '../../stores/history';
import { HIT_TARGET_MIN, RADIUS, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';
import {
  HISTORY_CLOUD_STACK_BREAKPOINT,
  HISTORY_DISCLOSURE_SLIDE_Y,
  HISTORY_LOCAL_STACK_BREAKPOINT,
  HISTORY_TABS_HEIGHT,
} from './layout';

const CLOUD_SEARCH_DESKTOP_WIDTH = 256;
const LOCAL_SEARCH_MAX_WIDTH = 288;

export interface HistoryTopTabsProps {
  readonly width: Accessor<number>;
  readonly frameY: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly leftPad: Accessor<number>;
  readonly rightPad: Accessor<number>;
  readonly isMobile: Accessor<boolean>;
  readonly topTabItems: Accessor<readonly TabItem<HistoryTabId>[]>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly store: HistoryStore;
}

export function HistoryTopTabsBar(scope: Scope, props: HistoryTopTabsProps): LimChild {
  return Column(
    scope,
    {
      width: props.width,
      shrink: 0,
      padding: computed(() => ({
        top: props.frameY(),
        left: props.leftPad(),
        right: props.rightPad(),
      })),
      visual: () => ({
        hit: HitMode.PassThroughSelf,
        underlay: [
          {
            op: 'shape',
            paint: { color: color4f(props.palette().bg) },
          },
        ],
      }),
    },
    Tabs(scope, {
      items: props.topTabItems,
      activeId: props.store.activeTab,
      onSelect: (id) => props.store.switchTab(id),
      variant: 'underline',
      layout: 'compact',
      fontSize: 15,
      height: HISTORY_TABS_HEIGHT,
      width: props.contentWidth,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
    }),
  );
}

export interface HistoryLocalToolbarProps {
  readonly width: Accessor<number>;
  readonly contentWidth: Accessor<number>;
  readonly isMobile: Accessor<boolean>;
  readonly isTouch: Accessor<boolean>;
  readonly draftQuery: Accessor<string>;
  readonly onSearchChange: (next: string) => void;
  readonly onSearchSubmit: (value: string) => void;
  readonly onSearchClear: () => void;
  readonly onSearchInputController?: ((ctrl: TextInputInstance) => void) | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly store: HistoryStore;
}

export function HistoryLocalToolbar(_scope: Scope, props: HistoryLocalToolbarProps): LimChild {
  const t = taffy();

  const stacked = computed(
    () => props.width() <= HISTORY_LOCAL_STACK_BREAKPOINT && props.store.showSearch(),
  );
  const controlHeight = computed(() => (props.isTouch() ? HIT_TARGET_MIN : 36));
  const fieldHeight = computed(() => (props.isMobile() ? 42 : 38));
  const inlineFieldWidth = computed(() => {
    const avail = props.contentWidth() - 180;
    return Math.max(120, Math.min(LOCAL_SEARCH_MAX_WIDTH, avail));
  });

  const buildLocalSearchInput = (
    inputScope: Scope,
    widthProp: number | '100%' | Accessor<number>,
  ): LimChild =>
    TextInput(inputScope, {
      value: props.draftQuery,
      onChange: props.onSearchChange,
      onSubmit: props.onSearchSubmit,
      onClear: props.onSearchClear,
      imeAction: 'search',
      placeholder: props.store.placeholder,
      leadingIcon: fixed('search'),
      clearable: fixed(true),
      fontSize: fixed(TYPOGRAPHY.caption),
      width: widthProp,
      height: fieldHeight,
      radius: 21,
      variant: 'filled',
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
      a11yLabel: props.store.placeholder,
      onController: props.onSearchInputController,
    });

  const buildClearLocalButton = (btnScope: Scope): LimChild =>
    Button(btnScope, {
      variant: 'ghost',
      icon: fixed('trash'),
      label: fixed('清空历史'),
      fontSize: fixed(TYPOGRAPHY.caption),
      fontWeight: fixed(500),
      iconSize: fixed(15),
      minHitHeight: HIT_TARGET_MIN,
      color: () => props.palette().muted,
      disabled: () => !props.store.canClearLocal() || props.store.pending(),
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
      pressInScroll: true,
      onClick: () => props.store.clearLocal(),
      style: computed<TaffyStyle>(() => {
        const padY = Math.max(0, (HIT_TARGET_MIN - controlHeight()) * 0.5);
        return {
          minSize: {
            width: t.Dimension.length(HIT_TARGET_MIN),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
          ...(padY > 0
            ? {
                margin: {
                  top: t.LengthPercentageAuto.length(-padY),
                  bottom: t.LengthPercentageAuto.length(-padY),
                },
              }
            : {}),
          padding: {
            left: t.LengthPercentage.length(10),
            right: t.LengthPercentage.length(10),
          },
          gap: { width: t.LengthPercentage.length(6) },
        };
      }),
    });

  return Show({
    when: stacked,
    fallback: (inlineScope) =>
      Row(
        inlineScope,
        {
          width: '100%',
          align: 'center',
          gap: () => (props.isMobile() ? 8 : 10),
          padding: { bottom: 20 },
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Text(inlineScope, {
          text: props.store.countText,
          fontSize: fixed(TYPOGRAPHY.caption),
          fontWeight: fixed(400),
          color: () => color4f(props.palette().muted),
          maxLines: fixed(1),
        }),
        Spacer({ grow: 1 }),
        Show({
          when: props.store.showSearch,
          children: (searchScope) => buildLocalSearchInput(searchScope, inlineFieldWidth),
        }),
        buildClearLocalButton(inlineScope),
      ),
    children: (stackScope) =>
      Column(
        stackScope,
        {
          width: '100%',
          gap: 10,
          padding: { bottom: 20 },
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Row(
          stackScope,
          {
            width: '100%',
            align: 'center',
            gap: 8,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Text(stackScope, {
            text: props.store.countText,
            fontSize: fixed(TYPOGRAPHY.caption),
            fontWeight: fixed(400),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
          }),
          Spacer({ grow: 1 }),
          buildClearLocalButton(stackScope),
        ),
        buildLocalSearchInput(stackScope, '100%'),
      ),
  });
}

export interface HistoryCloudToolbarProps {
  readonly width: Accessor<number>;
  readonly isMobile: Accessor<boolean>;
  readonly draftQuery: Accessor<string>;
  readonly onSearchChange: (next: string) => void;
  readonly onSearchSubmit: (value: string) => void;
  readonly onSearchClear: () => void;
  readonly onSearchInputController?: ((ctrl: TextInputInstance) => void) | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly store: HistoryStore;
}

export function HistoryCloudToolbar(scope: Scope, props: HistoryCloudToolbarProps): LimChild {
  const t = taffy();

  const stacked = computed(() => props.width() <= HISTORY_CLOUD_STACK_BREAKPOINT);
  const searchHeight = computed(() => (stacked() ? 40 : 36));
  const sectionGap = computed(() => (props.isMobile() ? 16 : 20));

  const pausedDisclosure = createDisclosureMotion(scope, {
    open: props.store.paused,
    reduced: props.reduced,
    slideY: HISTORY_DISCLOSURE_SLIDE_Y,
  });

  const searchBannerDisclosure = createDisclosureMotion(scope, {
    open: props.store.searching,
    reduced: props.reduced,
    slideY: HISTORY_DISCLOSURE_SLIDE_Y,
  });

  const buildCloudSearchInput = (inputScope: Scope, widthProp: number | '100%'): LimChild =>
    TextInput(inputScope, {
      value: props.draftQuery,
      onChange: props.onSearchChange,
      onSubmit: props.onSearchSubmit,
      onClear: props.onSearchClear,
      imeAction: 'search',
      placeholder: props.store.placeholder,
      leadingIcon: fixed('search'),
      clearable: fixed(true),
      fontSize: fixed(TYPOGRAPHY.caption),
      width: widthProp,
      height: searchHeight,
      radius: 10,
      variant: 'filled',
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
      a11yLabel: props.store.placeholder,
      onController: props.onSearchInputController,
    });

  const businessTabItems = computed<readonly TabItem<HistoryBusinessId>[]>(() =>
    props.store.businessFilters().map((entry) => ({
      id: entry.id,
      label: entry.label,
    })),
  );

  const buildBusinessChips = (chipsScope: Scope): LimChild =>
    Tabs(chipsScope, {
      items: businessTabItems,
      activeId: props.store.activeBusiness,
      onSelect: (id) => props.store.selectBusiness(id),
      variant: 'capsule',
      layout: 'compact',
      height: HIT_TARGET_MIN,
      gap: 6,
      fontSize: 13,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
      style: fixed({
        margin: {
          top: t.LengthPercentageAuto.length(-4),
          bottom: t.LengthPercentageAuto.length(-4),
        },
      }),
    });

  const buildCloudMenuButton = (btnScope: Scope): LimChild =>
    IconActionButton(btnScope, {
      icon: fixed('more'),
      size: fixed(HIT_TARGET_MIN),
      iconSize: fixed(18),
      tone: fixed('ghost'),
      label: fixed('云端历史选项'),
      disabled: () => !props.store.hasCloudMenu(),
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
      pressInScroll: true,
      onTrigger: (anchor) => props.store.openCloudMenu(anchor),
    });

  const buildPausedBanner = (bannerScope: Scope, motion: DisclosureMotionHandle): LimChild =>
    LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          flexShrink: 0,
          size: { width: t.Dimension.percent(1) },
        }),
        visual: fixed({
          hit: HitMode.PassThroughSelf,
          transform: motion.transformSlot,
          layer: { opacity: motion.opacitySlot },
        }),
      },
      Card(
        bannerScope,
        {
          palette: props.palette,
          radius: fixed(RADIUS.thumb),
          outlined: fixed(true),
          padding: { top: 11, right: 16, bottom: 11, left: 16 },
          style: fixed({
            flexShrink: 0,
            size: { width: t.Dimension.percent(1) },
          }),
        },
        Row(
          bannerScope,
          {
            width: '100%',
            align: 'center',
            justify: 'between',
            gap: 12,
            wrap: true,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Row(
            bannerScope,
            {
              align: 'center',
              gap: 8,
              grow: 1,
              shrink: 1,
              minWidth: 160,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Icon(bannerScope, {
              name: fixed('pause'),
              size: fixed(16),
              color: () => color4f(props.palette().muted),
            }),
            Text(bannerScope, {
              text: props.store.pausedLabel,
              fontSize: fixed(TYPOGRAPHY.caption),
              fontWeight: fixed(400),
              color: () => color4f(props.palette().ink),
              maxLines: fixed(2),
              style: fixed({
                flexGrow: 1,
                flexShrink: 1,
                minSize: { width: t.Dimension.length(0) },
              }),
            }),
          ),
          PillButton(bannerScope, {
            label: props.store.resumeLabel,
            variant: fixed('outlined'),
            height: fixed(32),
            hitHeight: fixed(HIT_TARGET_MIN),
            minWidth: fixed(HIT_TARGET_MIN),
            paddingX: fixed(14),
            fontSize: fixed(TYPOGRAPHY.micro),
            fontWeight: fixed(500),
            disabled: props.store.pending,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
            style: fixed({
              margin: {
                top: t.LengthPercentageAuto.length(-6),
                bottom: t.LengthPercentageAuto.length(-6),
              },
            }),
            onClick: () => props.store.resumeCloudHistory(),
          }),
        ),
      ),
    );

  const buildSearchBanner = (bannerScope: Scope, motion: DisclosureMotionHandle): LimChild => {
    const bannerLabel = computed(() => {
      const text = props.store.searchBannerText();
      if (text.length > 0) return text;
      const q = props.store.query();
      return q.length > 0 ? `关键词“${q}”的云端历史结果` : '云端历史搜索结果';
    });

    return LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.SpaceBetween,
          gap: { width: t.LengthPercentage.length(12) },
          flexShrink: 0,
          size: { width: t.Dimension.percent(1) },
          minSize: { height: t.Dimension.length(32) },
        }),
        visual: fixed({
          hit: HitMode.PassThroughSelf,
          transform: motion.transformSlot,
          layer: { opacity: motion.opacitySlot },
        }),
      },
      Text(bannerScope, {
        text: bannerLabel,
        fontSize: fixed(TYPOGRAPHY.caption),
        fontWeight: fixed(400),
        color: () => color4f(props.palette().muted),
        maxLines: fixed(1),
        ellipsis: fixed(true),
        style: fixed({
          flexGrow: 1,
          flexShrink: 1,
          minSize: { width: t.Dimension.length(0) },
        }),
      }),
      Button(bannerScope, {
        variant: 'ghost',
        label: fixed('清除搜索'),
        fontSize: fixed(TYPOGRAPHY.micro),
        fontWeight: fixed(500),
        minHitHeight: HIT_TARGET_MIN,
        color: () => props.palette().ink,
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        pressInScroll: true,
        onClick: () => props.store.clearSearch(),
        style: fixed({
          minSize: {
            width: t.Dimension.length(HIT_TARGET_MIN),
            height: t.Dimension.length(HIT_TARGET_MIN),
          },
          margin: {
            top: t.LengthPercentageAuto.length(-6),
            bottom: t.LengthPercentageAuto.length(-6),
          },
          padding: {
            left: t.LengthPercentage.length(8),
            right: t.LengthPercentage.length(4),
          },
        }),
      }),
    );
  };

  return Column(
    scope,
    {
      width: '100%',
      gap: sectionGap,
      padding: computed(() => ({ bottom: sectionGap() })),
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: stacked,
      fallback: (wideScope) =>
        Row(
          wideScope,
          {
            width: '100%',
            align: 'center',
            gap: 12,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          buildBusinessChips(wideScope),
          Spacer({ grow: 1 }),
          buildCloudSearchInput(wideScope, CLOUD_SEARCH_DESKTOP_WIDTH),
          buildCloudMenuButton(wideScope),
        ),
      children: (narrowScope) =>
        Column(
          narrowScope,
          {
            width: '100%',
            gap: 10,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Row(
            narrowScope,
            {
              width: '100%',
              align: 'center',
              gap: 8,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            buildBusinessChips(narrowScope),
            Spacer({ grow: 1 }),
            buildCloudMenuButton(narrowScope),
          ),
          buildCloudSearchInput(narrowScope, '100%'),
        ),
    }),
    Show({
      when: pausedDisclosure.mounted,
      children: (bannerScope) => buildPausedBanner(bannerScope, pausedDisclosure),
    }),
    Show({
      when: searchBannerDisclosure.mounted,
      children: (bannerScope) => buildSearchBanner(bannerScope, searchBannerDisclosure),
    }),
  );
}
