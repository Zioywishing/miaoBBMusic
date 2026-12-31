import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { IconName } from '../../components/icons/lucide';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type { MeProjection, MeRecentItem, MeRecentTarget, MeStoreInput } from '../../contracts/me';
import { emitUiIntent, type UiIntent, type UiIntentParams } from '../../native/uiIntents';
import { sameArrayBy } from '../../utils/collections';
import { numberKey } from '../../router/routes';

export type { MeProjection, MeRecentItem, MeRecentTarget, MeStoreInput };

export type MeSyncInput = MeStoreInput & {
  readonly loadFailure?: LoadFailure | null | undefined;
};

export interface MeProfileView {
  readonly guest: boolean;
  readonly title: string;
  readonly caption: string;
  readonly mid: string;
  readonly avatarAsset: string;
}

export type MeShortcutDest = 'history' | 'favorites' | 'later' | 'downloads';
export type MeSettingsLinkDest = 'plugins' | 'settings';

export interface MeShortcutItem {
  readonly dest: MeShortcutDest;
  readonly icon: IconName;
  readonly label: string;
}

export interface MeSettingsLinkItem {
  readonly dest: MeSettingsLinkDest;
  readonly icon: IconName;
  readonly label: string;
}

export interface MeStore {
  readonly profile: Accessor<MeProfileView>;
  readonly pending: Accessor<boolean>;
  readonly hasLoadedData: Accessor<boolean>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly showRecent: Accessor<boolean>;
  readonly recentPending: Accessor<boolean>;
  readonly recentItems: Accessor<readonly MeRecentItem[]>;
  readonly shortcuts: Accessor<readonly MeShortcutItem[]>;
  readonly settingsLinks: Accessor<readonly MeSettingsLinkItem[]>;
  sync(input: MeSyncInput, loadFailure?: LoadFailure | null): void;
  reset(): void;
  retry(phase?: LoadFailurePhase): void;
  openProfile(): void;
  openShortcut(dest: MeShortcutDest): void;
  openSettingsLink(dest: MeSettingsLinkDest): void;
  openAllHistory(): void;
  openRecent(item: MeRecentItem): void;
}

const ME_SHORTCUTS: readonly MeShortcutItem[] = Object.freeze([
  Object.freeze({ dest: 'history', icon: 'history', label: '历史' }),
  Object.freeze({ dest: 'favorites', icon: 'favorites', label: '收藏' }),
  Object.freeze({ dest: 'later', icon: 'later', label: '稍后再看' }),
  Object.freeze({ dest: 'downloads', icon: 'downloads', label: '离线缓存' }),
]);

const ME_SETTINGS_LINKS: readonly MeSettingsLinkItem[] = Object.freeze([
  Object.freeze({ dest: 'plugins', icon: 'plugins', label: '插件管理' }),
  Object.freeze({ dest: 'settings', icon: 'settings', label: '设置' }),
]);

const EMPTY_RECENT: readonly MeRecentItem[] = Object.freeze([]);

function sameRecentItem(a: MeRecentItem, b: MeRecentItem): boolean {
  if (
    a.id !== b.id ||
    a.title !== b.title ||
    a.coverAsset !== b.coverAsset ||
    a.positionMs !== b.positionMs ||
    a.durationMs !== b.durationMs ||
    a.target.kind !== b.target.kind
  ) {
    return false;
  }
  if (a.target.kind === 'detail' && b.target.kind === 'detail') {
    return (
      a.target.videoId === b.target.videoId &&
      a.target.partId === b.target.partId &&
      a.target.startMs === b.target.startMs
    );
  }
  if (a.target.kind === 'live' && b.target.kind === 'live') {
    return a.target.roomId === b.target.roomId;
  }
  return true;
}

function sameRecentList(a: readonly MeRecentItem[], b: readonly MeRecentItem[]): boolean {
  return sameArrayBy(a, b, sameRecentItem);
}

export function createMeStore(
  emitIntent: (intent: UiIntent) => void = emitUiIntent,
  initial?: MeSyncInput,
  initialLoadFailure?: LoadFailure | null,
): MeStore {
  const authenticated = signal(false);
  const userId = signal('0');
  const empty = signal(true);
  const pending = signal(false);
  const name = signal('');
  const avatarAsset = signal('');
  const recent = signal<readonly MeRecentItem[]>(EMPTY_RECENT);
  const loadFailure = signal<LoadFailure | null>(null);

  const profile = computed<MeProfileView>((prev) => {
    const guest = !authenticated();
    const next: MeProfileView = guest
      ? {
          guest: true,
          title: '登录',
          caption: '登录后同步观看记录和收藏',
          mid: '0',
          avatarAsset: '',
        }
      : {
          guest: false,
          title: name().trim() || '我的账号',
          caption: '查看个人主页',
          mid: numberKey(userId()),
          avatarAsset: avatarAsset(),
        };
    if (
      prev !== undefined &&
      prev.guest === next.guest &&
      prev.title === next.title &&
      prev.caption === next.caption &&
      prev.mid === next.mid &&
      prev.avatarAsset === next.avatarAsset
    ) {
      return prev;
    }
    return next;
  });

  const hasLoadedData = computed<boolean>(() => recent().length > 0 || !empty());
  const showRecent = computed<boolean>(() => !empty() || pending());
  const recentPending = computed<boolean>(() => empty() && pending());
  const recentItems = computed<readonly MeRecentItem[]>(() => recent());
  const shortcuts: Accessor<readonly MeShortcutItem[]> = () => ME_SHORTCUTS;
  const settingsLinks: Accessor<readonly MeSettingsLinkItem[]> = () => ME_SETTINGS_LINKS;

  function sync(input: MeSyncInput, explicitFailure?: LoadFailure | null): void {
    const nextAuth = Boolean(input.authenticated);
    const nextUserId = nextAuth ? numberKey(input.userId) : '0';
    const nextEmpty = Boolean(input.empty);
    const nextPending = Boolean(input.pending);
    const nextName = input.me?.name ?? '';
    const nextAvatar = input.me?.avatarAsset ?? '';
    const nextRecent = input.me?.recent ?? EMPTY_RECENT;
    const nextLoadFailure = normalizeLoadFailure(
      explicitFailure !== undefined ? explicitFailure : input.loadFailure,
    );

    batch(() => {
      if (untrack(authenticated) !== nextAuth) authenticated(nextAuth);
      if (untrack(userId) !== nextUserId) userId(nextUserId);
      if (untrack(empty) !== nextEmpty) empty(nextEmpty);
      if (untrack(pending) !== nextPending) pending(nextPending);
      if (untrack(name) !== nextName) name(nextName);
      if (untrack(avatarAsset) !== nextAvatar) avatarAsset(nextAvatar);
      if (!sameRecentList(untrack(recent), nextRecent)) {
        recent(nextRecent.length === 0 ? EMPTY_RECENT : nextRecent.slice());
      }
      if (!sameLoadFailure(untrack(loadFailure), nextLoadFailure)) {
        loadFailure(nextLoadFailure);
      }
    });
  }

  function reset(): void {
    batch(() => {
      if (untrack(authenticated)) authenticated(false);
      if (untrack(userId) !== '0') userId('0');
      if (!untrack(empty)) empty(true);
      if (untrack(pending)) pending(false);
      if (untrack(name) !== '') name('');
      if (untrack(avatarAsset) !== '') avatarAsset('');
      if (untrack(recent).length > 0) recent(EMPTY_RECENT);
      if (untrack(loadFailure) !== null) loadFailure(null);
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

  function openProfile(): void {
    const current = untrack(profile);
    if (!current.guest && current.mid !== '0') {
      const parsed = Number(current.mid);
      const mid: number | string =
        Number.isSafeInteger(parsed) && String(parsed) === current.mid ? parsed : current.mid;
      emitIntent({ kind: 'go', route: 'space', params: { mid } });
      return;
    }
    emitIntent({ kind: 'go', route: 'login' });
  }

  function openShortcut(dest: MeShortcutDest): void {
    emitIntent({ kind: 'go', route: dest });
  }

  function openSettingsLink(dest: MeSettingsLinkDest): void {
    emitIntent({ kind: 'go', route: dest });
  }

  function openAllHistory(): void {
    emitIntent({ kind: 'go', route: 'history' });
  }

  function openRecent(item: MeRecentItem): void {
    const target = item.target;
    switch (target.kind) {
      case 'detail': {
        const params: Record<string, string | number | boolean> = {
          videoId: target.videoId,
          startMs: target.startMs,
        };
        if (target.partId !== undefined) {
          params.partId = target.partId;
        }
        emitIntent({ kind: 'go', route: 'detail', params: params as UiIntentParams });
        return;
      }
      case 'live':
        emitIntent({ kind: 'go', route: 'live', params: { roomId: target.roomId } });
        return;
      case 'articleNotice':
        emitIntent({ kind: 'run', command: 'history.articleNotice' });
        return;
      case 'none':
        return;
    }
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
    profile,
    pending,
    hasLoadedData,
    loadFailure,
    showRecent,
    recentPending,
    recentItems,
    shortcuts,
    settingsLinks,
    sync,
    reset,
    retry,
    openProfile,
    openShortcut,
    openSettingsLink,
    openAllHistory,
    openRecent,
  };
}
