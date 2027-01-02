import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { IconName } from '../../components/icons/lucide';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  MessageBodyAction,
  MessageChannelId,
  MessageControlProjection,
  MessageItemProjection,
  MessagesProjection,
  MessageUnreadCounts,
} from '../../contracts/messages';
import { emitUiIntent, type UiIntentEmitter } from '../../native/uiIntents';
import { sameArrayBy, sanitizeCount } from '../../utils/collections';
import { formatRelativeTime } from '../../utils/format';
import { channel, channels } from '../inbox';

export type {
  MessageBodyAction,
  MessageChannelId,
  MessageControlProjection,
  MessageItemProjection,
  MessagesProjection,
  MessageUnreadCounts,
};

export interface MessagesStoreDeps {
  readonly emitIntent?: UiIntentEmitter | undefined;
  readonly unread?: (() => MessageUnreadCounts | null) | undefined;
}

export type MessagesStoreInput = MessagesProjection & {
  readonly loadFailure?: LoadFailure | null | undefined;
};

export type MessagesListMode = 'skeleton' | 'error' | 'empty' | 'items';

export interface MessageTabItem {
  readonly id: MessageChannelId;
  readonly label: string;
  readonly dot: boolean;
}

export interface MessageControlView extends MessageControlProjection {
  readonly label: string;
  readonly icon: IconName;
}

export interface MessageItemView extends Omit<MessageItemProjection, 'controls' | 'actorName'> {
  readonly avatarFallback: string;
  readonly timeText: string;
  readonly canOpenBody: boolean;
  readonly controls: readonly MessageControlView[];
}

export interface MessagesStore {
  readonly authenticated: Accessor<boolean>;
  readonly activeTab: Accessor<MessageChannelId>;
  readonly counts: Accessor<MessageUnreadCounts>;
  readonly tabs: Accessor<readonly MessageTabItem[]>;
  readonly isSystemTab: Accessor<boolean>;
  readonly emptyText: Accessor<string>;
  readonly unsupportedNotice: Accessor<boolean>;
  readonly loading: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly appending: Accessor<boolean>;
  readonly hasMore: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly mode: Accessor<MessagesListMode>;
  readonly footerText: Accessor<string>;
  readonly items: Accessor<readonly MessageItemView[]>;
  sync(input: MessagesStoreInput, loadFailure?: LoadFailure | null): void;
  reset(): void;
  retry(phase?: LoadFailurePhase): void;
  openLogin(): void;
  selectTab(tab: MessageChannelId): void;
  dismissNotice(): void;
  openBody(index: number): void;
  openActor(index: number): void;
  openCover(index: number): void;
  triggerControl(index: number, controlIndex: number, itemId?: string): void;
  loadMore(): void;
}

export const EMPTY_UNREAD_COUNTS: MessageUnreadCounts = Object.freeze({
  reply: 0,
  at: 0,
  like: 0,
  system: 0,
});

const EMPTY_RAW_ITEMS: readonly MessageItemProjection[] = Object.freeze([]);
const EMPTY_VIEW_ITEMS: readonly MessageItemView[] = Object.freeze([]);
const EMPTY_OPTIMISTIC_LIKES: ReadonlyMap<string, boolean> = new Map();

function normalizeCounts(raw: MessageUnreadCounts | null | undefined): MessageUnreadCounts {
  if (raw === null || raw === undefined) return EMPTY_UNREAD_COUNTS;
  const reply = sanitizeCount(raw.reply);
  const at = sanitizeCount(raw.at);
  const like = sanitizeCount(raw.like);
  const system = sanitizeCount(raw.system);
  if (reply === 0 && at === 0 && like === 0 && system === 0) {
    return EMPTY_UNREAD_COUNTS;
  }
  return { reply, at, like, system };
}

function sameCounts(a: MessageUnreadCounts, b: MessageUnreadCounts): boolean {
  return a.reply === b.reply && a.at === b.at && a.like === b.like && a.system === b.system;
}

function sameControlProjection(a: MessageControlProjection, b: MessageControlProjection): boolean {
  return a.controlIndex === b.controlIndex && a.kind === b.kind && a.active === b.active;
}

function sameItemProjection(a: MessageItemProjection, b: MessageItemProjection): boolean {
  if (
    a.index !== b.index ||
    a.id !== b.id ||
    a.system !== b.system ||
    a.title !== b.title ||
    a.summary !== b.summary ||
    a.avatarAsset !== b.avatarAsset ||
    a.actorName !== b.actorName ||
    a.thumbAsset !== b.thumbAsset ||
    a.timeMs !== b.timeMs ||
    a.content !== b.content ||
    a.quote !== b.quote ||
    a.canOpenActor !== b.canOpenActor ||
    a.bodyAction !== b.bodyAction ||
    a.canOpenCover !== b.canOpenCover
  ) {
    return false;
  }
  return sameArrayBy(a.controls, b.controls, sameControlProjection);
}

function optimisticLikeKey(
  item: Pick<MessageItemProjection, 'id' | 'index'>,
  controlIndex: number,
): string {
  const key = item.id.length > 0 ? item.id : String(item.index);
  return `${key}:${controlIndex}`;
}

function deriveControlView(
  item: MessageItemProjection,
  ctrl: MessageControlProjection,
  overrides: ReadonlyMap<string, boolean>,
): MessageControlView {
  if (ctrl.kind === 'like') {
    const override = overrides.get(optimisticLikeKey(item, ctrl.controlIndex));
    const active = override !== undefined ? override : ctrl.active;
    return {
      controlIndex: ctrl.controlIndex,
      kind: 'like',
      active,
      label: active ? '已赞' : '赞',
      icon: 'thumb-up',
    };
  }
  return {
    controlIndex: ctrl.controlIndex,
    kind: 'reply',
    active: ctrl.active,
    label: '回复',
    icon: 'message-circle',
  };
}

function deriveItemViews(
  raw: readonly MessageItemProjection[],
  overrides: ReadonlyMap<string, boolean>,
): readonly MessageItemView[] {
  if (raw.length === 0) {
    return EMPTY_VIEW_ITEMS;
  }
  return raw.map((item) => ({
    index: item.index,
    id: item.id,
    system: item.system,
    title: item.system ? item.title.trim() || channel('system').label : item.actorName.trim(),
    summary: item.system ? '' : item.summary,
    avatarAsset: item.avatarAsset,
    avatarFallback: Array.from(item.actorName.trim())[0]?.toUpperCase() || 'B',
    thumbAsset: item.thumbAsset,
    timeMs: item.timeMs,
    timeText: formatRelativeTime(item.timeMs),
    content: item.content,
    quote: item.system ? '' : item.quote,
    canOpenActor: item.canOpenActor,
    bodyAction: item.bodyAction,
    canOpenBody: item.bodyAction !== 'none',
    canOpenCover: item.canOpenCover,
    controls: item.controls.map((ctrl) => deriveControlView(item, ctrl, overrides)),
  }));
}

export function createMessagesStore(
  deps?: MessagesStoreDeps | UiIntentEmitter,
  initial?: MessagesStoreInput,
  initialLoadFailure?: LoadFailure | null,
): MessagesStore {
  const emitIntent: UiIntentEmitter =
    typeof deps === 'function' ? deps : (deps?.emitIntent ?? emitUiIntent);
  const unreadAccessor = typeof deps === 'function' ? undefined : deps?.unread;

  const authenticated = signal(false);
  const activeTab = signal<MessageChannelId>('reply');
  const syncedCounts = signal<MessageUnreadCounts>(EMPTY_UNREAD_COUNTS);
  const unsupportedNotice = signal(false);
  const loading = signal(false);
  const pending = signal(false);
  const appending = signal(false);
  const hasMore = signal(false);
  const coarse = signal(false);
  const loadFailure = signal<LoadFailure | null>(null);
  const rawItems = signal<readonly MessageItemProjection[]>(EMPTY_RAW_ITEMS);
  const optimisticLikes = signal<ReadonlyMap<string, boolean>>(EMPTY_OPTIMISTIC_LIKES);
  let appendInFlight = false;

  const counts = computed<MessageUnreadCounts>((prev) => {
    const live = unreadAccessor?.();
    const next = live !== null && live !== undefined ? normalizeCounts(live) : syncedCounts();
    if (prev !== undefined && sameCounts(prev, next)) {
      return prev;
    }
    return next;
  });

  const isSystemTab = computed<boolean>(() => activeTab() === 'system');
  const emptyText = computed<string>(() => channel(activeTab()).empty);

  const tabs = computed<readonly MessageTabItem[]>(() => {
    const current = activeTab();
    const unread = counts();
    return channels.map(({ id, label }) => ({
      id,
      label,
      dot: id !== current && unread[id] > 0,
    }));
  });

  const items = computed<readonly MessageItemView[]>(() =>
    deriveItemViews(rawItems(), optimisticLikes()),
  );

  const mode = computed<MessagesListMode>(() => {
    if (items().length > 0) return 'items';
    if (loadFailure()?.phase === 'initial') return 'error';
    return loading() ? 'skeleton' : 'empty';
  });

  const footerText = computed<string>(() => {
    if (appending()) return '正在加载…';
    if (loadFailure()?.phase === 'append') return '';
    if (!hasMore()) return '已浏览全部消息';
    return '';
  });

  function sync(input: MessagesStoreInput, explicitFailure?: LoadFailure | null): void {
    const nextAuth = Boolean(input.authenticated);
    const nextTab = channel(input.tab).id;
    const nextCounts = normalizeCounts(input.counts);
    const nextLoading = Boolean(input.loading);
    const nextPending = Boolean(input.pending);
    const nextAppending = Boolean(input.appending);
    const nextHasMore = Boolean(input.hasMore);
    const nextCoarse = Boolean(input.coarse);
    const nextLoadFailure = normalizeLoadFailure(
      explicitFailure !== undefined ? explicitFailure : input.loadFailure,
    );
    const nextItems = input.items;
    const tabChanged = untrack(activeTab) !== nextTab;

    appendInFlight = false;

    batch(() => {
      if (untrack(optimisticLikes).size > 0) {
        optimisticLikes(EMPTY_OPTIMISTIC_LIKES);
      }
      if ((tabChanged || !nextAuth) && untrack(unsupportedNotice)) {
        unsupportedNotice(false);
      }
      if (untrack(authenticated) !== nextAuth) authenticated(nextAuth);
      if (tabChanged) activeTab(nextTab);
      if (!sameCounts(untrack(syncedCounts), nextCounts)) syncedCounts(nextCounts);
      if (untrack(loading) !== nextLoading) loading(nextLoading);
      if (untrack(pending) !== nextPending) pending(nextPending);
      if (untrack(appending) !== nextAppending) appending(nextAppending);
      if (untrack(hasMore) !== nextHasMore) hasMore(nextHasMore);
      if (untrack(coarse) !== nextCoarse) coarse(nextCoarse);
      if (!sameLoadFailure(untrack(loadFailure), nextLoadFailure)) {
        loadFailure(nextLoadFailure);
      }
      if (!sameArrayBy(untrack(rawItems), nextItems, sameItemProjection)) {
        rawItems(nextItems.length === 0 ? EMPTY_RAW_ITEMS : nextItems.slice());
      }
    });
  }

  function reset(): void {
    appendInFlight = false;
    batch(() => {
      if (untrack(authenticated)) authenticated(false);
      if (untrack(activeTab) !== 'reply') activeTab('reply');
      if (!sameCounts(untrack(syncedCounts), EMPTY_UNREAD_COUNTS)) {
        syncedCounts(EMPTY_UNREAD_COUNTS);
      }
      if (untrack(unsupportedNotice)) unsupportedNotice(false);
      if (untrack(loading)) loading(false);
      if (untrack(pending)) pending(false);
      if (untrack(appending)) appending(false);
      if (untrack(hasMore)) hasMore(false);
      if (untrack(coarse)) coarse(false);
      if (untrack(loadFailure) !== null) loadFailure(null);
      if (untrack(rawItems).length > 0) rawItems(EMPTY_RAW_ITEMS);
      if (untrack(optimisticLikes).size > 0) optimisticLikes(EMPTY_OPTIMISTIC_LIKES);
    });
  }

  function retry(phase?: LoadFailurePhase): void {
    const resolvedPhase = phase ?? untrack(loadFailure)?.phase;
    if (resolvedPhase !== undefined) {
      emitIntent({ kind: 'retry', phase: resolvedPhase });
    } else {
      emitIntent({ kind: 'retry' });
    }
  }

  function openLogin(): void {
    emitIntent({ kind: 'go', route: 'login' });
  }

  function selectTab(tab: MessageChannelId): void {
    const target = channel(tab).id;
    if (target === untrack(activeTab)) {
      return;
    }
    if (untrack(unsupportedNotice)) {
      unsupportedNotice(false);
    }
    emitIntent({ kind: 'replace', route: 'messages', params: { tab: target } });
  }

  function dismissNotice(): void {
    if (untrack(unsupportedNotice)) {
      unsupportedNotice(false);
    }
  }

  function findItem(index: number): MessageItemView | undefined {
    const list = untrack(items);
    return list.find((entry) => entry.index === index);
  }

  function openBody(index: number): void {
    const item = findItem(index);
    if (item === undefined || item.bodyAction === 'none') {
      return;
    }
    if (item.bodyAction === 'unsupported') {
      if (!untrack(unsupportedNotice)) {
        unsupportedNotice(true);
      }
      return;
    }
    emitIntent({ kind: 'messageAction', op: 'body', index: item.index });
  }

  function openActor(index: number): void {
    const item = findItem(index);
    if (item === undefined || item.system || !item.canOpenActor) {
      return;
    }
    emitIntent({ kind: 'messageAction', op: 'actor', index: item.index });
  }

  function openCover(index: number): void {
    const item = findItem(index);
    if (item === undefined || item.system || !item.canOpenCover) {
      return;
    }
    emitIntent({ kind: 'messageAction', op: 'cover', index: item.index });
  }

  function triggerControl(index: number, controlIndex: number, itemId?: string): void {
    if (untrack(pending)) {
      return;
    }
    const explicitId = itemId?.trim() ?? '';
    const item =
      explicitId.length > 0
        ? untrack(items).find((entry) => entry.id === explicitId)
        : findItem(index);
    if (item === undefined) {
      return;
    }
    const control = item.controls.find((c) => c.controlIndex === controlIndex);
    if (control === undefined) {
      return;
    }
    const stableId = (explicitId.length > 0 ? explicitId : item.id).trim();
    if (stableId.length === 0) {
      return;
    }
    emitIntent({
      kind: 'messageAction',
      op: 'control',
      itemId: stableId,
      controlIndex: control.controlIndex,
    });
    if (control.kind === 'like') {
      const nextOverrides = new Map(untrack(optimisticLikes));
      nextOverrides.set(optimisticLikeKey(item, control.controlIndex), !control.active);
      optimisticLikes(nextOverrides);
    }
  }

  function loadMore(): void {
    if (
      appendInFlight ||
      !untrack(authenticated) ||
      !untrack(hasMore) ||
      untrack(loading) ||
      untrack(appending) ||
      untrack(pending) ||
      untrack(loadFailure)?.phase === 'append' ||
      untrack(rawItems).length === 0
    ) {
      return;
    }
    appendInFlight = true;
    emitIntent({ kind: 'run', command: 'ui.append' });
  }

  if (initial !== undefined) {
    sync(initial, initialLoadFailure);
  } else if (initialLoadFailure !== undefined) {
    const normalized = normalizeLoadFailure(initialLoadFailure);
    if (normalized !== null) {
      loadFailure(normalized);
    }
  }

  return {
    authenticated,
    activeTab,
    counts,
    tabs,
    isSystemTab,
    emptyText,
    unsupportedNotice,
    loading,
    pending,
    appending,
    hasMore,
    coarse,
    loadFailure,
    mode,
    footerText,
    items,
    sync,
    reset,
    retry,
    openLogin,
    selectTab,
    dismissNotice,
    openBody,
    openActor,
    openCover,
    triggerControl,
    loadMore,
  };
}
