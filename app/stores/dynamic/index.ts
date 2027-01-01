/**
 * Application-scoped domain store for `Dynamic` and `Article` detail pages.
 */

import { signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { MenuItemSpec } from '../../components/Menu';
import type { DynamicDetailProjection } from '../../contracts/dynamic';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type { AnchorBoxTuple, UiIntent } from '../../native/uiIntents';
import type { TsOverlayStore } from '../overlay';

export interface DynamicDetailStoreDeps {
  readonly emitIntent: (intent: UiIntent) => void;
  readonly overlay: TsOverlayStore;
}

export interface DynamicDetailStore {
  readonly data: Accessor<DynamicDetailProjection | null>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  sync(next: DynamicDetailProjection | null | undefined, failure?: LoadFailure | null): void;
  openAuthor(mid: string): void;
  toggleFollowAuthor(following: boolean, name?: string): void;
  toggleLike(liked: boolean): void;
  copyLink(): void;
  openMoreMenu(anchor?: AnchorBoxTuple): void;
  openImage(index: number, orig?: boolean): void;
  openAttachment(attachmentIndex: number, orig?: boolean): void;
  openOrig(): void;
  openRichLink(blockIndex: number, urlIndex: number, orig?: boolean): void;
  openVideoLink(videoId: string): void;
  refresh(): void;
  retry(phase?: LoadFailurePhase): void;
  goLogin(): void;
  back(): void;
  reset(): void;
}

const DIGITS_RE = /^\d+$/;

function isValidMid(raw: string): boolean {
  const trimmed = raw.trim();
  return trimmed.length > 0 && trimmed !== '0' && DIGITS_RE.test(trimmed);
}

export function createDynamicDetailStore(deps: DynamicDetailStoreDeps): DynamicDetailStore {
  const data = signal<DynamicDetailProjection | null>(null);
  const loadFailure = signal<LoadFailure | null>(null);

  function sync(
    next: DynamicDetailProjection | null | undefined,
    failure?: LoadFailure | null,
  ): void {
    data(next ?? null);
    if (failure !== undefined) {
      const normalized = normalizeLoadFailure(failure);
      if (!sameLoadFailure(untrack(loadFailure), normalized)) {
        loadFailure(normalized);
      }
    }
  }

  function openAuthor(mid: string): void {
    const trimmed = mid.trim();
    if (!isValidMid(trimmed)) return;
    deps.emitIntent({ kind: 'dynamicAction', op: 'openAuthor', mid: trimmed });
  }

  function goLogin(): void {
    deps.emitIntent({ kind: 'dynamicAction', op: 'goLogin' });
  }

  function toggleFollowAuthor(following: boolean, name?: string): void {
    const cur = untrack(data);
    if (cur !== null) {
      if (cur.pending) return;
      if (!cur.authenticated) {
        goLogin();
        return;
      }
      if (cur.isAuthorSelf || !isValidMid(cur.authorMid)) {
        return;
      }
    }
    if (following) {
      const displayName = (name ?? cur?.authorName ?? '').trim();
      deps.overlay.openConfirm({
        title: '取消关注',
        message:
          displayName.length > 0 ? `确定取消关注「${displayName}」？` : '确定取消关注这位 UP 主？',
        confirmLabel: '取消关注',
        cancelLabel: '保留关注',
        danger: true,
        onConfirm: () => {
          deps.emitIntent({ kind: 'dynamicAction', op: 'toggleFollowAuthor', follow: false });
        },
      });
      return;
    }
    deps.emitIntent({ kind: 'dynamicAction', op: 'toggleFollowAuthor', follow: true });
  }

  function toggleLike(liked: boolean): void {
    const cur = untrack(data);
    if (cur !== null) {
      if (cur.pending) return;
      if (!cur.authenticated) {
        goLogin();
        return;
      }
      if (cur.id.trim().length === 0) return;
    }
    deps.emitIntent({ kind: 'dynamicAction', op: 'toggleLike', liked });
  }

  function copyLink(): void {
    const cur = untrack(data);
    if (cur !== null && !cur.canCopyLink) return;
    deps.emitIntent({ kind: 'dynamicAction', op: 'copyLink' });
  }

  function refresh(): void {
    deps.emitIntent({ kind: 'dynamicAction', op: 'refresh' });
  }

  function openMoreMenu(anchor?: AnchorBoxTuple): void {
    const cur = untrack(data);
    const items: MenuItemSpec[] = [];
    const actions: (() => void)[] = [];

    if (cur?.canCopyLink === true) {
      items.push({ key: 'copy', label: '复制动态链接', icon: 'link' });
      actions.push(() => copyLink());
    }
    if (cur !== null && isValidMid(cur.authorMid)) {
      const mid = cur.authorMid.trim();
      items.push({ key: 'author', label: '前往 UP 主空间', icon: 'login' });
      actions.push(() => openAuthor(mid));
    }
    items.push({ key: 'refresh', label: '刷新', icon: 'refresh' });
    actions.push(() => refresh());

    deps.overlay.openMenu({
      kind: 'detail',
      items,
      anchor: anchor ?? [0, 0, 0, 0],
      onSelect: (index) => {
        actions[index]?.();
      },
    });
  }

  function openImage(index: number, orig?: boolean): void {
    if (!Number.isInteger(index) || index < 0) return;
    deps.emitIntent({
      kind: 'dynamicAction',
      op: 'openImage',
      index,
      ...(orig === true ? { orig: true } : {}),
    });
  }

  function openAttachment(attachmentIndex: number, orig?: boolean): void {
    if (!Number.isInteger(attachmentIndex) || attachmentIndex < 0) return;
    deps.emitIntent({
      kind: 'dynamicAction',
      op: 'openAttachment',
      attachmentIndex,
      ...(orig === true ? { orig: true } : {}),
    });
  }

  function openOrig(): void {
    const cur = untrack(data);
    if (cur !== null && (cur.orig === null || cur.orig.deleted)) return;
    deps.emitIntent({ kind: 'dynamicAction', op: 'openOrig' });
  }

  function openRichLink(blockIndex: number, urlIndex: number, orig?: boolean): void {
    if (
      !Number.isInteger(blockIndex) ||
      blockIndex < 0 ||
      !Number.isInteger(urlIndex) ||
      urlIndex < 0
    ) {
      return;
    }
    deps.emitIntent({
      kind: 'dynamicAction',
      op: 'openRichLink',
      blockIndex,
      urlIndex,
      ...(orig === true ? { orig: true } : {}),
    });
  }

  function openVideoLink(videoId: string): void {
    const trimmed = videoId.trim();
    if (trimmed.length === 0) return;
    deps.emitIntent({ kind: 'go', route: 'detail', params: { videoId: trimmed } });
  }

  function retry(phase?: LoadFailurePhase): void {
    deps.emitIntent(phase !== undefined ? { kind: 'retry', phase } : { kind: 'retry' });
  }

  function back(): void {
    deps.emitIntent({ kind: 'dynamicAction', op: 'back' });
  }

  function reset(): void {
    data(null);
    loadFailure(null);
  }

  return {
    data,
    loadFailure,
    sync,
    openAuthor,
    toggleFollowAuthor,
    toggleLike,
    copyLink,
    openMoreMenu,
    openImage,
    openAttachment,
    openOrig,
    openRichLink,
    openVideoLink,
    refresh,
    retry,
    goLogin,
    back,
    reset,
  };
}
