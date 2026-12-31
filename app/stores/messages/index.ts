import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  MessageChannelId,
  MessageControlProjection,
  MessageItemProjection,
  MessagesProjection,
  MessageUnreadCounts,
} from '../../contracts/m2';
import { emitUiIntent, type UiIntentEmitter } from '../../native/uiIntents';
import { channel, channels } from '../inbox';

export type {
  MessageChannelId,
  MessageControlProjection,
  MessageItemProjection,
  MessagesProjection,
  MessageUnreadCounts,
};

export type MessagesStoreInput = MessagesProjection & {
  readonly loadFailure?: LoadFailure | null | undefined;
};

export type MessagesListMode = 'skeleton' | 'error' | 'empty' | 'items';

export interface MessageTabItem {
  readonly id: MessageChannelId;
  readonly label: string;
  readonly dot: boolean;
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
  readonly items: Accessor<readonly MessageItemProjection[]>;
  sync(input: MessagesStoreInput, loadFailure?: LoadFailure | null): void;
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

const EMPTY_ITEMS: readonly MessageItemProjection[] = Object.freeze([]);
const EMPTY_OPTIMISTIC_LIKES: ReadonlyMap<string, boolean> = new Map();

function sanitizeCount(value: number | undefined): number {
  if (typeof value !== 'number' || !Number.isFinite(value) || value <= 0) {
    return 0;
  }
  return Math.floor(value);
}

function normalizeCounts(raw: MessageUnreadCounts | undefined): MessageUnreadCounts {
  if (raw === undefined) return EMPTY_UNREAD_COUNTS;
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

function sameControl(a: MessageControlProjection, b: MessageControlProjection): boolean {
  return (
    a.controlIndex === b.controlIndex &&
    a.kind === b.kind &&
    a.label === b.label &&
    a.icon === b.icon &&
    a.active === b.active
  );
}

function sameItem(a: MessageItemProjection, b: MessageItemProjection): boolean {
  if (
    a.index !== b.index ||
    a.id !== b.id ||
    a.system !== b.system ||
    a.title !== b.title ||
    a.summary !== b.summary ||
    a.avatarAsset !== b.avatarAsset ||
    a.avatarFallback !== b.avatarFallback ||
    a.thumbAsset !== b.thumbAsset ||
    a.timeText !== b.timeText ||
    a.content !== b.content ||
    a.quote !== b.quote ||
    a.canOpenActor !== b.canOpenActor ||
    a.canOpenBody !== b.canOpenBody ||
    a.canOpenCover !== b.canOpenCover ||
    a.controls.length !== b.controls.length
  ) {
    return false;
  }
  for (let i = 0; i < a.controls.length; i++) {
    const left = a.controls[i];
    const right = b.controls[i];
    if (left === undefined || right === undefined || !sameControl(left, right)) {
      return false;
    }
  }
  return true;
}

function sameItemList(
  a: readonly MessageItemProjection[],
  b: readonly MessageItemProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (left === undefined || right === undefined || !sameItem(left, right)) {
      return false;
    }
  }
  return true;
}

function optimisticLikeKey(
  item: Pick<MessageItemProjection, 'id' | 'index'>,
  controlIndex: number,
): string {
  const key = item.id.length > 0 ? item.id : String(item.index);
  return `${key}:${controlIndex}`;
}

function resolveOptimisticLikeLabel(currentLabel: string, nextActive: boolean): string {
  if (nextActive) {
    return currentLabel === '' || currentLabel === '赞' ? '已赞' : currentLabel;
  }
  return currentLabel === '' || currentLabel === '已赞' ? '赞' : currentLabel;
}

function applyOptimisticLikes(
  raw: readonly MessageItemProjection[],
  overrides: ReadonlyMap<string, boolean>,
): readonly MessageItemProjection[] {
  if (overrides.size === 0 || raw.length === 0) {
    return raw;
  }

  let changed = false;
  const nextItems = raw.map((item) => {
    if (item.controls.length === 0) return item;
    let itemChanged = false;
    const nextControls = item.controls.map((ctrl) => {
      if (ctrl.kind !== 'like') return ctrl;
      const override = overrides.get(optimisticLikeKey(item, ctrl.controlIndex));
      if (override === undefined || override === ctrl.active) return ctrl;
      itemChanged = true;
      return {
        ...ctrl,
        active: override,
        label: resolveOptimisticLikeLabel(ctrl.label, override),
      };
    });
    if (!itemChanged) return item;
    changed = true;
    return {
      ...item,
      controls: nextControls,
    };
  });

  return changed ? nextItems : raw;
}

export function createMessagesStore(
  emitIntent: UiIntentEmitter = emitUiIntent,
  initial?: MessagesStoreInput,
  initialLoadFailure?: LoadFailure | null,
): MessagesStore {
  const authenticated = signal(false);
  const activeTab = signal<MessageChannelId>('reply');
  const counts = signal<MessageUnreadCounts>(EMPTY_UNREAD_COUNTS);
  const unsupportedNotice = signal(false);
  const loading = signal(false);
  const pending = signal(false);
  const appending = signal(false);
  const hasMore = signal(false);
  const coarse = signal(false);
  const loadFailure = signal<LoadFailure | null>(null);
  const rawItems = signal<readonly MessageItemProjection[]>(EMPTY_ITEMS);
  const optimisticLikes = signal<ReadonlyMap<string, boolean>>(EMPTY_OPTIMISTIC_LIKES);
  let appendInFlight = false;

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

  const items = computed<readonly MessageItemProjection[]>(() =>
    applyOptimisticLikes(rawItems(), optimisticLikes()),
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
    const nextNotice = Boolean(input.unsupportedNotice);
    const nextLoading = Boolean(input.loading);
    const nextPending = Boolean(input.pending);
    const nextAppending = Boolean(input.appending);
    const nextHasMore = Boolean(input.hasMore);
    const nextCoarse = Boolean(input.coarse);
    const nextLoadFailure = normalizeLoadFailure(
      explicitFailure !== undefined ? explicitFailure : input.loadFailure,
    );
    const nextItems = input.items;

    appendInFlight = false;

    batch(() => {
      if (untrack(optimisticLikes).size > 0) {
        optimisticLikes(EMPTY_OPTIMISTIC_LIKES);
      }
      if (untrack(authenticated) !== nextAuth) authenticated(nextAuth);
      if (untrack(activeTab) !== nextTab) activeTab(nextTab);
      if (!sameCounts(untrack(counts), nextCounts)) counts(nextCounts);
      if (untrack(unsupportedNotice) !== nextNotice) unsupportedNotice(nextNotice);
      if (untrack(loading) !== nextLoading) loading(nextLoading);
      if (untrack(pending) !== nextPending) pending(nextPending);
      if (untrack(appending) !== nextAppending) appending(nextAppending);
      if (untrack(hasMore) !== nextHasMore) hasMore(nextHasMore);
      if (untrack(coarse) !== nextCoarse) coarse(nextCoarse);
      if (!sameLoadFailure(untrack(loadFailure), nextLoadFailure)) {
        loadFailure(nextLoadFailure);
      }
      if (!sameItemList(untrack(rawItems), nextItems)) {
        rawItems(nextItems.length === 0 ? EMPTY_ITEMS : nextItems.slice());
      }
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
    emitIntent({ kind: 'replace', route: 'messages', params: { tab: target } });
  }

  function dismissNotice(): void {
    if (!untrack(unsupportedNotice)) {
      return;
    }
    emitIntent({ kind: 'messageAction', op: 'dismissNotice' });
  }

  function findItem(index: number): MessageItemProjection | undefined {
    const list = untrack(items);
    return list.find((entry) => entry.index === index);
  }

  function openBody(index: number): void {
    const item = findItem(index);
    if (item === undefined || !item.canOpenBody) {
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
    const item =
      itemId !== undefined && itemId.length > 0
        ? untrack(items).find((entry) => entry.id === itemId)
        : findItem(index);
    if (item === undefined) {
      return;
    }
    const control = item.controls.find((c) => c.controlIndex === controlIndex);
    if (control === undefined) {
      return;
    }
    const stableId = itemId !== undefined && itemId.length > 0 ? itemId : item.id;
    emitIntent({
      kind: 'messageAction',
      op: 'control',
      index: item.index,
      controlIndex: control.controlIndex,
      ...(stableId.length > 0 ? { itemId: stableId } : {}),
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
