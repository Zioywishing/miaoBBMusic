import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { IconName } from '../../components/icons/lucide';
import type { LoginProjection, LoginUserProjection } from '../../contracts/account';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type { PageFrame } from '../../contracts/page';
import { emitUiIntent, type UiIntent } from '../../native/uiIntents';
import { numberKey } from '../../router/routes';

export type { LoginProjection, LoginUserProjection, PageFrame };

export type LoginQrImageMode = 'loading' | 'resource' | 'placeholder';
export type LoginActionVariant = 'primary' | 'secondary';
export type LoginActionOp = 'startQr' | 'pollQr';
export type LoginQuickLinkDest = 'favorites' | 'history' | 'later' | 'messages';

export interface LoginQuickLink {
  readonly dest: LoginQuickLinkDest;
  readonly icon: IconName;
  readonly label: string;
  readonly tab?: 'cloud' | undefined;
}

export interface LoginAccountView {
  readonly displayName: string;
  readonly caption: string;
  readonly mid: string;
  readonly canOpenSpace: boolean;
  readonly avatarAsset: string;
}

export interface LoginStore {
  readonly signed: Accessor<boolean>;
  readonly expired: Accessor<boolean>;
  readonly poll: Accessor<boolean>;
  readonly requesting: Accessor<boolean>;
  readonly busy: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly logoutDisabled: Accessor<boolean>;
  readonly imageMode: Accessor<LoginQrImageMode>;
  readonly qrAsset: Accessor<string>;
  readonly error: Accessor<string>;
  readonly showError: Accessor<boolean>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly actionLabel: Accessor<string>;
  readonly actionVariant: Accessor<LoginActionVariant>;
  readonly actionOp: Accessor<LoginActionOp>;
  readonly laterLabel: Accessor<string>;
  readonly account: Accessor<LoginAccountView>;
  readonly links: Accessor<readonly LoginQuickLink[]>;
  sync(input: LoginProjection, loadFailure?: LoadFailure | null): void;
  reset(): void;
  retryLoad(phase?: LoadFailurePhase): void;
  openAccountSpace(): void;
  openQuickLink(dest: LoginQuickLinkDest): void;
  logout(): void;
  submitPrimaryAction(): void;
  deferLogin(): void;
}

const DEFAULT_ACCOUNT_NAME = '我的账号';
const DEFAULT_ACCOUNT_CAPTION = '已登录 B 站账号';
const LATER_LABEL = '稍后登录';

const LOGIN_QUICK_LINKS: readonly LoginQuickLink[] = Object.freeze([
  Object.freeze({ dest: 'favorites', icon: 'favorites', label: '我的收藏' }),
  Object.freeze({ dest: 'history', icon: 'history', label: '云端历史', tab: 'cloud' }),
  Object.freeze({ dest: 'later', icon: 'later', label: '稍后再看' }),
  Object.freeze({ dest: 'messages', icon: 'messages', label: '我的消息' }),
]);

function formatAccountCaption(rawUid: string): string {
  const trimmed = rawUid.trim();
  if (trimmed.length === 0 || trimmed === '0') {
    return DEFAULT_ACCOUNT_CAPTION;
  }
  if (/^UID\s+/i.test(trimmed)) {
    return trimmed;
  }
  return `UID ${trimmed}`;
}

export function createLoginStore(
  emitIntent: (intent: UiIntent) => void = emitUiIntent,
  initial?: LoginProjection,
  initialLoadFailure?: LoadFailure | null,
): LoginStore {
  const status = signal('');
  const sessionExpired = signal(false);
  const pending = signal(false);
  const loading = signal(false);
  const authenticated = signal(false);
  const hasQr = signal(false);
  const rawQrAsset = signal('');
  const rawError = signal('');
  const loadFailureSig = signal<LoadFailure | null>(null);
  const userName = signal('');
  const userUid = signal('');
  const userMid = signal('0');
  const userAvatarAsset = signal('');

  const expired = computed<boolean>(() => status() === 'expired');
  const poll = computed<boolean>(() => hasQr() && !expired());
  const requesting = computed<boolean>(
    () => !poll() && (pending() || (loading() && !authenticated())),
  );
  const signed = computed<boolean>(
    () => status() === 'authenticated' && !poll() && !sessionExpired(),
  );
  const busy = computed<boolean>(() => requesting() || pending());
  const logoutDisabled = computed<boolean>(() => pending());

  const qrAsset = computed<string>(() => (poll() ? rawQrAsset() : ''));
  const imageMode = computed<LoginQrImageMode>(() => {
    if (requesting()) return 'loading';
    if (poll() && rawQrAsset().length > 0) return 'resource';
    return 'placeholder';
  });

  const error = computed<string>(() => rawError());
  const showError = computed<boolean>(() => !requesting() && rawError().length > 0);

  const actionLabel = computed<string>(() => {
    if (expired()) return '重新获取二维码';
    if (poll()) return '刷新状态';
    return '获取二维码';
  });
  const actionVariant = computed<LoginActionVariant>(() => (poll() ? 'secondary' : 'primary'));
  const actionOp = computed<LoginActionOp>(() => (poll() ? 'pollQr' : 'startQr'));
  const laterLabel: Accessor<string> = () => LATER_LABEL;

  const account = computed<LoginAccountView>((prev) => {
    const mid = userMid();
    const next: LoginAccountView = {
      displayName: userName().trim() || DEFAULT_ACCOUNT_NAME,
      caption: formatAccountCaption(userUid()),
      mid,
      canOpenSpace: mid !== '0',
      avatarAsset: userAvatarAsset(),
    };
    if (
      prev !== undefined &&
      prev.displayName === next.displayName &&
      prev.caption === next.caption &&
      prev.mid === next.mid &&
      prev.canOpenSpace === next.canOpenSpace &&
      prev.avatarAsset === next.avatarAsset
    ) {
      return prev;
    }
    return next;
  });

  const links: Accessor<readonly LoginQuickLink[]> = () => LOGIN_QUICK_LINKS;

  function sync(input: LoginProjection, loadFailure?: LoadFailure | null): void {
    const nextStatus = input.status;
    const nextSessionExpired = Boolean(input.sessionExpired);
    const nextPending = Boolean(input.pending);
    const nextLoading = Boolean(input.loading);
    const nextAuthenticated = Boolean(input.authenticated);
    const nextHasQr = Boolean(input.hasQr);
    const nextQrAsset = input.qrAsset.trim();
    const nextError = input.error.trim();
    const nextLoadFailure = normalizeLoadFailure(loadFailure);
    const nextUserName = input.user.name;
    const nextUserUid = input.user.uid;
    const nextUserMid = numberKey(input.user.mid);
    const nextUserAvatar = input.user.avatarAsset.trim();

    batch(() => {
      if (untrack(status) !== nextStatus) status(nextStatus);
      if (untrack(sessionExpired) !== nextSessionExpired) sessionExpired(nextSessionExpired);
      if (untrack(pending) !== nextPending) pending(nextPending);
      if (untrack(loading) !== nextLoading) loading(nextLoading);
      if (untrack(authenticated) !== nextAuthenticated) authenticated(nextAuthenticated);
      if (untrack(hasQr) !== nextHasQr) hasQr(nextHasQr);
      if (untrack(rawQrAsset) !== nextQrAsset) rawQrAsset(nextQrAsset);
      if (untrack(rawError) !== nextError) rawError(nextError);
      if (!sameLoadFailure(untrack(loadFailureSig), nextLoadFailure)) {
        loadFailureSig(nextLoadFailure);
      }
      if (untrack(userName) !== nextUserName) userName(nextUserName);
      if (untrack(userUid) !== nextUserUid) userUid(nextUserUid);
      if (untrack(userMid) !== nextUserMid) userMid(nextUserMid);
      if (untrack(userAvatarAsset) !== nextUserAvatar) userAvatarAsset(nextUserAvatar);
    });
  }

  function reset(): void {
    batch(() => {
      if (untrack(status) !== '') status('');
      if (untrack(sessionExpired)) sessionExpired(false);
      if (untrack(pending)) pending(false);
      if (untrack(loading)) loading(false);
      if (untrack(authenticated)) authenticated(false);
      if (untrack(hasQr)) hasQr(false);
      if (untrack(rawQrAsset) !== '') rawQrAsset('');
      if (untrack(rawError) !== '') rawError('');
      if (untrack(loadFailureSig) !== null) loadFailureSig(null);
      if (untrack(userName) !== '') userName('');
      if (untrack(userUid) !== '') userUid('');
      if (untrack(userMid) !== '0') userMid('0');
      if (untrack(userAvatarAsset) !== '') userAvatarAsset('');
    });
  }

  function retryLoad(phase?: LoadFailurePhase): void {
    const resolvedPhase = phase ?? untrack(loadFailureSig)?.phase;
    if (resolvedPhase !== undefined) {
      emitIntent({ kind: 'retry', phase: resolvedPhase });
    } else {
      emitIntent({ kind: 'retry' });
    }
  }

  function openAccountSpace(): void {
    const current = untrack(account);
    if (!current.canOpenSpace) return;
    const parsed = Number(current.mid);
    const mid: number | string =
      Number.isSafeInteger(parsed) && String(parsed) === current.mid ? parsed : current.mid;
    emitIntent({ kind: 'go', route: 'space', params: { mid } });
  }

  function openQuickLink(dest: LoginQuickLinkDest): void {
    const link = LOGIN_QUICK_LINKS.find((entry) => entry.dest === dest);
    if (link === undefined) return;
    if (link.tab !== undefined) {
      emitIntent({ kind: 'go', route: link.dest, params: { tab: link.tab } });
      return;
    }
    emitIntent({ kind: 'go', route: link.dest });
  }

  function logout(): void {
    if (untrack(logoutDisabled)) return;
    emitIntent({ kind: 'loginAction', op: 'logout' });
  }

  function submitPrimaryAction(): void {
    if (untrack(busy)) return;
    emitIntent({ kind: 'loginAction', op: untrack(actionOp) });
  }

  function deferLogin(): void {
    emitIntent({ kind: 'replace', route: 'search' });
  }

  if (initial !== undefined) {
    sync(initial, initialLoadFailure);
  } else if (initialLoadFailure !== undefined) {
    const normalized = normalizeLoadFailure(initialLoadFailure);
    if (normalized !== null) {
      loadFailureSig(normalized);
    }
  }

  return {
    signed,
    expired,
    poll,
    requesting,
    busy,
    pending,
    logoutDisabled,
    imageMode,
    qrAsset,
    error,
    showError,
    loadFailure: loadFailureSig,
    actionLabel,
    actionVariant,
    actionOp,
    laterLabel,
    account,
    links,
    sync,
    reset,
    retryLoad,
    openAccountSpace,
    openQuickLink,
    logout,
    submitPrimaryAction,
    deferLogin,
  };
}
