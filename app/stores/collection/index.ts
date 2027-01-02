/**
 * Application-scoped domain store for the `Collection` creator series/archive page.
 *
 * Strictly enforces unidirectional data flow and delegates episode card menus
 * to the shared pure-TS `openFeedCardMenu` helper.
 */

import { batch, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { CollectionProjection } from '../../contracts/collection';
import type { FeedCardProjection } from '../../contracts/feed';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import { openFeedCardMenu, setFeedMenuAuthenticated } from '../../domain/feedMenu';
import type { AnchorBoxTuple, UiIntent } from '../../native/uiIntents';
import type { TsOverlayStore } from '../overlay';

export interface CollectionStoreDeps {
  readonly emitIntent: (intent: UiIntent) => void;
  readonly overlay: TsOverlayStore;
  readonly queueVisible: () => boolean;
}

export interface CollectionStore {
  readonly data: Accessor<CollectionProjection | null>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly queueVisible: () => boolean;
  sync(next: CollectionProjection | null | undefined, loadFailure?: LoadFailure | null): void;
  openVideo(index: number): void;
  openAuthor(mid: string): void;
  openCardMenu(card: FeedCardProjection, anchor?: AnchorBoxTuple): void;
  playAll(): void;
  enqueueAll(): void;
  loadMore(): void;
  refresh(): void;
  retry(phase?: LoadFailurePhase): void;
  back(): void;
  reset(): void;
}

const DEFAULT_ANCHOR: AnchorBoxTuple = Object.freeze([0, 0, 44, 44]);

export function createCollectionStore(deps: CollectionStoreDeps): CollectionStore {
  const data = signal<CollectionProjection | null>(null);
  const loadFailure = signal<LoadFailure | null>(null);

  return {
    data,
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
    openVideo(index) {
      deps.emitIntent({ kind: 'collectionAction', op: 'openVideo', index });
    },
    openAuthor(mid) {
      const trimmed = mid.trim();
      if (trimmed.length === 0 || trimmed === '0') return;
      deps.emitIntent({ kind: 'collectionAction', op: 'openAuthor', mid: trimmed });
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
          deps.emitIntent({ kind: 'collectionAction', op: 'queryCardFacts', videoId }),
        onQueueNext: (videoId) =>
          deps.emitIntent({ kind: 'collectionAction', op: 'queueNext', videoId }),
        onEnqueue: (videoId) =>
          deps.emitIntent({ kind: 'collectionAction', op: 'enqueue', videoId }),
        onAddWatchLater: (videoId, aid) =>
          deps.emitIntent({ kind: 'collectionAction', op: 'addWatchLater', videoId, aid }),
        onRemoveWatchLater: (videoId, aid) =>
          deps.emitIntent({ kind: 'collectionAction', op: 'removeWatchLater', videoId, aid }),
        onOpenAuthor: (mid) => deps.emitIntent({ kind: 'collectionAction', op: 'openAuthor', mid }),
        onBlockAuthor: (videoId) =>
          deps.emitIntent({ kind: 'collectionAction', op: 'blockAuthor', videoId }),
        onUnblockAuthor: (videoId) =>
          deps.emitIntent({ kind: 'collectionAction', op: 'unblockAuthor', videoId }),
      });
    },
    playAll() {
      deps.emitIntent({ kind: 'collectionAction', op: 'playAll' });
    },
    enqueueAll() {
      deps.emitIntent({ kind: 'collectionAction', op: 'enqueueAll' });
    },
    loadMore() {
      deps.emitIntent({ kind: 'collectionAction', op: 'loadMore' });
    },
    refresh() {
      deps.emitIntent({ kind: 'collectionAction', op: 'refresh' });
    },
    retry(phase) {
      deps.emitIntent({ kind: 'retry', ...(phase !== undefined ? { phase } : {}) });
    },
    back() {
      deps.emitIntent({ kind: 'back' });
    },
    reset() {
      batch(() => {
        data(null);
        loadFailure(null);
      });
    },
  };
}
