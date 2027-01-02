/**
 * Application-scoped domain store for comments, reply threads, and composer drafts.
 */

import { batch, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { MenuItemSpec } from '../../components/Menu';
import type {
  AutoReplyTargetProjection,
  CommentItemProjection,
  CommentSort,
  DiscussionProjection,
} from '../../contracts/discussion';
import type { AnchorBoxTuple, UiIntent, UiIntentEmitResult } from '../../native/uiIntents';
import type { TsOverlayStore } from '../overlay';

/**
 * Computes the single canonical draft key for a comment target so replies to
 * the same root comment `R` share one draft across the main list, thread bottom
 * bar, and thread root row, and clear together upon successful post.
 */
export function canonicalCommentDraftKey(
  baseTargetKey: string,
  rootRpid?: string,
  parentRpid?: string,
): string {
  const base = baseTargetKey.trim() || 'discussion';
  const root = rootRpid?.trim() ?? '';
  const parent = parentRpid?.trim() ?? '';
  if (root.length === 0) {
    return parent.length > 0 ? `${base}:r:${parent}` : base;
  }
  if (parent.length === 0 || parent === root) {
    return `${base}:r:${root}`;
  }
  return `${base}:r:${root}:p:${parent}`;
}

export interface ComposerTarget {
  readonly targetKey: string;
  readonly rootRpid?: string | undefined;
  readonly parentRpid?: string | undefined;
  readonly replyToName?: string | undefined;
  readonly quote?: string | undefined;
  readonly initialGrid?: boolean | undefined;
}

export interface DiscussionStoreDeps {
  readonly emitIntent: (intent: UiIntent) => UiIntentEmitResult;
  readonly overlay: TsOverlayStore;
}

export interface DiscussionStore {
  readonly data: Accessor<DiscussionProjection | null>;
  readonly activeComposerTarget: Accessor<ComposerTarget | null>;
  readonly composerGridOpen: Accessor<boolean>;
  readonly mainListScrollY: Accessor<number>;
  sync(next: DiscussionProjection | null | undefined): void;
  setMainListScrollY(y: number): void;
  consumeAutoReply(): AutoReplyTargetProjection | null;
  setSort(sort: CommentSort): void;
  openAuthor(mid: string): void;
  openThread(rootRpid: string, highlightRpid?: string): void;
  closeThread(): void;
  toggleLike(rpid: string, liked: boolean): void;
  copyComment(rpid: string): void;
  confirmDeleteComment(rpid: string): void;
  openCommentMenu(item: CommentItemProjection, anchor?: AnchorBoxTuple): void;
  openPicture(rpid: string, index: number): void;
  openRichLink(rpid: string, urlIndex: number): void;
  openVideoLink(videoId: string): void;
  loadEmotes(): void;
  getDraft(targetKey: string): string;
  setDraft(targetKey: string, text: string): void;
  clearDraft(targetKey: string): void;
  clearDraftsForTarget(baseTargetKey: string): void;
  setActiveComposerTarget(target: ComposerTarget | null): void;
  setComposerGridOpen(open: boolean): void;
  recordRecentEmote(text: string): void;
  postComment(message: string, rootRpid?: string, parentRpid?: string): UiIntentEmitResult;
  loadMore(): void;
  loadThreadMore(): void;
  retryComments(): void;
  retryThread(): void;
  retryFocused(): void;
  back(): void;
  refresh(): void;
  goLogin(): void;
  reset(): void;
}

const DEFAULT_ANCHOR: AnchorBoxTuple = [0, 0, 44, 44];

export function createDiscussionStore(deps: DiscussionStoreDeps): DiscussionStore {
  const data = signal<DiscussionProjection | null>(null);
  const activeComposerTarget = signal<ComposerTarget | null>(null);
  const composerGridOpen = signal(false);
  const mainListScrollY = signal(0);
  const draftVersion = signal(0);
  const drafts = new Map<string, string>();

  let lastSentSeq = 0;
  let lastSubmittedDraftKey = '';
  let lastTargetKey = '';
  let lastHandledAutoReplySeq = 0;

  const bumpDraftVersion = (): void => {
    draftVersion(untrack(draftVersion) + 1);
  };

  function clearDraft(targetKey: string): void {
    if (targetKey.length === 0) return;
    if (drafts.delete(targetKey)) {
      bumpDraftVersion();
    }
  }

  function clearDraftsForTarget(baseTargetKey: string): void {
    const base = baseTargetKey.trim();
    if (base.length === 0) return;
    const prefix = `${base}:`;
    let removed = false;
    for (const key of Array.from(drafts.keys())) {
      if (key === base || key.startsWith(prefix)) {
        drafts.delete(key);
        removed = true;
      }
    }
    if (removed) {
      bumpDraftVersion();
    }
  }

  function copyComment(rpid: string): void {
    const id = rpid.trim();
    if (id.length === 0) return;
    deps.emitIntent({ kind: 'discussionAction', op: 'copyComment', rpid: id });
  }

  function confirmDeleteComment(rpid: string): void {
    const id = rpid.trim();
    if (id.length === 0) return;
    deps.overlay.openConfirm({
      title: '删除评论',
      message: '确定删除这条评论？删除后无法恢复。',
      confirmLabel: '删除',
      cancelLabel: '取消',
      danger: true,
      onConfirm: () => {
        deps.emitIntent({ kind: 'discussionAction', op: 'deleteComment', rpid: id });
      },
    });
  }

  function openCommentMenu(item: CommentItemProjection, anchor?: AnchorBoxTuple): void {
    const items: MenuItemSpec[] = [{ key: 'copy', label: '复制评论', icon: 'copy' }];
    const actions: Array<() => void> = [() => copyComment(item.rpid)];

    if (item.canDelete) {
      items.push({ key: 'delete', label: '删除评论', icon: 'trash', danger: true });
      actions.push(() => confirmDeleteComment(item.rpid));
    }

    deps.overlay.openMenu({
      kind: 'popover',
      items,
      anchor: anchor ?? DEFAULT_ANCHOR,
      onSelect: (index) => {
        actions[index]?.();
      },
    });
  }

  return {
    data,
    activeComposerTarget,
    composerGridOpen,
    mainListScrollY,
    sync(next) {
      const resolved = next ?? null;
      batch(() => {
        if (resolved !== null) {
          if (resolved.targetKey !== lastTargetKey) {
            lastTargetKey = resolved.targetKey;
            mainListScrollY(0);
          }
          if (resolved.postStatus === 'sent' && resolved.postSeq > lastSentSeq) {
            lastSentSeq = resolved.postSeq;
            const targetKey =
              lastSubmittedDraftKey ||
              untrack(activeComposerTarget)?.targetKey ||
              resolved.targetKey;
            if (targetKey.length > 0) {
              clearDraft(targetKey);
            }
            lastSubmittedDraftKey = '';
          } else if (resolved.postSeq > lastSentSeq && resolved.postStatus !== 'sent') {
            lastSentSeq = resolved.postSeq;
          }
        }
        data(resolved);
      });
    },
    setMainListScrollY(y) {
      const nextY = Number.isFinite(y) && y > 0 ? y : 0;
      if (Math.abs(untrack(mainListScrollY) - nextY) >= 0.5) {
        mainListScrollY(nextY);
      }
    },
    consumeAutoReply() {
      const ar = untrack(data)?.autoReply ?? null;
      if (ar === null || ar.seq <= lastHandledAutoReplySeq) {
        return null;
      }
      lastHandledAutoReplySeq = ar.seq;
      return ar;
    },
    setSort(sort) {
      const cur = untrack(data);
      if (cur !== null && cur.sort === sort) return;
      deps.emitIntent({ kind: 'discussionAction', op: 'setSort', sort });
    },
    openAuthor(mid) {
      const trimmed = mid.trim();
      if (trimmed.length === 0 || trimmed === '0') return;
      deps.emitIntent({ kind: 'discussionAction', op: 'openAuthor', mid: trimmed });
    },
    openThread(rootRpid, highlightRpid) {
      const root = rootRpid.trim();
      if (root.length === 0 || root === '0') return;
      const highlight = highlightRpid?.trim();
      deps.emitIntent({
        kind: 'discussionAction',
        op: 'openThread',
        rootRpid: root,
        ...(highlight !== undefined && highlight.length > 0 && highlight !== '0'
          ? { highlightRpid: highlight }
          : {}),
      });
    },
    closeThread() {
      deps.emitIntent({ kind: 'discussionAction', op: 'closeThread' });
    },
    toggleLike(rpid, liked) {
      const id = rpid.trim();
      if (id.length === 0) return;
      const cur = untrack(data);
      if (cur !== null && cur.pending) return;
      deps.emitIntent({ kind: 'discussionAction', op: 'toggleLike', rpid: id, liked });
    },
    copyComment,
    confirmDeleteComment,
    openCommentMenu,
    openPicture(rpid, index) {
      const id = rpid.trim();
      if (id.length === 0 || !Number.isInteger(index) || index < 0) return;
      deps.emitIntent({ kind: 'discussionAction', op: 'openPicture', rpid: id, index });
    },
    openRichLink(rpid, urlIndex) {
      const id = rpid.trim();
      if (id.length === 0 || !Number.isInteger(urlIndex) || urlIndex < 0) return;
      deps.emitIntent({ kind: 'discussionAction', op: 'openRichLink', rpid: id, urlIndex });
    },
    openVideoLink(videoId) {
      const trimmed = videoId.trim();
      if (trimmed.length === 0) return;
      deps.emitIntent({ kind: 'go', route: 'detail', params: { videoId: trimmed } });
    },
    loadEmotes() {
      deps.emitIntent({ kind: 'discussionAction', op: 'loadEmotes' });
    },
    getDraft(targetKey) {
      draftVersion();
      return drafts.get(targetKey) ?? '';
    },
    setDraft(targetKey, text) {
      if (targetKey.length === 0) return;
      const prev = drafts.get(targetKey) ?? '';
      if (prev === text) return;
      if (text.length === 0) {
        drafts.delete(targetKey);
      } else {
        drafts.set(targetKey, text);
      }
      bumpDraftVersion();
    },
    clearDraft,
    clearDraftsForTarget,
    setActiveComposerTarget(target) {
      activeComposerTarget(target);
    },
    setComposerGridOpen(open) {
      composerGridOpen(open);
    },
    recordRecentEmote(text) {
      const trimmed = text.trim();
      if (trimmed.length === 0) return;
      deps.emitIntent({ kind: 'discussionAction', op: 'recordRecentEmote', text: trimmed });
    },
    postComment(message, rootRpid, parentRpid) {
      lastSubmittedDraftKey =
        untrack(activeComposerTarget)?.targetKey ?? untrack(data)?.targetKey ?? '';
      return deps.emitIntent({
        kind: 'discussionAction',
        op: 'postComment',
        message,
        ...(rootRpid !== undefined && rootRpid.length > 0 ? { rootRpid } : {}),
        ...(parentRpid !== undefined && parentRpid.length > 0 ? { parentRpid } : {}),
      });
    },
    loadMore() {
      const cur = untrack(data);
      if (cur !== null && (cur.loading || cur.appending || !cur.hasMore)) return;
      deps.emitIntent({ kind: 'discussionAction', op: 'loadMore' });
    },
    loadThreadMore() {
      const thread = untrack(data)?.thread ?? null;
      if (thread !== null && (thread.loading || !thread.hasMore)) return;
      deps.emitIntent({ kind: 'discussionAction', op: 'loadThreadMore' });
    },
    retryComments() {
      deps.emitIntent({ kind: 'discussionAction', op: 'retryComments' });
    },
    retryThread() {
      deps.emitIntent({ kind: 'discussionAction', op: 'retryThread' });
    },
    retryFocused() {
      deps.emitIntent({ kind: 'discussionAction', op: 'retryFocused' });
    },
    back() {
      deps.emitIntent({ kind: 'back' });
    },
    refresh() {
      deps.emitIntent({ kind: 'discussionAction', op: 'refresh' });
    },
    goLogin() {
      deps.emitIntent({ kind: 'discussionAction', op: 'goLogin' });
    },
    reset() {
      batch(() => {
        data(null);
        activeComposerTarget(null);
        composerGridOpen(false);
        mainListScrollY(0);
        drafts.clear();
        lastSentSeq = 0;
        lastSubmittedDraftKey = '';
        lastTargetKey = '';
        lastHandledAutoReplySeq = 0;
        bumpDraftVersion();
      });
    },
  };
}
