/**
 * Shared creator relations panel (`SpaceRelationsPanel`) used by both standalone
 * `Space` relations tabs (`asSheet: false`) and pure-TS `RouteSheets` drawer
 * overlays (`asSheet: true`).
 *
 * Registers its `VirtualList` as `primary: true` (`registerPrimaryScroll`) so
 * mounting as a sheet pushes onto the primary scroll stack and unmounting pops
 * cleanly to restore the underlying page's primary scroll.
 */

import {
  LimNode,
  Show,
  computed,
  fixed,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  taffy,
  type DrawOp,
  type NodeShape,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  Divider,
  EmptyState,
  Icon,
  IconActionButton,
  RetryState,
  Row,
  SegmentedControl,
  Skeleton,
  Text,
  TextInput,
  UserListRow,
  VirtualList,
  createTabContentFade,
  type TabItem,
  type VirtualListController,
} from '../../components';
import type { LoadFailure } from '../../contracts/loadFailure';
import type { SpaceProjection, SpaceRelationUser } from '../../contracts/space';
import type { SpaceStore } from '../../stores/space';
import {
  HIT_TARGET_MIN,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  color4f,
  edgeMargin,
  type ThemePalette,
} from '../../theme/tokens';
import { formatCount } from '../../utils/format';

export interface SpaceRelationsPanelProps {
  readonly data: Accessor<SpaceProjection | null>;
  readonly store: SpaceStore;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly safeBottom: Accessor<number>;
  readonly coarse: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly asSheet?: boolean | undefined;
  readonly onClose?: (() => void) | undefined;
}

type RelationTab = 'followings' | 'followers';

const SHEET_MOBILE_BREAKPOINT = 600;
const SHEET_DESKTOP_MAX_WIDTH = 416;
const STANDALONE_MAX_WIDTH = 960;
const USER_ROW_HEIGHT = 68;
const EMPTY_USERS: readonly SpaceRelationUser[] = Object.freeze([]);
const SKELETON_ROWS = [0, 1, 2, 3, 4] as const;

function RelationsErrorBanner(
  scope: Scope,
  props: {
    readonly title: string;
    readonly message: Accessor<string>;
    readonly onRetry: () => void;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
  },
): LimChild {
  const t = taffy();
  return Card(
    scope,
    {
      palette: props.palette,
      radius: RADIUS.thumb,
      outlined: true,
      padding: { top: 12, bottom: 12, left: 14, right: 14 },
      style: fixed({ flexShrink: 0, size: { width: t.Dimension.percent(1) } }),
    },
    Row(
      scope,
      { align: 'center', justify: 'between', gap: SPACING.md, width: '100%', wrap: true },
      Column(
        scope,
        { gap: 2, grow: 1, shrink: 1, minWidth: 0 },
        Text(scope, {
          text: fixed(props.title),
          fontSize: fixed(TYPOGRAPHY.label),
          fontWeight: fixed(600),
          color: () => color4f(props.palette().ink),
          maxLines: fixed(1),
        }),
        Text(scope, {
          text: props.message,
          fontSize: fixed(TYPOGRAPHY.micro),
          fontWeight: fixed(400),
          color: () => color4f(props.palette().muted),
          maxLines: fixed(2),
        }),
      ),
      Button(scope, {
        variant: 'secondary',
        label: fixed('重试'),
        icon: fixed('refresh'),
        minHitHeight: HIT_TARGET_MIN,
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        pressInScroll: true,
        onClick: props.onRetry,
      }),
    ),
  );
}

function RelationsSkeleton(scope: Scope, palette: Accessor<ThemePalette>): LimChild {
  const softColor = computed(() => color4f(palette().soft));
  return Column(
    scope,
    { width: '100%', shrink: 0, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
    ...SKELETON_ROWS.map((idx) =>
      Column(
        scope,
        { width: '100%', shrink: 0 },
        Row(
          scope,
          {
            width: '100%',
            align: 'center',
            gap: 12,
            padding: { top: 12, bottom: 12, left: 8, right: 8 },
          },
          Skeleton(scope, {
            width: fixed(40),
            height: fixed(40),
            radius: fixed(20),
            color: softColor,
          }),
          Column(
            scope,
            { gap: 6, grow: 1, shrink: 1, minWidth: 0 },
            Skeleton(scope, {
              width: fixed(120),
              height: fixed(14),
              radius: fixed(6),
              color: softColor,
            }),
            Skeleton(scope, {
              width: fixed(188),
              height: fixed(12),
              radius: fixed(6),
              color: softColor,
            }),
          ),
          Skeleton(scope, {
            width: fixed(72),
            height: fixed(34),
            radius: fixed(17),
            color: softColor,
          }),
        ),
        idx < SKELETON_ROWS.length - 1 ? Divider(scope, { palette }) : null,
      ),
    ),
  );
}

export function SpaceRelationsPanel(scope: Scope, props: SpaceRelationsPanelProps): LimChild {
  const t = taffy();
  const isSheet = props.asSheet === true;
  const isMobileSheet = computed(() => isSheet && props.width() <= SHEET_MOBILE_BREAKPOINT);

  const panelWidth = computed(() => {
    const w = Math.max(1, props.width());
    if (isSheet) {
      return isMobileSheet() ? w : Math.min(Math.round(w * 0.9), SHEET_DESKTOP_MAX_WIDTH);
    }
    const edge = edgeMargin(w);
    return Math.max(1, Math.min(w - edge * 2, STANDALONE_MAX_WIDTH));
  });

  const panelHeight = computed(() => {
    const h = Math.max(1, props.height());
    if (isMobileSheet()) {
      return Math.max(240, Math.round(h * 0.82));
    }
    return h;
  });

  const activeTab = computed<RelationTab>(() =>
    props.data()?.tab === 'followers' ? 'followers' : 'followings',
  );
  const isSelf = computed(() => props.data()?.isSelf === true);
  const authenticated = computed(() => props.data()?.authenticated === true);
  const showSearch = computed(() => activeTab() === 'followings');
  const showManageGroups = computed(
    () => isSelf() && authenticated() && activeTab() === 'followings',
  );

  const keywordDraft = signal(untrack(props.data)?.keyword ?? '');
  watch(
    scope,
    () => props.data()?.keyword ?? '',
    (nextKeyword) => {
      if (untrack(keywordDraft) !== nextKeyword) {
        keywordDraft(nextKeyword);
      }
    },
  );

  const headerTitle = computed(() => {
    const cur = props.data();
    if (cur?.isSelf === true) return '我的关注与粉丝';
    const name = cur?.profile?.name.trim() ?? '';
    return name.length > 0 ? `${name}的社交关系` : '社交关系';
  });

  const segmentItems = computed<readonly TabItem<RelationTab>[]>(() => {
    const profile = props.data()?.profile;
    const followingStr =
      profile !== null && profile !== undefined ? formatCount(profile.followingCount) : '';
    const fansStr = profile !== null && profile !== undefined ? formatCount(profile.fans) : '';
    return [
      {
        id: 'followings',
        label: followingStr.length > 0 ? `关注 ${followingStr}` : '关注',
      },
      {
        id: 'followers',
        label: fansStr.length > 0 ? `粉丝 ${fansStr}` : '粉丝',
      },
    ];
  });

  const contentFadeSlot = createTabContentFade(scope, activeTab, props.reduced);

  const initialFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'initial' ? f : null;
  });
  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'refresh' ? f : null;
  });
  const appendFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f?.phase === 'append' ? f : null;
  });

  const relations = computed<readonly SpaceRelationUser[]>(() => {
    const cur = props.data();
    if (cur === null || cur.privacyHidden || initialFailure() !== null) {
      return EMPTY_USERS;
    }
    return cur.relations;
  });

  const chromeEstimateHeight = computed(() => {
    let h = isSheet ? 60 : props.onClose !== undefined ? 56 : 16;
    h += HIT_TARGET_MIN + 12; // SegmentedControl + gap
    if (showSearch()) {
      h += HIT_TARGET_MIN + 10;
    }
    if (showManageGroups()) {
      h += HIT_TARGET_MIN + 10;
    }
    return h + 1;
  });

  const listViewportHeight = computed(() => Math.max(120, panelHeight() - chromeEstimateHeight()));

  let listCtrl: VirtualListController | null = null;
  watch(scope, activeTab, () => {
    listCtrl?.scrollToOffset(0, false);
  });

  const innerPadX = computed(() => (isSheet ? 16 : 0));

  const controlsHeader = Column(
    scope,
    {
      width: '100%',
      shrink: 0,
      gap: 10,
      padding: () => ({
        top: isSheet ? 12 : 12,
        bottom: 12,
        left: innerPadX(),
        right: innerPadX(),
      }),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: () => isSheet || props.onClose !== undefined,
      children: (titleScope) =>
        Row(
          titleScope,
          {
            width: '100%',
            align: 'center',
            justify: 'between',
            gap: SPACING.sm,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Text(titleScope, {
            text: headerTitle,
            fontSize: fixed(TYPOGRAPHY.h2),
            fontWeight: fixed(650),
            color: () => color4f(props.palette().ink),
            maxLines: fixed(1),
            ellipsis: fixed(true),
            a11yRole: fixed(A11yRole.Heading),
            a11yLevel: fixed(2),
            style: fixed({ flexGrow: 1, flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
          }),
          IconActionButton(titleScope, {
            icon: fixed('close'),
            label: fixed('关闭社交关系面板'),
            size: fixed(HIT_TARGET_MIN),
            visualSize: fixed(36),
            tone: fixed('soft'),
            palette: props.palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onClick: () => {
              if (props.onClose !== undefined) {
                props.onClose();
              } else {
                props.store.back();
              }
            },
          }),
        ),
    }),
    SegmentedControl<RelationTab>(scope, {
      items: segmentItems,
      activeId: activeTab,
      onSelect: (tab) => props.store.selectTab(tab),
      height: HIT_TARGET_MIN,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
    }),
    Show({
      when: showSearch,
      children: (searchScope) =>
        TextInput(searchScope, {
          value: keywordDraft,
          onChange: (val) => keywordDraft(val),
          onSubmit: (val) => props.store.setKeyword(val),
          onClear: () => {
            keywordDraft('');
            props.store.setKeyword('');
          },
          placeholder: fixed('搜索已关注的 UP 主…'),
          leadingIcon: fixed('search'),
          clearable: fixed(true),
          imeAction: 'search',
          height: fixed(HIT_TARGET_MIN),
          width: fixed('100%'),
          a11yLabel: fixed('搜索关注'),
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
        }),
    }),
    Show({
      when: showManageGroups,
      children: (manageScope) =>
        Row(
          manageScope,
          { width: '100%', justify: 'end', visual: fixed({ hit: HitMode.PassThroughSelf }) },
          Button(manageScope, {
            variant: 'secondary',
            label: fixed('管理分组'),
            icon: fixed('users'),
            minHitHeight: HIT_TARGET_MIN,
            visualHeight: () => (props.coarse() ? HIT_TARGET_MIN : 38),
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
            onClick: () => {
              const mid = untrack(props.data)?.mid ?? '';
              if (mid.length > 0 && mid !== '0') {
                props.store.openGroups(mid);
              }
            },
          }),
        ),
    }),
  );

  const listNode = VirtualList<SpaceRelationUser>(scope, {
    items: relations,
    keyOf: (user, idx) => (user.mid.length > 0 ? `${activeTab()}:${user.mid}` : `rel:${idx}`),
    fixedItemHeight: USER_ROW_HEIGHT,
    primary: true,
    width: fixed('100%'),
    viewportHeight: listViewportHeight,
    overscan: 3,
    padding: computed(() => ({
      left: innerPadX(),
      right: innerPadX(),
      top: 4,
      bottom: Math.max(16, props.safeBottom() + 16),
    })),
    onController: (ctrl) => {
      listCtrl = ctrl;
    },
    onEndReached: () => {
      const cur = untrack(props.data);
      if (cur === null || !cur.hasMore || cur.loading || cur.appending) return;
      if (untrack(appendFailure) !== null) return;
      props.store.loadMore();
    },
    header: (headerScope) =>
      Column(
        headerScope,
        {
          width: '100%',
          gap: SPACING.sm,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Show({
          when: refreshFailure,
          children: (refScope) =>
            RetryState(refScope, {
              failure: refreshFailure,
              onRetry: () => props.store.retry('refresh'),
              busy: () => props.data()?.loading === true,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
        }),
        Show({
          when: () => {
            const err = props.data()?.profileError;
            return err !== null && err !== undefined && err.length > 0 ? err : null;
          },
          children: (errScope, msg) =>
            RelationsErrorBanner(errScope, {
              title: '个人资料加载失败',
              message: msg,
              onRetry: () => props.store.retryProfile(),
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
        }),
        Show({
          when: () => {
            const err = props.data()?.feedError;
            return err !== null && err !== undefined && err.length > 0 ? err : null;
          },
          children: (errScope, msg) =>
            RelationsErrorBanner(errScope, {
              title: '社交关系加载失败',
              message: msg,
              onRetry: () => props.store.retryFeed(),
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
        }),
      ),
    renderItem: (itemScope, userAcc, indexAcc) => {
      const isTiny = computed(() => panelWidth() <= 420);
      return Column(
        itemScope,
        {
          width: '100%',
          shrink: 0,
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            ...(contentFadeSlot.active() ? { layer: { opacity: contentFadeSlot.handle } } : {}),
          }),
        },
        UserListRow(itemScope, {
          name: () => userAcc().name || `UID ${userAcc().mid}`,
          subtitle: () => userAcc().sign,
          avatarAsset: () => userAcc().avatarAsset,
          avatarSize: () => (isTiny() ? 36 : 40),
          paddingX: () => (isTiny() ? 4 : 8),
          paddingY: 10,
          palette: props.palette,
          interactions: props.interactions,
          onPress: () => props.store.openAuthor(untrack(userAcc).mid),
          trailing: (_trailingScope) =>
            Show({
              when: () => !userAcc().isSelf,
              children: (actionsScope) =>
                Row(
                  actionsScope,
                  { align: 'center', gap: 6, visual: fixed({ hit: HitMode.PassThroughSelf }) },
                  Show({
                    when: () => (userAcc().following ? 'following' : 'not-following'),
                    key: (s) => s,
                    children: (btnScope) =>
                      Button(btnScope, {
                        variant: untrack(userAcc).following ? 'secondary' : 'primary',
                        label: () => {
                          const u = userAcc();
                          if (!u.following) return '关注';
                          return u.mutual ? '互相关注' : '已关注';
                        },
                        fontSize: fixed(TYPOGRAPHY.micro),
                        minHitHeight: HIT_TARGET_MIN,
                        visualHeight: () => (props.coarse() ? HIT_TARGET_MIN : 34),
                        disabled: () => props.data()?.pending === true,
                        palette: props.palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        pressInScroll: true,
                        onClick: () => {
                          const cur = untrack(userAcc);
                          props.store.toggleFollow(cur.mid, cur.following, cur.name);
                        },
                      }),
                  }),
                  Show({
                    when: () => showManageGroups() && userAcc().following,
                    children: (groupBtnScope) =>
                      IconActionButton(groupBtnScope, {
                        icon: fixed('users'),
                        label: fixed('设置分组'),
                        size: fixed(HIT_TARGET_MIN),
                        visualSize: () => (props.coarse() ? HIT_TARGET_MIN : 34),
                        tone: fixed('soft'),
                        palette: props.palette,
                        reduced: props.reduced,
                        interactions: props.interactions,
                        onClick: () => props.store.openGroups(untrack(userAcc).mid),
                      }),
                  }),
                ),
            }),
        }),
        Show({
          when: () => indexAcc() + 1 < relations().length,
          children: (divScope) => Divider(divScope, { palette: props.palette }),
        }),
      );
    },
    footer: (footerScope) =>
      Column(
        footerScope,
        {
          width: '100%',
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Show({
          when: initialFailure,
          children: (retryScope) =>
            RetryState(retryScope, {
              failure: initialFailure,
              onRetry: () => props.store.retry('initial'),
              busy: () => props.data()?.loading === true,
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
        }),
        Show({
          when: () => props.data()?.privacyHidden === true,
          children: (privScope) =>
            Column(
              privScope,
              { width: '100%', align: 'center', padding: { top: 24, bottom: 24 } },
              Card(
                privScope,
                {
                  palette: props.palette,
                  radius: RADIUS.card,
                  outlined: true,
                  padding: { top: 28, bottom: 28, left: 20, right: 20 },
                  style: fixed({
                    alignItems: t.AlignItems.Center,
                    gap: { height: t.LengthPercentage.length(8) },
                    size: { width: t.Dimension.percent(1) },
                    maxSize: { width: t.Dimension.length(384) },
                  }),
                },
                Icon(privScope, {
                  name: fixed('lock'),
                  size: fixed(24),
                  color: () => color4f(props.palette().muted),
                }),
                Text(privScope, {
                  text: () =>
                    activeTab() === 'followings' ? '该用户已隐藏关注列表' : '该用户已隐藏粉丝列表',
                  fontSize: fixed(TYPOGRAPHY.label),
                  fontWeight: fixed(600),
                  color: () => color4f(props.palette().secondary),
                  align: fixed('center'),
                }),
                Text(privScope, {
                  text: fixed('受对方空间隐私设置保护'),
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(400),
                  color: () => color4f(props.palette().muted),
                  align: fixed('center'),
                }),
              ),
            ),
        }),
        Show({
          when: () => {
            const cur = props.data();
            return (
              initialFailure() === null &&
              cur !== null &&
              !cur.privacyHidden &&
              cur.relations.length === 0 &&
              cur.loading
            );
          },
          children: (skelScope) => RelationsSkeleton(skelScope, props.palette),
        }),
        Show({
          when: () => {
            const cur = props.data();
            return (
              initialFailure() === null &&
              cur !== null &&
              !cur.privacyHidden &&
              cur.feedError === null &&
              cur.relations.length === 0 &&
              !cur.loading
            );
          },
          children: (emptyScope) => {
            const kw = computed(() => props.data()?.keyword.trim() ?? '');
            return EmptyState(emptyScope, {
              icon: fixed('users'),
              title: () =>
                kw().length > 0
                  ? `未找到名称含“${kw()}”的已关注 UP 主`
                  : activeTab() === 'followings'
                    ? '暂无关注'
                    : '暂无粉丝',
              actionLabel: () => (kw().length > 0 ? '清空搜索' : undefined),
              onAction: () => {
                keywordDraft('');
                props.store.setKeyword('');
              },
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
            });
          },
        }),
        Show({
          when: appendFailure,
          children: (appScope) =>
            Column(
              appScope,
              { width: '100%', padding: { top: 12, bottom: 8 }, shrink: 0 },
              RetryState(appScope, {
                failure: appendFailure,
                onRetry: () => props.store.retry('append'),
                busy: () => props.data()?.appending === true,
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
              }),
            ),
        }),
        Show({
          when: () => {
            const cur = props.data();
            if (cur === null || cur.relations.length === 0 || appendFailure() !== null) return null;
            if (cur.appending) return '正在加载…';
            if (cur.limitedByPrivacy) return '受 B 站隐私限制，仅可查看前 5 页';
            if (!cur.hasMore) return '已经到底了';
            return null;
          },
          children: (endScope, textAcc) =>
            Row(
              endScope,
              {
                width: '100%',
                align: 'center',
                justify: 'center',
                padding: { top: 16, bottom: 12 },
                shrink: 0,
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              Text(endScope, {
                text: textAcc,
                fontSize: fixed(TYPOGRAPHY.micro),
                fontWeight: fixed(400),
                color: () => color4f(props.palette().tertiary),
                align: fixed('center'),
                maxLines: fixed(1),
              }),
            ),
        }),
      ),
  });

  if (!isSheet) {
    return Column(
      scope,
      {
        width: panelWidth,
        height: panelHeight,
        shrink: 0,
        style: fixed({ alignSelf: t.AlignItems.Center }),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      controlsHeader,
      Divider(scope, { palette: props.palette }),
      listNode,
    );
  }

  const sheetContainerStyle = computed<TaffyStyle>(() => ({
    display: t.Display.Flex,
    flexDirection: isMobileSheet() ? t.FlexDirection.Column : t.FlexDirection.Row,
    justifyContent: t.JustifyContent.FlexEnd,
    alignItems: isMobileSheet() ? t.AlignItems.Stretch : t.AlignItems.Stretch,
    size: {
      width: t.Dimension.length(Math.max(1, props.width())),
      height: t.Dimension.length(Math.max(1, props.height())),
    },
  }));

  const sheetPanelVisual = (): VisualSpec => {
    const p = props.palette();
    const radius = isMobileSheet() ? RADIUS.card : 0;
    const shape: NodeShape = radius > 0 ? { kind: 'SelfRRect', radius } : { kind: 'SelfBox' };
    const underlay: DrawOp[] = [
      { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
      {
        op: 'shape',
        geometry: { kind: 'SelfRRect', radius, inset: 0.5 },
        paint: { style: 'Stroke', strokeWidth: 1, color: color4f(p.line), antiAlias: true },
      },
    ];
    return {
      shape,
      clip: ClipScope.Children,
      hit: HitMode.Auto,
      underlay,
    };
  };

  return LimNode(
    {
      style: sheetContainerStyle,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    LimNode(
      {
        style: computed<TaffyStyle>(() => ({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          flexShrink: 0,
          size: {
            width: t.Dimension.length(panelWidth()),
            height: t.Dimension.length(panelHeight()),
          },
        })),
        visual: sheetPanelVisual,
      },
      controlsHeader,
      Divider(scope, { palette: props.palette }),
      listNode,
    ),
  );
}
