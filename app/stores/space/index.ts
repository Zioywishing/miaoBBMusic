/**
 * Application-scoped domain store for the `Space` creator profile & relations views.
 *
 * Strictly enforces unidirectional data flow:
 * - Read-only Accessors expose projection state and load failure.
 * - Destructive/mutating confirmations (unfollow, block) and card/dynamic menus
 *   run purely through `TsOverlayStore` and shared `openFeedCardMenu`.
 */

import { batch, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { MenuItemSpec } from '../../components/Menu';
import type { DynamicPostProjection } from '../../contracts/community';
import type { FeedCardProjection } from '../../contracts/feed';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type { SpaceOrder, SpaceProjection, SpaceTab } from '../../contracts/space';
import { openFeedCardMenu, setFeedMenuAuthenticated } from '../../domain/feedMenu';
import {
  UI_INTENT_LIMITS,
  clampUnicodeChars,
  type AnchorBoxTuple,
  type UiIntent,
} from '../../native/uiIntents';
import type { TsOverlayStore } from '../overlay';

export interface SpaceStoreDeps {
  readonly emitIntent: (intent: UiIntent) => void;
  readonly overlay: TsOverlayStore;
  readonly queueVisible: () => boolean;
}

export interface SpaceStore {
  readonly data: Accessor<SpaceProjection | null>;
  readonly relationsSheetData: Accessor<SpaceProjection | null>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly queueVisible: () => boolean;
  sync(next: SpaceProjection | null | undefined, loadFailure?: LoadFailure | null): void;
  syncRelationsSheet(next: SpaceProjection | null | undefined): void;
  selectTab(tab: SpaceTab): void;
  setOrder(order: SpaceOrder): void;
  setKeyword(keyword: string): void;
  toggleFollow(mid: string, following: boolean, name?: string): void;
  toggleBlock(mid: string, blocked: boolean, name?: string): void;
  openGroups(mid: string): void;
  openRelations(tab: 'followings' | 'followers', standalone?: boolean): void;
  openVideo(index: number): void;
  openAuthor(mid: string): void;
  openFolder(index: number): void;
  openCardMenu(card: FeedCardProjection, anchor?: AnchorBoxTuple): void;
  openDynamic(dynamicId: string): void;
  openDynamicVideo(dynamicId: string, orig?: boolean): void;
  openDynamicImage(dynamicId: string, index: number, orig?: boolean): void;
  openDynamicRichLink(dynamicId: string, urlIndex: number, orig?: boolean): void;
  openDynamicVideoLink(videoId: string): void;
  openDynamicAttachment(dynamicId: string, attachmentIndex: number, orig?: boolean): void;
  openDynamicComments(dynamicId: string): void;
  toggleDynamicLike(dynamicId: string, liked: boolean): void;
  openDynamicMenu(post: DynamicPostProjection, anchor?: AnchorBoxTuple): void;
  loadMore(): void;
  refresh(): void;
  retry(phase?: LoadFailurePhase): void;
  retryProfile(): void;
  retryFeed(): void;
  goLogin(): void;
  back(): void;
  reset(): void;
}

const DEFAULT_ANCHOR: AnchorBoxTuple = Object.freeze([0, 0, 44, 44]);

export function createSpaceStore(deps: SpaceStoreDeps): SpaceStore {
  const data = signal<SpaceProjection | null>(null);
  const relationsSheetData = signal<SpaceProjection | null>(null);
  const loadFailure = signal<LoadFailure | null>(null);

  return {
    data,
    relationsSheetData,
    loadFailure,
    queueVisible: () => deps.queueVisible(),
    sync(next, failure) {
      batch(() => {
        const normalized = next ?? null;
        data(normalized);
        if (normalized !== null) {
          setFeedMenuAuthenticated(deps.overlay, normalized.authenticated);
        }
        if (failure !== undefined) {
          const nextFailure = normalizeLoadFailure(failure);
          if (!sameLoadFailure(untrack(loadFailure), nextFailure)) {
            loadFailure(nextFailure);
          }
        }
      });
    },
    syncRelationsSheet(next) {
      const normalized = next ?? null;
      relationsSheetData(normalized);
      if (normalized !== null) {
        setFeedMenuAuthenticated(deps.overlay, normalized.authenticated);
      }
    },
    selectTab(tab) {
      deps.emitIntent({ kind: 'spaceAction', op: 'selectTab', tab });
    },
    setOrder(order) {
      deps.emitIntent({ kind: 'spaceAction', op: 'setOrder', order });
    },
    setKeyword(keyword) {
      const clamped = clampUnicodeChars(keyword.trim(), UI_INTENT_LIMITS.queryText);
      deps.emitIntent({ kind: 'spaceAction', op: 'setKeyword', keyword: clamped });
    },
    toggleFollow(mid, following, name) {
      const trimmed = mid.trim();
      if (trimmed.length === 0 || trimmed === '0') return;
      const cur = untrack(relationsSheetData) ?? untrack(data);
      if (cur !== null && !cur.authenticated) {
        deps.emitIntent({ kind: 'spaceAction', op: 'goLogin' });
        return;
      }
      if (following) {
        const display = name?.trim();
        deps.overlay.openConfirm({
          message: display ? `确定取消关注「${display}」？` : '确定取消关注这位 UP 主？',
          confirmLabel: '取消关注',
          danger: true,
          onConfirm: () => {
            deps.emitIntent({
              kind: 'spaceAction',
              op: 'toggleFollow',
              mid: trimmed,
              follow: false,
            });
          },
        });
        return;
      }
      deps.emitIntent({ kind: 'spaceAction', op: 'toggleFollow', mid: trimmed, follow: true });
    },
    toggleBlock(mid, blocked, name) {
      const trimmed = mid.trim();
      if (trimmed.length === 0 || trimmed === '0') return;
      if (!blocked) {
        const display = name?.trim();
        deps.overlay.openConfirm({
          message: display
            ? `屏蔽「${display}」的视频、动态与评论？`
            : '屏蔽此 UP 主的视频、动态与评论？',
          confirmLabel: '屏蔽',
          danger: true,
          onConfirm: () => {
            deps.emitIntent({
              kind: 'spaceAction',
              op: 'toggleBlock',
              mid: trimmed,
              block: true,
            });
          },
        });
        return;
      }
      deps.emitIntent({ kind: 'spaceAction', op: 'toggleBlock', mid: trimmed, block: false });
    },
    openGroups(mid) {
      const trimmed = mid.trim();
      if (trimmed.length === 0 || trimmed === '0') return;
      deps.emitIntent({ kind: 'spaceAction', op: 'openGroups', mid: trimmed });
    },
    openRelations(tab, standalone) {
      deps.emitIntent({
        kind: 'spaceAction',
        op: 'openRelations',
        tab,
        ...(standalone !== undefined ? { standalone } : {}),
      });
    },
    openVideo(index) {
      deps.emitIntent({ kind: 'spaceAction', op: 'openVideo', index });
    },
    openAuthor(mid) {
      const trimmed = mid.trim();
      if (trimmed.length === 0 || trimmed === '0') return;
      deps.emitIntent({ kind: 'spaceAction', op: 'openAuthor', mid: trimmed });
    },
    openFolder(index) {
      deps.emitIntent({ kind: 'spaceAction', op: 'openFolder', index });
    },
    openCardMenu(card, anchor) {
      const cur = untrack(data);
      if (cur !== null) {
        setFeedMenuAuthenticated(deps.overlay, cur.authenticated);
      }
      openFeedCardMenu({
        overlay: deps.overlay,
        target: {
          videoId: card.mediaKey,
          aid: card.aid,
          author: card.author,
          authorId: card.authorId,
        },
        queueVisible: deps.queueVisible(),
        anchor: anchor ?? DEFAULT_ANCHOR,
        emitIntent: deps.emitIntent,
        onQueryFacts: (videoId) =>
          deps.emitIntent({ kind: 'spaceAction', op: 'queryCardFacts', videoId }),
        onQueueNext: (videoId) =>
          deps.emitIntent({ kind: 'spaceAction', op: 'queueNext', videoId }),
        onEnqueue: (videoId) => deps.emitIntent({ kind: 'spaceAction', op: 'enqueue', videoId }),
        onAddWatchLater: (videoId, aid) =>
          deps.emitIntent({ kind: 'spaceAction', op: 'addWatchLater', videoId, aid }),
        onRemoveWatchLater: (videoId, aid) =>
          deps.emitIntent({ kind: 'spaceAction', op: 'removeWatchLater', videoId, aid }),
        onOpenAuthor: (mid) => deps.emitIntent({ kind: 'spaceAction', op: 'openAuthor', mid }),
        onBlockAuthor: (videoId) =>
          deps.emitIntent({ kind: 'spaceAction', op: 'blockAuthor', videoId }),
        onUnblockAuthor: (videoId) =>
          deps.emitIntent({ kind: 'spaceAction', op: 'unblockAuthor', videoId }),
      });
    },
    openDynamic(dynamicId) {
      deps.emitIntent({ kind: 'spaceAction', op: 'openDynamic', dynamicId });
    },
    openDynamicVideo(dynamicId, orig) {
      deps.emitIntent({ kind: 'spaceAction', op: 'openDynamicVideo', dynamicId, orig });
    },
    openDynamicImage(dynamicId, index, orig) {
      deps.emitIntent({ kind: 'spaceAction', op: 'openDynamicImage', dynamicId, index, orig });
    },
    openDynamicRichLink(dynamicId, urlIndex, orig) {
      deps.emitIntent({
        kind: 'spaceAction',
        op: 'openDynamicRichLink',
        dynamicId,
        urlIndex,
        orig,
      });
    },
    openDynamicVideoLink(videoId) {
      deps.emitIntent({ kind: 'go', route: 'detail', params: { videoId } });
    },
    openDynamicAttachment(dynamicId, attachmentIndex, orig) {
      deps.emitIntent({
        kind: 'spaceAction',
        op: 'openDynamicAttachment',
        dynamicId,
        attachmentIndex,
        orig,
      });
    },
    openDynamicComments(dynamicId) {
      deps.emitIntent({ kind: 'spaceAction', op: 'openDynamicComments', dynamicId });
    },
    toggleDynamicLike(dynamicId, liked) {
      deps.emitIntent({ kind: 'spaceAction', op: 'toggleDynamicLike', dynamicId, liked });
    },
    openDynamicMenu(post, anchor) {
      const items: MenuItemSpec[] = [];
      const actions: (() => void)[] = [];

      if (post.id.trim().length > 0) {
        items.push({ key: 'copy', label: '复制动态链接', icon: 'copy', group: 0 });
        actions.push(() => {
          deps.emitIntent({ kind: 'spaceAction', op: 'copyDynamicLink', dynamicId: post.id });
        });
      }

      const authorMid = post.authorMid.trim();
      const spaceMid = untrack(data)?.mid.trim() ?? '';
      if (authorMid.length > 0 && authorMid !== '0' && authorMid !== spaceMid) {
        items.push({ key: 'author', label: '前往 UP 主空间', icon: 'login', group: 0 });
        actions.push(() => {
          deps.emitIntent({ kind: 'spaceAction', op: 'openAuthor', mid: authorMid });
        });
      }

      items.push({ key: 'refresh', label: '刷新', icon: 'refresh', group: 1 });
      actions.push(() => {
        deps.emitIntent({ kind: 'spaceAction', op: 'refresh' });
      });

      deps.overlay.openMenu({
        kind: 'follow',
        items,
        anchor: anchor ?? DEFAULT_ANCHOR,
        onSelect: (index) => {
          actions[index]?.();
        },
      });
    },
    loadMore() {
      deps.emitIntent({ kind: 'spaceAction', op: 'loadMore' });
    },
    refresh() {
      deps.emitIntent({ kind: 'spaceAction', op: 'refresh' });
    },
    retry(phase) {
      deps.emitIntent({ kind: 'retry', ...(phase !== undefined ? { phase } : {}) });
    },
    retryProfile() {
      deps.emitIntent({ kind: 'spaceAction', op: 'retryProfile' });
    },
    retryFeed() {
      deps.emitIntent({ kind: 'spaceAction', op: 'retryFeed' });
    },
    goLogin() {
      deps.emitIntent({ kind: 'spaceAction', op: 'goLogin' });
    },
    back() {
      deps.emitIntent({ kind: 'spaceAction', op: 'back' });
    },
    reset() {
      batch(() => {
        data(null);
        relationsSheetData(null);
        loadFailure(null);
      });
    },
  };
}
