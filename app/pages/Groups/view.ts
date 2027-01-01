/**
 * Pure TS Signals native page entrypoint for `Groups` (`mountGroupsPage`).
 *
 * Orchestrates the 3 follow-group management modes (`list`, `members`, `assignment`),
 * wires unified `RetryState` across initial/refresh/append phases, explicitly registers
 * `primaryScroll` in every mode, and obtains the singleton `GroupsStore` from
 * `NativePageContext.stores`.
 */

import {
  For,
  LimNode,
  Show,
  batch,
  computed,
  fixed,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  EmptyState,
  Icon,
  RetryState,
  ScrollView,
  Text,
  type VirtualListController,
} from '../../components';
import type { GroupsMode, GroupsProjection } from '../../contracts/groups';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { LoadIssue, PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import { resolveWindowSafeInsets, type WindowSafeInsets } from '../../contracts/window';
import type { ScrollControllerHandle } from '../../native/scroll';
import type { DomainStores } from '../../stores/domains';
import type { GroupsStore } from '../../stores/groups';
import {
  HIT_TARGET_MIN,
  RADIUS,
  TYPOGRAPHY,
  color4f,
  edgeMargin,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';
import { readPageFrame, sanitizeNonNegative } from '../../utils/collections';
import { GroupsAssignmentSection } from './assignmentSection';
import { GroupsMembersSection } from './membersSection';
import { GroupsTagListSection } from './tagListSection';

export const GROUPS_MAX_WIDTH = 760;
export const GROUPS_NARROW_BREAKPOINT = 480;

export type GroupsPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface GroupsPageContext {
  readonly address: Accessor<GroupsPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'groups' | 'overlay'>;
}

export interface MountedGroupsPage {
  readonly node: LimChild;
  readonly sync: (address: GroupsPageAddress) => void;
}

export interface GroupsViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly safeInsets?: Accessor<WindowSafeInsets> | undefined;
  readonly coarse?: Accessor<boolean> | undefined;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: GroupsStore;
  readonly interactions: InteractionRegistry;
  readonly onListController?: ((ctrl: VirtualListController) => void) | undefined;
  readonly onScrollController?: ((ctrl: ScrollControllerHandle) => void) | undefined;
}

export function readGroupsFrame(address: GroupsPageAddress): PageFrame {
  const projected = address.snapshot?.groupsData?.frame;
  if (address.snapshot?.frame !== undefined && address.snapshot.frame.width > 0) {
    return readPageFrame(address);
  }
  if (projected !== undefined && projected.width > 0) {
    return {
      x: projected.x,
      y: projected.y,
      width: projected.width,
      height: projected.height,
      top: projected.top,
      bottom: projected.bottom,
    };
  }
  const safe = resolveWindowSafeInsets(address);
  const margin = edgeMargin(address.w);
  const left = margin + safe.left;
  const right = margin + safe.right;
  const top = Math.max(sanitizeNonNegative(address.top), safe.top);
  const bottom = Math.max(
    sanitizeNonNegative(address.bottom) + sanitizeNonNegative(address.mini),
    safe.bottom,
  );
  const vpH = address.viewportHeight > 0 ? address.viewportHeight : address.h;
  return {
    x: left,
    y: top,
    width: Math.max(1, sanitizeNonNegative(address.w) - left - right),
    height: Math.max(1, sanitizeNonNegative(vpH) - top),
    top,
    bottom,
  };
}

function parseRouteSignedTag(raw: unknown): string {
  if (typeof raw === 'number' && Number.isSafeInteger(raw)) return String(raw);
  if (typeof raw === 'string' && /^-?\d+$/.test(raw.trim())) return raw.trim();
  return '';
}

function parseRoutePositiveMid(raw: unknown): string {
  if (typeof raw === 'number' && Number.isSafeInteger(raw) && raw > 0) return String(raw);
  if (typeof raw === 'string' && /^\d+$/.test(raw.trim()) && raw.trim() !== '0') {
    return raw.trim();
  }
  return '';
}

export function toGroupsProjection(address: GroupsPageAddress): GroupsProjection {
  const projected = address.snapshot?.groupsData;
  if (projected !== undefined && projected !== null) {
    return projected;
  }
  const snap = address.snapshot;
  const targetMid = parseRoutePositiveMid(address.params?.mid);
  const tagId = parseRouteSignedTag(address.params?.tagId);
  const mode: GroupsMode =
    targetMid.length > 0 ? 'assignment' : tagId.length > 0 ? 'members' : 'list';
  const targetName = typeof address.params?.name === 'string' ? address.params.name.trim() : '';

  return {
    frame: readGroupsFrame(address),
    authenticated: snap?.authenticated === true,
    mode,
    targetMid,
    targetName,
    matchingGroup: false,
    tagId,
    groupName: '',
    total: 0,
    tags: [],
    storedTagIds: [],
    members: [],
    loading: snap?.pending ?? address.loading,
    pending: false,
    appending: false,
    hasMore: snap?.next === true,
    issues: [],
  };
}

function GroupsIssueBanner(
  scope: Scope,
  props: {
    readonly issue: Accessor<LoadIssue>;
    readonly width: Accessor<number>;
    readonly palette: Accessor<ThemePalette>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
    readonly onRetry: () => void;
  },
): LimChild {
  const t = taffy();

  const visual = (): VisualSpec => {
    const p = props.palette();
    return {
      shape: { kind: 'SelfRRect', radius: RADIUS.thumb },
      hit: HitMode.PassThroughSelf,
      underlay: [
        { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
        {
          op: 'shape',
          geometry: { kind: 'SelfRRect', radius: RADIUS.thumb, inset: 0.5 },
          paint: {
            style: 'Stroke',
            strokeWidth: 1,
            color: color4f(p.line),
            antiAlias: true,
          },
        },
      ],
    };
  };

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        gap: { width: t.LengthPercentage.length(10) },
        padding: {
          left: t.LengthPercentage.length(12),
          right: t.LengthPercentage.length(10),
          top: t.LengthPercentage.length(8),
          bottom: t.LengthPercentage.length(8),
        },
        flexShrink: 0,
        size: { width: t.Dimension.length(props.width()) },
      })),
      visual,
    },
    Icon(scope, {
      name: fixed('alert-circle'),
      size: fixed(18),
      color: () => color4f(props.palette().danger),
    }),
    Column(
      scope,
      { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
      Text(scope, {
        text: () => `${props.issue().label}加载失败`,
        fontSize: fixed(13),
        fontWeight: fixed(500),
        color: () => color4f(props.palette().ink),
        maxLines: fixed(1),
        ellipsis: fixed(true),
      }),
      Show({
        when: () => {
          const d = props.issue().detail.trim();
          return d.length > 0 ? d : null;
        },
        children: (detailScope, detailText) =>
          Text(detailScope, {
            text: detailText,
            fontSize: fixed(TYPOGRAPHY.micro),
            fontWeight: fixed(400),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(2),
            ellipsis: fixed(true),
          }),
      }),
    ),
    Button(scope, {
      variant: 'secondary',
      label: fixed('重试'),
      minHitHeight: HIT_TARGET_MIN,
      fontSize: fixed(13),
      pressInScroll: true,
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
      onClick: props.onRetry,
    }),
  );
}

export function GroupsView(scope: Scope, props: GroupsViewProps): LimChild {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));
  const coarse = computed(() => props.coarse?.() === true || props.store.coarse());
  const narrow = computed(() => props.width() <= GROUPS_NARROW_BREAKPOINT);
  const contentWidth = computed(() => Math.max(1, Math.min(GROUPS_MAX_WIDTH, props.frame().width)));
  const leftPad = computed(() =>
    Math.max(
      0,
      props.safeInsets?.().left ?? 0,
      props.frame().x + (props.frame().width - contentWidth()) * 0.5,
    ),
  );
  const rightPad = computed(() =>
    Math.max(0, props.safeInsets?.().right ?? 0, props.width() - leftPad() - contentWidth()),
  );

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

  const showLoginGate = computed<boolean>(() => {
    const data = props.store.data();
    if (data === null) return false;
    return (
      !data.authenticated &&
      !data.loading &&
      data.tags.length === 0 &&
      data.members.length === 0 &&
      initialFailure() === null
    );
  });

  let listCtrl: VirtualListController | null = null;
  let scrollCtrl: ScrollControllerHandle | null = null;
  let lastResetToken = untrack(props.store.scrollResetToken);

  watch(scope, props.store.scrollResetToken, (nextToken) => {
    if (nextToken <= lastResetToken) {
      lastResetToken = nextToken;
      return;
    }
    lastResetToken = nextToken;
    const animated = !untrack(props.reduced);
    if (untrack(props.store.mode) === 'members') {
      listCtrl?.scrollToOffset(0, animated);
    } else if (scrollCtrl !== null) {
      scrollCtrl.scrollTo([0, 0]);
    }
  });

  const renderStatusHeader = (headerScope: Scope): LimChild =>
    Column(
      headerScope,
      {
        width: contentWidth,
        gap: 10,
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Show({
        when: refreshFailure,
        children: (refreshScope) =>
          RetryState(refreshScope, {
            failure: refreshFailure,
            onRetry: () => props.store.retry('refresh'),
            busy: props.store.loading,
            width: contentWidth,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
          }),
      }),
      Show({
        when: () => initialFailure() === null && props.store.issues().length > 0,
        children: (issuesScope) =>
          Column(
            issuesScope,
            {
              width: contentWidth,
              gap: 8,
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            For({
              each: () =>
                props.store.issues().map((issue, idx) => ({
                  key: `${idx}:${issue.label}`,
                  issue,
                })),
              key: (entry) => entry.key,
              children: (rowScope, entry) =>
                GroupsIssueBanner(rowScope, {
                  issue: () => entry().issue,
                  width: contentWidth,
                  palette,
                  reduced: props.reduced,
                  interactions: props.interactions,
                  onRetry: () => props.store.refresh(),
                }),
            }),
          ),
      }),
    );

  const buildStandardScrollBody = (scrollScope: Scope): LimChild => {
    const initialOffset = untrack(props.store.initialScrollY);
    return ScrollView(
      scrollScope,
      {
        axes: 'vertical',
        primary: true,
        width: props.width,
        height: props.viewportHeight,
        ...(initialOffset > 0 ? { initialOffset: [0, initialOffset] as const } : {}),
        onScrollController: (ctrl) => {
          scrollCtrl = ctrl;
          props.onScrollController?.(ctrl);
        },
      },
      Column(
        scrollScope,
        {
          width: props.width,
          padding: computed(() => {
            const safe = props.safeInsets?.();
            return {
              top: Math.max(props.frame().y, safe?.top ?? 0) + 12,
              left: leftPad(),
              right: rightPad(),
              bottom: Math.max(props.frame().bottom, safe?.bottom ?? 0) + 24,
            };
          }),
          gap: 16,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        renderStatusHeader(scrollScope),
        Show({
          when: initialFailure,
          fallback: () =>
            Show({
              when: showLoginGate,
              fallback: () =>
                Show({
                  when: () => props.store.mode() === 'assignment',
                  fallback: (listScope) =>
                    GroupsTagListSection(listScope, {
                      store: props.store,
                      contentWidth,
                      coarse,
                      palette,
                      reduced: props.reduced,
                      interactions: props.interactions,
                    }),
                  children: (assignScope) =>
                    GroupsAssignmentSection(assignScope, {
                      store: props.store,
                      contentWidth,
                      coarse,
                      palette,
                      reduced: props.reduced,
                      interactions: props.interactions,
                    }),
                }),
              children: (gateScope) =>
                Card(
                  gateScope,
                  {
                    palette,
                    width: contentWidth,
                    radius: fixed(RADIUS.card),
                    outlined: fixed(true),
                    style: fixed({ flexShrink: 0 }),
                  },
                  EmptyState(gateScope, {
                    icon: fixed('users'),
                    title: fixed('登录后管理关注分组'),
                    description: fixed('登录后可查看、创建和调整你的关注分组'),
                    actionLabel: fixed('去登录'),
                    onAction: () => props.store.goLogin(),
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                  }),
                ),
            }),
          children: (retryScope) =>
            RetryState(retryScope, {
              failure: initialFailure,
              onRetry: () => props.store.retry('initial'),
              busy: props.store.loading,
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
        }),
      ),
    );
  };

  return Column(
    scope,
    {
      width: props.width,
      height: props.viewportHeight,
      style: fixed({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
      }),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: () => props.store.mode() === 'members' && !showLoginGate(),
      fallback: buildStandardScrollBody,
      children: (membersScope) =>
        GroupsMembersSection(membersScope, {
          store: props.store,
          width: props.width,
          viewportHeight: props.viewportHeight,
          frame: props.frame,
          safeInsets: props.safeInsets,
          coarse,
          contentWidth,
          leftPad,
          rightPad,
          narrow,
          palette,
          reduced: props.reduced,
          interactions: props.interactions,
          initialFailure,
          appendFailure,
          renderStatusHeader,
          onListController: (ctrl) => {
            listCtrl = ctrl;
            props.onListController?.(ctrl);
          },
        }),
    }),
  );
}

export function mountGroupsPage(scope: Scope, ctx: GroupsPageContext): MountedGroupsPage {
  const store = ctx.stores.groups;
  const initial = untrack(ctx.address);
  batch(() => {
    store.sync(toGroupsProjection(initial), normalizeLoadFailure(initial.loadFailure));
  });

  const node = GroupsView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readGroupsFrame(ctx.address()),
    safeInsets: () => resolveWindowSafeInsets(ctx.address()),
    coarse: () => ctx.address().coarse === true || store.coarse(),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });

  return {
    node,
    sync(address: GroupsPageAddress): void {
      batch(() => {
        store.sync(toGroupsProjection(address), normalizeLoadFailure(address.loadFailure));
      });
    },
  };
}
