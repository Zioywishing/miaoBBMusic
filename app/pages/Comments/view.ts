/**
 * Pure-TS Signals `Comments` standalone route view (`mountCommentsPage`).
 *
 * Consumes singleton `ctx.stores.discussion` and `ctx.stores.overlay` without
 * instantiating any local store.
 */

import { contentFrame } from '../../components/ContentFrame';
import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import {
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, type InteractionRegistry } from '@lim/signals-widgets';
import { Column, IconActionButton, RetryState, Text } from '../../components';
import { emitUiIntent } from '../../native/uiIntents';
import type { DiscussionProjection } from '../../contracts/discussion';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import type { PageInput } from '../../contracts/sections';
import { resolveWindowSafeInsets, type WindowSafeInsets } from '../../contracts/window';
import { CommentListPanel } from '../../features/discussion/CommentListPanel';
import { openCommentComposer } from '../../features/discussion/CommentComposer';
import { CommentThreadPanel } from '../../features/discussion/CommentThreadPanel';
import { canonicalCommentDraftKey, type DiscussionStore } from '../../stores/discussion';
import type { DomainStores } from '../../stores/domains';
import type { TsOverlayStore } from '../../stores/overlay';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  SPACING,
  color4f,
  resolvePalette,
} from '../../theme/tokens';

export const COMMENTS_MAX_RAIL_WIDTH = 780;

export type CommentsPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface CommentsPageContext {
  readonly address: Accessor<CommentsPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'discussion' | 'overlay'>;
}

export interface MountedCommentsPage {
  readonly node: LimChild;
  readonly sync: (address: CommentsPageAddress) => void;
}

export interface CommentsViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<PageFrame>;
  readonly safeInsets?: Accessor<WindowSafeInsets> | undefined;
  readonly coarse: Accessor<boolean>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: DiscussionStore;
  readonly overlay: TsOverlayStore;
  readonly interactions: InteractionRegistry;
}

function commentsLayout(address: CommentsPageAddress) {
  const projected = address.snapshot?.commentsData?.frame;
  const snapFrame = address.snapshot?.frame;
  const src =
    snapFrame !== undefined && snapFrame.width > 0
      ? snapFrame
      : projected !== undefined && projected.width > 0
        ? projected
        : null;

  const safe = resolveWindowSafeInsets(address);
  const top = Math.max(safe.top, src?.top ?? 0);
  const bottom = Math.max(safe.bottom, src?.bottom ?? 0);
  const {
    leftPad: x,
    rightPad,
    contentWidth: railW,
  } = contentFrame(address.w, src ?? { x: 0, width: address.w }, COMMENTS_MAX_RAIL_WIDTH, safe);
  const y = Math.max(src?.y ?? 0, top);
  const vpH = address.viewportHeight > 0 ? address.viewportHeight : address.h;
  const height = Math.max(1, vpH - y - bottom);

  return {
    frame: { x, y, width: railW, height, top, bottom },
    insets: { ...safe, left: x, right: rightPad },
  };
}

export function resolveCommentsFrame(address: CommentsPageAddress): PageFrame {
  return commentsLayout(address).frame;
}

export function toDiscussionProjection(address: CommentsPageAddress): DiscussionProjection {
  const frame = resolveCommentsFrame(address);
  const projected = address.snapshot?.commentsData;
  if (projected !== undefined && projected !== null) {
    return {
      ...projected,
      frame,
    };
  }

  const snap = address.snapshot;
  const rawSort = address.params?.sort ?? address.params?.commentSort;
  return {
    frame,
    targetKey: 'comments',
    authenticated: snap?.authenticated === true,
    showCommentBadges: false,
    sort: rawSort === 'time' ? 'time' : 'hot',
    total: 0,
    closed: false,
    commentsError: null,
    commentsMoreError: null,
    pinned: null,
    items: [],
    loading: snap?.pending ?? address.loading,
    pending: false,
    appending: false,
    hasMore: snap?.next === true,
    focused: null,
    thread: null,
    emotes: {
      packages: [],
      recent: [],
      loading: false,
      error: false,
    },
    postStatus: 'idle',
    postSeq: 0,
    issues: [],
  };
}

export function CommentsView(scope: Scope, props: CommentsViewProps): LimChild {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));
  const narrow = computed(() => props.width() <= NARROW_BREAKPOINT);
  const railWidth = computed(() => Math.max(1, props.frame().width));
  const inThread = computed(() => props.store.data()?.thread !== null);

  const tryOpenAutoReply = (): void => {
    const ar = props.store.consumeAutoReply();
    if (ar === null) return;
    const base = untrack(props.store.data)?.targetKey ?? '';
    openCommentComposer({
      overlay: props.overlay,
      store: props.store,
      target: {
        targetKey: canonicalCommentDraftKey(base, ar.rootRpid, ar.parentRpid),
        ...(ar.rootRpid.length > 0 ? { rootRpid: ar.rootRpid } : {}),
        ...(ar.parentRpid.length > 0 ? { parentRpid: ar.parentRpid } : {}),
        ...(ar.replyToName.length > 0 ? { replyToName: ar.replyToName } : {}),
        ...(ar.quote.length > 0 ? { quote: ar.quote } : {}),
      },
      palette,
      reduced: props.reduced,
      coarse: props.coarse,
      interactions: props.interactions,
    });
  };

  watch(scope, () => props.store.data()?.autoReply?.seq ?? 0, tryOpenAutoReply);
  tryOpenAutoReply();

  const initialFailure = computed<LoadFailure | null>(() => {
    const f = props.loadFailure();
    if (f === null || f.phase !== 'initial') return null;
    const d = props.store.data();
    if (d !== null && (d.items.length > 0 || d.pinned !== null)) return null;
    return f;
  });

  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = props.loadFailure();
    return f !== null && f.phase === 'refresh' ? f : null;
  });

  const appendFailure = computed<LoadFailure | null>(() => {
    const f = props.loadFailure();
    return f !== null && f.phase === 'append' ? f : null;
  });

  return LimNode(
    {
      style: computed<TaffyStyle>(() => {
        const f = props.frame();
        const safe = props.safeInsets?.() ?? {
          top: f.top,
          right: 0,
          bottom: f.bottom,
          left: 0,
        };
        return {
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          alignItems: t.AlignItems.Center,
          size: {
            width: t.Dimension.length(Math.max(1, props.width())),
            height: t.Dimension.length(Math.max(1, props.viewportHeight())),
          },
          padding: {
            top: t.LengthPercentage.length(Math.max(0, f.y)),
            right: t.LengthPercentage.length(Math.max(0, safe.right)),
            bottom: t.LengthPercentage.length(Math.max(0, f.bottom)),
            left: t.LengthPercentage.length(Math.max(0, safe.left)),
          },
        };
      }),
      visual: () => ({
        hit: HitMode.PassThroughSelf,
        underlay: [{ op: 'shape', paint: { color: color4f(palette().bg), antiAlias: true } }],
      }),
    },
    LimNode(
      {
        style: () => ({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Row,
          alignItems: t.AlignItems.Center,
          flexShrink: 0,
          gap: { width: t.LengthPercentage.length(8), height: t.LengthPercentage.length(0) },
          padding: {
            left: t.LengthPercentage.length(12),
            right: t.LengthPercentage.length(12),
            top: t.LengthPercentage.length(4),
            bottom: t.LengthPercentage.length(4),
          },
          size: {
            width: t.Dimension.length(railWidth()),
            height: t.Dimension.length(52),
          },
        }),
        visual: () => ({
          hit: HitMode.Auto,
          underlay: [{ op: 'shape', paint: { color: color4f(palette().bg), antiAlias: false } }],
        }),
      },
      IconActionButton(scope, {
        icon: fixed('back'),
        size: fixed(HIT_TARGET_MIN),
        visualSize: fixed(38),
        tone: fixed('ghost'),
        label: fixed('返回'),
        palette,
        reduced: props.reduced,
        interactions: props.interactions,
        pressInScroll: false,
        onClick: () => emitUiIntent({ kind: 'back' }),
      }),
      Text(scope, {
        text: fixed('评论'),
        fontSize: fixed(16),
        fontWeight: fixed(600),
        color: () => color4f(palette().ink),
        maxLines: fixed(1),
        ellipsis: fixed(true),
        a11yRole: fixed(A11yRole.Heading),
        a11yLevel: fixed(1),
        style: fixed({ flexGrow: 1, flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
      }),
    ),
    Column(
      scope,
      {
        width: railWidth,
        grow: 1,
        shrink: 1,
        minHeight: 0,
        visual: () => ({
          hit: HitMode.PassThroughSelf,
          underlay: [
            { op: 'shape', paint: { color: color4f(palette().surface), antiAlias: true } },
          ],
        }),
      },
      Show({
        when: () => refreshFailure() !== null,
        children: (bannerScope) =>
          Column(
            bannerScope,
            {
              width: '100%',
              padding: { left: SPACING.lg, right: SPACING.lg, top: SPACING.sm },
            },
            RetryState(bannerScope, {
              failure: refreshFailure,
              onRetry: () => props.store.refresh(),
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
          ),
      }),
      Show({
        when: () => initialFailure() !== null,
        fallback: (_contentScope) =>
          Show({
            when: inThread,
            fallback: (listScope) =>
              CommentListPanel(listScope, {
                store: props.store,
                overlay: props.overlay,
                width: railWidth,
                height: () => Math.max(120, props.frame().height - 52),
                narrow,
                coarse: props.coarse,
                palette,
                reduced: props.reduced,
                interactions: props.interactions,
                embedded: false,
                showComposerBar: true,
              }),
            children: (threadScope) =>
              CommentThreadPanel(threadScope, {
                store: props.store,
                overlay: props.overlay,
                width: railWidth,
                height: () => Math.max(120, props.frame().height - 52),
                coarse: props.coarse,
                palette,
                reduced: props.reduced,
                interactions: props.interactions,
              }),
          }),
        children: (failScope) =>
          Column(
            failScope,
            {
              width: '100%',
              padding: { left: SPACING.lg, right: SPACING.lg },
            },
            RetryState(failScope, {
              failure: initialFailure,
              onRetry: () => props.store.refresh(),
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
          ),
      }),
      Show({
        when: () => appendFailure() !== null,
        children: (appendScope) =>
          RetryState(appendScope, {
            failure: appendFailure,
            onRetry: () => props.store.loadMore(),
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
      }),
    ),
  );
}

export function mountCommentsPage(scope: Scope, ctx: CommentsPageContext): MountedCommentsPage {
  const store = ctx.stores.discussion;
  const overlay = ctx.stores.overlay;
  const initial = untrack(ctx.address);
  store.sync(toDiscussionProjection(initial));

  const layout = computed(() => commentsLayout(ctx.address()));
  const node = CommentsView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () =>
      ctx.address().viewportHeight > 0 ? ctx.address().viewportHeight : ctx.address().h,
    frame: () => layout().frame,
    safeInsets: () => layout().insets,
    coarse: () => ctx.address().coarse === true,
    loadFailure: () => normalizeLoadFailure(ctx.address().loadFailure),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    overlay,
    interactions: ctx.interactions,
  });

  return {
    node,
    sync(address: CommentsPageAddress) {
      store.sync(toDiscussionProjection(address));
    },
  };
}
