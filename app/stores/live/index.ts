/**
 * Application-scoped domain store for the `Live` directory & live room chat page.
 *
 * Strictly unidirectional data flow:
 * - Private Signals own projected host state, loadFailure, chat draft, smart auto-scroll
 *   pinning, unread message counter, expanded parent area ID, and room description toggle.
 * - Exposed state consists exclusively of read-only Accessor / computed views.
 * - All host actions dispatch typed `LiveActionIntent` / navigation intents via `emitUiIntent`.
 */

import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type {
  LiveChatMessageItem,
  LiveDirectoryProjection,
  LiveDirectoryTab,
  LiveProjection,
  LiveRoomDetailProjection,
} from '../../contracts/live';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type { DrawerSectionId } from '../../contracts/drawer';
import type { PlayerStageProjection } from '../../contracts/player';
import {
  UI_INTENT_LIMITS,
  countUnicodeChars,
  emitUiIntent,
  isUiIntentEmitResult,
  type UiIntentEmitResult,
  type UiIntentEmitter,
  type PlayerActionIntent,
  type AnchorBoxTuple,
} from '../../native/uiIntents';
import { sanitizeCount, sanitizeNonNegative } from '../../utils/collections';

export type LiveDanmakuSendResult =
  | UiIntentEmitResult
  | { readonly ok: false; readonly code: 'EMPTY' | 'UNAUTHENTICATED' | 'OFFLINE' | 'SENDING' };

export interface LiveStoreDeps {
  readonly emitIntent?: UiIntentEmitter | undefined;
}

export interface LiveStore {
  readonly projection: Accessor<LiveProjection | null>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly mode: Accessor<'directory' | 'room'>;
  readonly loading: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly fullscreen: Accessor<boolean>;
  readonly directory: Accessor<LiveDirectoryProjection | null>;
  readonly room: Accessor<LiveRoomDetailProjection | null>;
  readonly stage: Accessor<PlayerStageProjection | null>;
  readonly initialScrollY: Accessor<number>;
  readonly scrollResetToken: Accessor<number>;
  readonly chatDraft: Accessor<string>;
  readonly chatDraftError: Accessor<string | null>;
  readonly autoScroll: Accessor<boolean>;
  readonly unreadCount: Accessor<number>;
  readonly jumpToBottomToken: Accessor<number>;
  readonly expandedParentId: Accessor<string>;
  readonly descriptionExpanded: Accessor<boolean>;
  sync(next: LiveProjection | null | undefined, loadFailure?: LoadFailure | null): void;
  setChatDraft(value: string): void;
  setAutoScroll(enabled: boolean): void;
  jumpToBottom(): void;
  setExpandedParentId(parentId: string): void;
  toggleDescriptionExpanded(): void;
  selectTab(tab: LiveDirectoryTab): void;
  selectArea(parentAreaId: string, areaId: string): void;
  openRoom(roomId: number | string): void;
  openAuthor(mid: string): void;
  followAnchor(mid: string, follow: boolean): void;
  sendDanmaku(rawMsg?: string): LiveDanmakuSendResult;
  selectQuality(quality: number): void;
  selectLine(index: number): void;
  toggleDanmaku(): void;
  refresh(): void;
  loadMore(): void;
  retry(phase?: LoadFailurePhase): void;
  goLogin(): void;
  openDrawer(section: DrawerSectionId, anchor?: AnchorBoxTuple | null): void;
  playerAction(intent: PlayerActionIntent): void;
  back(): void;
  reset(): void;
}

function isPositiveDecimalDigits(raw: string): boolean {
  if (raw.length === 0 || raw === '0') return false;
  for (let i = 0; i < raw.length; i++) {
    const code = raw.charCodeAt(i);
    if (code < 48 || code > 57) return false;
  }
  return true;
}

function parsePositiveSafeInt(raw: number | string): number | null {
  if (typeof raw === 'number') {
    return Number.isSafeInteger(raw) && raw > 0 ? raw : null;
  }
  const trimmed = raw.trim();
  if (!isPositiveDecimalDigits(trimmed)) return null;
  const parsed = Number(trimmed);
  return Number.isSafeInteger(parsed) && parsed > 0 ? parsed : null;
}

function countNewlyArrivedMessages(
  prevTailId: string,
  prevCount: number,
  nextMessages: readonly LiveChatMessageItem[],
): number {
  if (nextMessages.length === 0) return 0;
  if (prevTailId.length === 0) return prevCount === 0 ? nextMessages.length : 0;
  for (let i = nextMessages.length - 1; i >= 0; i--) {
    if (nextMessages[i]?.id === prevTailId) {
      return nextMessages.length - 1 - i;
    }
  }
  return nextMessages.length;
}

function roomPresentation<
  T extends { isLive: boolean; liveStatus: number; areaName: string; cateName: string },
>(room: T): T {
  const areaName = room.areaName.trim() || room.cateName.trim();
  const isLive = room.liveStatus === 1 || room.isLive;
  return areaName === room.areaName && isLive === room.isLive
    ? room
    : { ...room, areaName, isLive };
}

export function createLiveStore(deps?: LiveStoreDeps): LiveStore {
  const emitIntent: UiIntentEmitter = deps?.emitIntent ?? emitUiIntent;

  const projectionSig = signal<LiveProjection | null>(null);
  const loadFailureSig = signal<LoadFailure | null>(null);
  const chatDraftSig = signal('');
  const chatDraftErrorSig = signal<string | null>(null);
  const autoScrollSig = signal(true);
  const unreadCountSig = signal(0);
  const jumpToBottomTokenSig = signal(0);
  const expandedParentIdSig = signal('');
  const descriptionExpandedSig = signal(false);

  let loadMoreInFlight = false;
  let trackedRoomId = '';
  let lastMessageTailId = '';
  let lastMessageCount = 0;
  let lastSyncedParentId = '0';

  const projection: Accessor<LiveProjection | null> = () => projectionSig();
  const loadFailure: Accessor<LoadFailure | null> = () => loadFailureSig();
  const mode = computed<'directory' | 'room'>(() => projectionSig()?.mode ?? 'directory');
  const loading = computed<boolean>(() => projectionSig()?.loading === true);
  const pending = computed<boolean>(() => projectionSig()?.pending === true);
  const coarse = computed<boolean>(() => projectionSig()?.coarse === true);
  const fullscreen = computed<boolean>(() => projectionSig()?.fullscreen === true);
  const directory = computed<LiveDirectoryProjection | null>(() => {
    const raw = projectionSig()?.directory;
    return raw ? { ...raw, rooms: raw.rooms.map(roomPresentation) } : null;
  });
  const room = computed<LiveRoomDetailProjection | null>(() => {
    const raw = projectionSig()?.room;
    return raw ? roomPresentation(raw) : null;
  });
  const stage = computed<PlayerStageProjection | null>(() => projectionSig()?.stage ?? null);
  const initialScrollY = computed<number>(() =>
    sanitizeNonNegative(projectionSig()?.initialScrollY),
  );
  const scrollResetToken = computed<number>(() => sanitizeCount(projectionSig()?.scrollResetToken));

  function sync(next: LiveProjection | null | undefined, explicitFailure?: LoadFailure | null) {
    const normalizedNext = next ?? null;
    const normalizedFailure =
      explicitFailure !== undefined
        ? normalizeLoadFailure(explicitFailure)
        : normalizeLoadFailure(normalizedNext?.loadFailure);
    loadMoreInFlight = false;

    batch(() => {
      if (untrack(projectionSig) !== normalizedNext) {
        projectionSig(normalizedNext);
      }
      if (!sameLoadFailure(untrack(loadFailureSig), normalizedFailure)) {
        loadFailureSig(normalizedFailure);
      }

      if (normalizedNext === null) {
        trackedRoomId = '';
        lastMessageTailId = '';
        lastMessageCount = 0;
        lastSyncedParentId = '0';
        return;
      }

      if (normalizedNext.mode === 'directory') {
        if (trackedRoomId.length > 0) {
          trackedRoomId = '';
          lastMessageTailId = '';
          lastMessageCount = 0;
          chatDraftSig('');
          chatDraftErrorSig(null);
          autoScrollSig(true);
          unreadCountSig(0);
          descriptionExpandedSig(false);
        }
        const selectedParent = normalizedNext.directory?.selectedParentId ?? '0';
        if (selectedParent !== lastSyncedParentId) {
          lastSyncedParentId = selectedParent;
          expandedParentIdSig(selectedParent === '0' ? '' : selectedParent);
        }
        return;
      }

      const nextRoom = normalizedNext.room;
      const nextRoomId = nextRoom?.roomId ?? '';
      if (nextRoomId !== trackedRoomId) {
        trackedRoomId = nextRoomId;
        const msgs = nextRoom?.messages ?? [];
        lastMessageTailId = msgs.length > 0 ? (msgs[msgs.length - 1]?.id ?? '') : '';
        lastMessageCount = msgs.length;
        chatDraftSig('');
        chatDraftErrorSig(null);
        autoScrollSig(true);
        unreadCountSig(0);
        descriptionExpandedSig(false);
        return;
      }

      const msgs = nextRoom?.messages ?? [];
      const nextTailId = msgs.length > 0 ? (msgs[msgs.length - 1]?.id ?? '') : '';
      if (nextTailId !== lastMessageTailId || msgs.length !== lastMessageCount) {
        const added = countNewlyArrivedMessages(lastMessageTailId, lastMessageCount, msgs);
        lastMessageTailId = nextTailId;
        lastMessageCount = msgs.length;
        if (!untrack(autoScrollSig) && added > 0) {
          unreadCountSig(untrack(unreadCountSig) + added);
        } else if (untrack(autoScrollSig) && untrack(unreadCountSig) !== 0) {
          unreadCountSig(0);
        }
      }
    });
  }

  function setChatDraft(value: string): void {
    const next = typeof value === 'string' ? value : '';
    const count = countUnicodeChars(next.trim());
    batch(() => {
      chatDraftSig(next);
      if (count > UI_INTENT_LIMITS.liveDanmaku) {
        chatDraftErrorSig(`弹幕最多 ${UI_INTENT_LIMITS.liveDanmaku} 个字`);
      } else if (untrack(chatDraftErrorSig) !== null) {
        chatDraftErrorSig(null);
      }
    });
  }

  function setAutoScroll(enabled: boolean): void {
    const next = Boolean(enabled);
    batch(() => {
      if (untrack(autoScrollSig) !== next) {
        autoScrollSig(next);
      }
      if (next && untrack(unreadCountSig) !== 0) {
        unreadCountSig(0);
      }
    });
  }

  function jumpToBottom(): void {
    batch(() => {
      autoScrollSig(true);
      unreadCountSig(0);
      jumpToBottomTokenSig(untrack(jumpToBottomTokenSig) + 1);
    });
  }

  function setExpandedParentId(parentId: string): void {
    const trimmed = parentId.trim();
    expandedParentIdSig(trimmed === '0' ? '' : trimmed);
  }

  function toggleDescriptionExpanded(): void {
    descriptionExpandedSig(!untrack(descriptionExpandedSig));
  }

  function selectTab(tab: LiveDirectoryTab): void {
    if (tab !== 'popular' && tab !== 'followed') return;
    if (untrack(directory)?.tab === tab) return;
    emitIntent({ kind: 'liveAction', op: 'selectTab', tab });
  }

  function selectArea(parentAreaId: string, areaId: string): void {
    const normalizedParent = parentAreaId.trim().length === 0 ? '0' : parentAreaId.trim();
    const normalizedArea =
      normalizedParent === '0' || areaId.trim().length === 0 ? '0' : areaId.trim();
    expandedParentIdSig(normalizedParent === '0' ? '' : normalizedParent);
    emitIntent({
      kind: 'liveAction',
      op: 'selectArea',
      parentAreaId: normalizedParent,
      areaId: normalizedArea,
    });
  }

  function openRoom(roomId: number | string): void {
    const parsed = parsePositiveSafeInt(roomId);
    if (parsed === null) return;
    emitIntent({ kind: 'liveAction', op: 'openRoom', roomId: parsed });
  }

  function openAuthor(mid: string): void {
    const trimmed = mid.trim();
    if (!isPositiveDecimalDigits(trimmed)) return;
    emitIntent({ kind: 'liveAction', op: 'openAuthor', mid: trimmed });
  }

  function followAnchor(mid: string, follow: boolean): void {
    const trimmed = mid.trim();
    if (!isPositiveDecimalDigits(trimmed)) return;
    const curRoom = untrack(room);
    if (curRoom !== null && !curRoom.authenticated) {
      emitIntent({ kind: 'liveAction', op: 'goLogin' });
      return;
    }
    emitIntent({ kind: 'liveAction', op: 'followAnchor', mid: trimmed, follow });
  }

  function sendDanmaku(rawMsg?: string): LiveDanmakuSendResult {
    const curRoom = untrack(room);
    if (curRoom !== null) {
      if (!curRoom.authenticated) {
        emitIntent({ kind: 'liveAction', op: 'goLogin' });
        return { ok: false, code: 'UNAUTHENTICATED' };
      }
      if (!curRoom.isLive) {
        return { ok: false, code: 'OFFLINE' };
      }
      if (curRoom.sending) {
        return { ok: false, code: 'SENDING' };
      }
    }

    const source = rawMsg !== undefined ? rawMsg : untrack(chatDraftSig);
    const trimmed = source.trim();
    const charCount = countUnicodeChars(trimmed);
    if (charCount === 0) {
      return { ok: false, code: 'EMPTY' };
    }
    if (charCount > UI_INTENT_LIMITS.liveDanmaku) {
      chatDraftErrorSig(`弹幕最多 ${UI_INTENT_LIMITS.liveDanmaku} 个字`);
      return {
        ok: false,
        code: 'TOO_LONG',
        field: 'msg',
        maxChars: UI_INTENT_LIMITS.liveDanmaku,
      };
    }

    const result = emitIntent({ kind: 'liveAction', op: 'sendDanmaku', msg: trimmed });
    if (isUiIntentEmitResult(result) && !result.ok) {
      chatDraftErrorSig(`弹幕最多 ${result.maxChars} 个字`);
      return result;
    }

    batch(() => {
      chatDraftSig('');
      chatDraftErrorSig(null);
    });
    return { ok: true };
  }

  function selectQuality(quality: number): void {
    if (!Number.isInteger(quality) || quality <= 0) return;
    emitIntent({ kind: 'liveAction', op: 'selectQuality', quality });
  }

  function selectLine(index: number): void {
    if (!Number.isInteger(index) || index < 0) return;
    emitIntent({ kind: 'liveAction', op: 'selectLine', index });
  }

  function toggleDanmaku(): void {
    emitIntent({ kind: 'liveAction', op: 'toggleDanmaku' });
  }

  function refresh(): void {
    loadMoreInFlight = false;
    emitIntent({ kind: 'liveAction', op: 'refresh' });
  }

  function loadMore(): void {
    const dir = untrack(directory);
    if (dir !== null) {
      if (!dir.hasMore || dir.loading || dir.appending || loadMoreInFlight) {
        return;
      }
      if (untrack(loadFailureSig)?.phase === 'append') {
        return;
      }
    }
    loadMoreInFlight = true;
    emitIntent({ kind: 'liveAction', op: 'loadMore' });
  }

  function retry(phase?: LoadFailurePhase): void {
    loadMoreInFlight = false;
    emitIntent({
      kind: 'retry',
      ...(phase !== undefined ? { phase } : {}),
    });
  }

  function goLogin(): void {
    emitIntent({ kind: 'liveAction', op: 'goLogin' });
  }

  const handleOpenDrawer = (section: DrawerSectionId, anchor?: AnchorBoxTuple | null): void => {
    emitIntent({
      kind: 'playerAction',
      op: 'openDrawer',
      section,
      ...(anchor !== undefined ? { anchor } : {}),
    });
  };
  const handleStageAction = (intent: PlayerActionIntent): void => {
    switch (intent.op) {
      case 'setQuality':
        selectQuality(intent.quality);
        return;
      case 'setLine':
        selectLine(intent.index);
        return;
      case 'toggleDanmaku':
        toggleDanmaku();
        return;
      case 'retry':
        refresh();
        return;
      default:
        emitIntent(intent);
    }
  };

  function back(): void {
    emitIntent({ kind: 'back' });
  }

  function reset(): void {
    loadMoreInFlight = false;
    trackedRoomId = '';
    lastMessageTailId = '';
    lastMessageCount = 0;
    lastSyncedParentId = '0';
    batch(() => {
      projectionSig(null);
      loadFailureSig(null);
      chatDraftSig('');
      chatDraftErrorSig(null);
      autoScrollSig(true);
      unreadCountSig(0);
      jumpToBottomTokenSig(0);
      expandedParentIdSig('');
      descriptionExpandedSig(false);
    });
  }

  return {
    projection,
    loadFailure,
    mode,
    loading,
    pending,
    coarse,
    fullscreen,
    directory,
    room,
    stage,
    initialScrollY,
    scrollResetToken,
    chatDraft: () => chatDraftSig(),
    chatDraftError: () => chatDraftErrorSig(),
    autoScroll: () => autoScrollSig(),
    unreadCount: () => unreadCountSig(),
    jumpToBottomToken: () => jumpToBottomTokenSig(),
    expandedParentId: () => expandedParentIdSig(),
    descriptionExpanded: () => descriptionExpandedSig(),
    sync,
    setChatDraft,
    setAutoScroll,
    jumpToBottom,
    setExpandedParentId,
    toggleDescriptionExpanded,
    selectTab,
    selectArea,
    openRoom,
    openAuthor,
    followAnchor,
    sendDanmaku,
    selectQuality,
    selectLine,
    toggleDanmaku,
    refresh,
    loadMore,
    retry,
    goLogin,
    playerAction: handleStageAction,
    openDrawer: handleOpenDrawer,
    back,
    reset,
  };
}
