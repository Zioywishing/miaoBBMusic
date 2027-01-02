/**
 * Application-scoped domain store for the `Following` community feed page.
 *
 * Strictly unidirectional data flow:
 * - Private signals hold projected host state and load-failure state.
 * - Exposed state consists exclusively of read-only Accessor / computed views.
 * - All mutations flow through `sync()`, `reset()`, typed `FollowingActionIntent`
 *   dispatches, or pure-TS `TsOverlayStore` menus (`openFeedCardMenu` / `openMenu`).
 */

import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { MenuItemSpec } from '../../components/Menu';
import type { DynamicPostProjection } from '../../contracts/community';
import type { FeedCardProjection } from '../../contracts/feed';
import type {
  FollowingFeedType,
  FollowingProjection,
  PortalCreatorProjection,
} from '../../contracts/following';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type { LoadIssue, PageFrame } from '../../contracts/page';
import { openFeedCardMenu, setFeedMenuAuthenticated } from '../../domain/feedMenu';
import type { AnchorBoxTuple, UiIntent } from '../../native/uiIntents';
import { sanitizeCount, sanitizeNonNegative } from '../../utils/collections';
import type { TsOverlayStore } from '../overlay';

export interface FollowingFeedTabOption {
  readonly id: FollowingFeedType;
  readonly label: string;
}

export const FOLLOWING_FEED_TABS: readonly FollowingFeedTabOption[] = Object.freeze([
  { id: 'video', label: '视频' },
  { id: 'all', label: '全部动态' },
  { id: 'draw', label: '图文' },
]);

export type FollowingContentMode =
  | 'loginGate'
  | 'error'
  | 'skeleton'
  | 'empty'
  | 'videos'
  | 'dynamics';

const EMPTY_CREATORS: readonly PortalCreatorProjection[] = Object.freeze([]);
const EMPTY_VIDEOS: readonly FeedCardProjection[] = Object.freeze([]);
const EMPTY_DYNAMICS: readonly DynamicPostProjection[] = Object.freeze([]);
const EMPTY_ISSUES: readonly LoadIssue[] = Object.freeze([]);
const DEFAULT_ANCHOR: AnchorBoxTuple = Object.freeze([0, 0, 44, 44]);

interface RuntimeFrameHints {
  readonly coarse?: boolean | undefined;
  readonly initialScrollY?: number | undefined;
  readonly scrollResetToken?: number | undefined;
}

function readFrameHints(frame: PageFrame | undefined): RuntimeFrameHints {
  if (frame === undefined || typeof frame !== 'object' || frame === null) {
    return {};
  }
  const raw = frame as unknown as Record<string, unknown>;
  return {
    coarse: typeof raw['coarse'] === 'boolean' ? raw['coarse'] : undefined,
    initialScrollY:
      typeof raw['initialScrollY'] === 'number'
        ? sanitizeNonNegative(raw['initialScrollY'])
        : undefined,
    scrollResetToken:
      typeof raw['scrollResetToken'] === 'number'
        ? sanitizeCount(raw['scrollResetToken'])
        : undefined,
  };
}

function normalizeAnchor(anchor?: AnchorBoxTuple): AnchorBoxTuple {
  if (anchor === undefined) return DEFAULT_ANCHOR;
  return [
    Number.isFinite(anchor[0]) ? anchor[0] : 0,
    Number.isFinite(anchor[1]) ? anchor[1] : 0,
    Number.isFinite(anchor[2]) ? Math.max(0, anchor[2]) : 44,
    Number.isFinite(anchor[3]) ? Math.max(0, anchor[3]) : 44,
  ];
}

function isDecimalDigits(value: string): boolean {
  if (value.length === 0) return false;
  for (let i = 0; i < value.length; i++) {
    const code = value.charCodeAt(i);
    if (code < 48 || code > 57) return false;
  }
  return true;
}

export interface FollowingStoreDeps {
  readonly emitIntent: (intent: UiIntent) => void;
  readonly overlay: TsOverlayStore;
  readonly queueVisible: () => boolean;
}

export interface FollowingStore {
  readonly data: Accessor<FollowingProjection | null>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly authenticated: Accessor<boolean>;
  readonly authKnown: Accessor<boolean>;
  readonly loginPrompt: Accessor<boolean>;
  readonly showLoginGate: Accessor<boolean>;
  readonly portalLoading: Accessor<boolean>;
  readonly feedType: Accessor<FollowingFeedType>;
  readonly hostMid: Accessor<string>;
  readonly creators: Accessor<readonly PortalCreatorProjection[]>;
  readonly videos: Accessor<readonly FeedCardProjection[]>;
  readonly dynamics: Accessor<readonly DynamicPostProjection[]>;
  readonly loading: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly appending: Accessor<boolean>;
  readonly hasMore: Accessor<boolean>;
  readonly issues: Accessor<readonly LoadIssue[]>;
  readonly coarse: Accessor<boolean>;
  readonly initialScrollY: Accessor<number>;
  readonly scrollResetToken: Accessor<number>;
  readonly mode: Accessor<FollowingContentMode>;
  readonly contentTransitionKey: Accessor<string>;
  sync(next: FollowingProjection | null | undefined, loadFailure?: LoadFailure | null): void;
  selectCreator(hostMid: string): void;
  openRelations(): void;
  selectFeedType(feedType: FollowingFeedType): void;
  openVideo(index: number): void;
  openAuthor(mid: string): void;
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
  goLogin(): void;
  reset(): void;
}

export function createFollowingStore(deps: FollowingStoreDeps): FollowingStore {
  const dataSig = signal<FollowingProjection | null>(null);
  const loadFailureSig = signal<LoadFailure | null>(null);
  let loadMoreInFlight = false;

  const data: Accessor<FollowingProjection | null> = () => dataSig();
  const loadFailure: Accessor<LoadFailure | null> = () => loadFailureSig();

  const authenticated = computed<boolean>(() => dataSig()?.authenticated === true);
  const authKnown = computed<boolean>(() => dataSig()?.authKnown === true);
  const loginPrompt = computed<boolean>(() => dataSig()?.loginPrompt === true);
  const showLoginGate = computed<boolean>(() => {
    const cur = dataSig();
    if (cur === null) return false;
    return !cur.authenticated && (cur.authKnown || cur.loginPrompt);
  });
  const portalLoading = computed<boolean>(() => dataSig()?.portalLoading === true);
  const feedType = computed<FollowingFeedType>(() => {
    const raw = dataSig()?.feedType;
    return raw === 'all' || raw === 'draw' ? raw : 'video';
  });
  const hostMid = computed<string>(() => dataSig()?.hostMid ?? '');
  const creators = computed<readonly PortalCreatorProjection[]>(
    () => dataSig()?.creators ?? EMPTY_CREATORS,
  );
  const videos = computed<readonly FeedCardProjection[]>(() => dataSig()?.videos ?? EMPTY_VIDEOS);
  const dynamics = computed<readonly DynamicPostProjection[]>(
    () => dataSig()?.dynamics ?? EMPTY_DYNAMICS,
  );
  const loading = computed<boolean>(() => dataSig()?.loading === true);
  const pending = computed<boolean>(() => dataSig()?.pending === true);
  const appending = computed<boolean>(() => dataSig()?.appending === true);
  const hasMore = computed<boolean>(() => dataSig()?.hasMore === true);
  const issues = computed<readonly LoadIssue[]>(() => dataSig()?.issues ?? EMPTY_ISSUES);

  const coarse = computed<boolean>(() => readFrameHints(dataSig()?.frame).coarse === true);
  const initialScrollY = computed<number>(
    () => readFrameHints(dataSig()?.frame).initialScrollY ?? 0,
  );
  const scrollResetToken = computed<number>(
    () => readFrameHints(dataSig()?.frame).scrollResetToken ?? 0,
  );

  const mode = computed<FollowingContentMode>(() => {
    if (showLoginGate()) return 'loginGate';
    if (loadFailureSig()?.phase === 'initial') return 'error';
    const isVideo = feedType() === 'video';
    if (isVideo) {
      if (videos().length > 0) return 'videos';
      return loading() ? 'skeleton' : 'empty';
    }
    if (dynamics().length > 0) return 'dynamics';
    return loading() ? 'skeleton' : 'empty';
  });

  const contentTransitionKey = computed<string>(() => `${feedType()}:${hostMid()}`);

  function sync(next: FollowingProjection | null | undefined, nextFailure?: LoadFailure | null) {
    const normalizedNext = next ?? null;
    const normalizedFailure = normalizeLoadFailure(nextFailure);
    loadMoreInFlight = false;
    if (normalizedNext !== null) {
      setFeedMenuAuthenticated(deps.overlay, normalizedNext.authenticated);
    }
    batch(() => {
      if (untrack(dataSig) !== normalizedNext) {
        dataSig(normalizedNext);
      }
      if (!sameLoadFailure(untrack(loadFailureSig), normalizedFailure)) {
        loadFailureSig(normalizedFailure);
      }
    });
  }

  function selectCreator(rawHostMid: string): void {
    const trimmed = rawHostMid.trim();
    if (trimmed.length > 0 && (!isDecimalDigits(trimmed) || trimmed === '0')) {
      return;
    }
    deps.emitIntent({ kind: 'followingAction', op: 'selectCreator', hostMid: trimmed });
  }

  function openRelations(): void {
    deps.emitIntent({ kind: 'followingAction', op: 'openRelations' });
  }

  function selectFeedType(nextType: FollowingFeedType): void {
    if (untrack(dataSig) !== null && nextType === untrack(feedType)) {
      return;
    }
    deps.emitIntent({ kind: 'followingAction', op: 'selectFeedType', feedType: nextType });
  }

  function openVideo(index: number): void {
    if (!Number.isInteger(index) || index < 0) return;
    deps.emitIntent({ kind: 'followingAction', op: 'openVideo', index });
  }

  function openAuthor(mid: string): void {
    const trimmed = mid.trim();
    if (!isDecimalDigits(trimmed) || trimmed === '0') return;
    deps.emitIntent({ kind: 'followingAction', op: 'openAuthor', mid: trimmed });
  }

  function openCardMenu(card: FeedCardProjection, anchor?: AnchorBoxTuple): void {
    const videoId = card.mediaKey.trim();
    if (videoId.length === 0 || card.canOpenMenu === false) return;
    setFeedMenuAuthenticated(deps.overlay, untrack(authenticated));
    openFeedCardMenu({
      overlay: deps.overlay,
      target: {
        videoId,
        aid: card.aid ?? null,
        author: card.author,
        authorId: card.authorId,
      },
      queueVisible: Boolean(deps.queueVisible()),
      anchor: normalizeAnchor(anchor),
      emitIntent: deps.emitIntent,
      onQueryFacts: (id) => {
        deps.emitIntent({ kind: 'followingAction', op: 'queryCardFacts', videoId: id });
      },
      onQueueNext: (id) => {
        deps.emitIntent({ kind: 'followingAction', op: 'queueNext', videoId: id });
      },
      onEnqueue: (id) => {
        deps.emitIntent({ kind: 'followingAction', op: 'enqueue', videoId: id });
      },
      onAddWatchLater: (id, aid) => {
        deps.emitIntent({
          kind: 'followingAction',
          op: 'addWatchLater',
          videoId: id,
          ...(aid !== undefined && aid !== null ? { aid } : {}),
        });
      },
      onRemoveWatchLater: (id, aid) => {
        deps.emitIntent({
          kind: 'followingAction',
          op: 'removeWatchLater',
          videoId: id,
          ...(aid !== undefined && aid !== null ? { aid } : {}),
        });
      },
      onOpenAuthor: (mid) => openAuthor(mid),
      onBlockAuthor: (id) => {
        deps.emitIntent({ kind: 'followingAction', op: 'blockAuthor', videoId: id });
      },
      onUnblockAuthor: (id) => {
        deps.emitIntent({ kind: 'followingAction', op: 'unblockAuthor', videoId: id });
      },
    });
  }

  function openDynamic(dynamicId: string): void {
    const id = dynamicId.trim();
    if (id.length === 0) return;
    deps.emitIntent({ kind: 'followingAction', op: 'openDynamic', dynamicId: id });
  }

  function openDynamicVideo(dynamicId: string, orig?: boolean): void {
    const id = dynamicId.trim();
    if (id.length === 0) return;
    deps.emitIntent({
      kind: 'followingAction',
      op: 'openDynamicVideo',
      dynamicId: id,
      ...(orig !== undefined ? { orig } : {}),
    });
  }

  function openDynamicImage(dynamicId: string, index: number, orig?: boolean): void {
    const id = dynamicId.trim();
    if (id.length === 0 || !Number.isInteger(index) || index < 0) return;
    deps.emitIntent({
      kind: 'followingAction',
      op: 'openDynamicImage',
      dynamicId: id,
      index,
      ...(orig !== undefined ? { orig } : {}),
    });
  }

  function openDynamicRichLink(dynamicId: string, urlIndex: number, orig?: boolean): void {
    const id = dynamicId.trim();
    if (id.length === 0 || !Number.isInteger(urlIndex) || urlIndex < 0) return;
    deps.emitIntent({
      kind: 'followingAction',
      op: 'openDynamicRichLink',
      dynamicId: id,
      urlIndex,
      ...(orig !== undefined ? { orig } : {}),
    });
  }

  function openDynamicVideoLink(videoId: string): void {
    const trimmed = videoId.trim();
    if (trimmed.length === 0) return;
    deps.emitIntent({ kind: 'go', route: 'detail', params: { videoId: trimmed } });
  }

  function openDynamicAttachment(dynamicId: string, attachmentIndex: number, orig?: boolean): void {
    const id = dynamicId.trim();
    if (id.length === 0 || !Number.isInteger(attachmentIndex) || attachmentIndex < 0) return;
    deps.emitIntent({
      kind: 'followingAction',
      op: 'openDynamicAttachment',
      dynamicId: id,
      attachmentIndex,
      ...(orig !== undefined ? { orig } : {}),
    });
  }

  function openDynamicComments(dynamicId: string): void {
    const id = dynamicId.trim();
    if (id.length === 0) return;
    deps.emitIntent({ kind: 'followingAction', op: 'openDynamicComments', dynamicId: id });
  }

  function toggleDynamicLike(dynamicId: string, liked: boolean): void {
    const id = dynamicId.trim();
    if (id.length === 0) return;
    const cur = untrack(dataSig);
    if (cur !== null && !cur.authenticated) {
      deps.emitIntent({ kind: 'followingAction', op: 'goLogin' });
      return;
    }
    deps.emitIntent({ kind: 'followingAction', op: 'toggleDynamicLike', dynamicId: id, liked });
  }

  function openDynamicMenu(post: DynamicPostProjection, anchor?: AnchorBoxTuple): void {
    const id = post.id.trim();
    const authorMid = post.authorMid.trim();
    const actions: Array<{
      readonly spec: MenuItemSpec;
      readonly run: () => void;
    }> = [];

    if (isDecimalDigits(id)) {
      actions.push({
        spec: { key: 'copy', label: '复制动态链接', icon: 'link', group: 0 },
        run: () => {
          deps.emitIntent({ kind: 'followingAction', op: 'copyDynamicLink', dynamicId: id });
        },
      });
    }
    if (isDecimalDigits(authorMid) && authorMid !== '0') {
      actions.push({
        spec: { key: 'author', label: '查看 UP 主空间', icon: 'login', group: 0 },
        run: () => openAuthor(authorMid),
      });
    }
    actions.push({
      spec: { key: 'refresh', label: '刷新', icon: 'refresh', group: 1 },
      run: () => refresh(),
    });

    deps.overlay.openMenu({
      kind: 'popover',
      items: actions.map((a) => a.spec),
      anchor: normalizeAnchor(anchor),
      onSelect: (index) => {
        actions[index]?.run();
      },
    });
  }

  function loadMore(): void {
    const cur = untrack(dataSig);
    if (cur !== null) {
      if (!cur.hasMore || cur.loading || cur.appending || loadMoreInFlight) {
        return;
      }
      if (untrack(loadFailureSig)?.phase === 'append') {
        return;
      }
    }
    loadMoreInFlight = true;
    deps.emitIntent({ kind: 'followingAction', op: 'loadMore' });
  }

  function refresh(): void {
    loadMoreInFlight = false;
    deps.emitIntent({ kind: 'followingAction', op: 'refresh' });
  }

  function retry(phase?: LoadFailurePhase): void {
    loadMoreInFlight = false;
    deps.emitIntent({
      kind: 'retry',
      ...(phase !== undefined ? { phase } : {}),
    });
  }

  function goLogin(): void {
    deps.emitIntent({ kind: 'followingAction', op: 'goLogin' });
  }

  function reset(): void {
    loadMoreInFlight = false;
    batch(() => {
      dataSig(null);
      loadFailureSig(null);
    });
  }

  return {
    data,
    loadFailure,
    authenticated,
    authKnown,
    loginPrompt,
    showLoginGate,
    portalLoading,
    feedType,
    hostMid,
    creators,
    videos,
    dynamics,
    loading,
    pending,
    appending,
    hasMore,
    issues,
    coarse,
    initialScrollY,
    scrollResetToken,
    mode,
    contentTransitionKey,
    sync,
    selectCreator,
    openRelations,
    selectFeedType,
    openVideo,
    openAuthor,
    openCardMenu,
    openDynamic,
    openDynamicVideo,
    openDynamicImage,
    openDynamicRichLink,
    openDynamicVideoLink,
    openDynamicAttachment,
    openDynamicComments,
    toggleDynamicLike,
    openDynamicMenu,
    loadMore,
    refresh,
    retry,
    goLogin,
    reset,
  };
}
