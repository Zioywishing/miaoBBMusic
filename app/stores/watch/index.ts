/**
 * Application-scoped domain store for `VideoDetail` and `Player` pages.
 *
 * Strictly unidirectional data flow: private signals hold projected state,
 * load failure, and local disclosures; all business mutations emit closed-enum
 * `UiIntent` commands; `reset()` atomically clears state on account switch.
 */

import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import { createSubtitleActions, type SubtitleActions } from '../drawer';
import type { DrawerSectionId } from '../../contracts/drawer';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  EpisodeListTabId,
  WatchErrorState,
  WatchProjection,
  WatchQueueItem,
  WatchRelatedItem,
  WatchTabId,
} from '../../contracts/watch';
import { watchEvent } from '../../domain/watch';
import {
  openFeedCardMenu,
  resetFeedCardMenuSession,
  setFeedMenuAuthenticated,
} from '../../domain/feedMenu';
import {
  emitUiIntent,
  type PlayerActionIntent,
  type AnchorBoxTuple,
  type UiIntent,
} from '../../native/uiIntents';
import type { TsOverlayStore } from '../overlay';

export const INLINE_DOWNLOAD_QUALITIES = Object.freeze([
  { id: 80, label: '1080P' },
  { id: 64, label: '720P' },
  { id: 32, label: '480P' },
  { id: 16, label: '360P' },
] as const);

export interface WatchStoreDeps {
  readonly emitIntent?: ((intent: UiIntent) => void) | undefined;
  readonly overlay?: TsOverlayStore | undefined;
}

export interface WatchFoldState {
  readonly folded: boolean;
  readonly foldY: number;
  readonly bodyOffsetByTab: Readonly<Record<string, number>>;
}

export interface WatchStore {
  readonly projection: Accessor<WatchProjection | null>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly errorState: Accessor<WatchErrorState | null>;
  readonly availableTabs: Accessor<readonly WatchTabId[]>;
  readonly activeTab: Accessor<WatchTabId>;
  readonly availableEpisodeLists: Accessor<readonly EpisodeListTabId[]>;
  readonly activeEpisodeList: Accessor<EpisodeListTabId>;
  readonly infoExpanded: Accessor<boolean>;
  readonly descriptionExpanded: Accessor<boolean>;
  readonly aiSummaryExpanded: Accessor<boolean>;
  readonly tagsExpanded: Accessor<boolean>;
  readonly inlineDownloadOpen: Accessor<boolean>;
  readonly inlineDownloadQuality: Accessor<number>;
  readonly inlineDownloadAudioOnly: Accessor<boolean>;
  readonly episodeFilterQuery: Accessor<string>;
  readonly queueReordering: Accessor<boolean>;
  readonly resumeDismissedLocal: Accessor<boolean>;
  readonly initialScrollSeq: Accessor<number>;

  sync(next: WatchProjection | null | undefined, externalFailure?: LoadFailure | null): void;
  reset(): void;
  getTabScrollOffset(key: string): number;
  setTabScrollOffset(key: string, offsetY: number): void;
  getFoldState(): WatchFoldState;
  recordReadingScroll(tabKey: string, scrollY: number, headerHeight: number): WatchFoldState;
  computeRestoreScrollY(tabKey: string, headerHeight: number): number;
  peekInitialScrollY(): number | null;
  consumeInitialScrollY(tabKey: string, headerHeight: number): number | null;
  resetFoldState(): void;
  toggleInfoExpanded(): void;
  toggleDescriptionExpanded(): void;
  toggleAiSummaryExpanded(): void;
  toggleTagsExpanded(): void;
  setInlineDownloadOpen(open: boolean): void;
  setInlineDownloadQuality(quality: number): void;
  setInlineDownloadAudioOnly(audioOnly: boolean): void;
  setEpisodeFilterQuery(query: string): void;
  toggleQueueReordering(): void;

  back(): void;
  retry(phase?: LoadFailurePhase): void;
  retryDetail(): void;
  playCurrent(): void;
  restartFromZero(): void;
  selectTab(tab: WatchTabId): void;
  selectEpisodeListTab(tab: EpisodeListTabId): void;
  selectPart(partId: string): void;
  selectEpisode(episodeId: string): void;
  selectSeason(seasonId: string): void;
  selectSection(sectionIndex: number): void;
  seekChapter(ms: number): void;
  toggleLike(): void;
  coin(multiply: 1 | 2, selectLike?: boolean): void;
  triple(): void;
  openFavoritesPicker(): void;
  toggleWatchLater(): void;
  enqueueCurrent(): void;
  followAuthor(follow: boolean): void;
  followSeries(follow: boolean): void;
  setPgcFollowStatus(status: 1 | 2 | 3): void;
  copyVideoLink(): void;
  copyProgressLink(): void;
  startInlineDownload(quality?: number, audioOnly?: boolean): void;
  fetchAiSummary(): void;
  toggleAutoNext(enabled: boolean): void;
  queuePlay(item: WatchQueueItem): void;
  queueRemove(item: WatchQueueItem): void;
  queueMove(item: WatchQueueItem, to: number): void;
  queueClear(): void;
  queueCycleMode(): void;
  enqueueAllEpisodes(): void;
  openRelated(index: number): void;
  openRelatedAuthor(mid: string): void;
  retryRelated(): void;
  openRelatedCardMenu(
    item: WatchRelatedItem,
    anchor?: AnchorBoxTuple,
    overlayOverride?: TsOverlayStore,
  ): void;
  openAuthor(mid: string): void;
  searchTag(tagName: string): void;
  openDownloads(): void;
  goLogin(): void;
  resumePlay(partIndex: number, positionMs: number): void;
  dismissResume(): void;
  dismissFocus(): void;
  retryFocus(): void;
  readonly subtitleActions: SubtitleActions;
  playerAction(intent: PlayerActionIntent): void;
  openDrawer(section: DrawerSectionId, anchor?: AnchorBoxTuple | null): void;
}

function isDecimalId(raw: string): boolean {
  const s = raw.trim();
  if (s.length === 0 || s === '0') return false;
  for (let i = 0; i < s.length; i++) {
    const code = s.charCodeAt(i);
    if (code < 48 || code > 57) return false;
  }
  return true;
}

export function classifyWatchErrorState(
  failureReason: string | null | undefined,
): WatchErrorState | null {
  const raw = failureReason?.trim() ?? '';
  if (raw.length === 0) return null;
  const upper = raw.toUpperCase();
  if (
    upper.includes('PLAYBACK_CHEESE_UNSUPPORTED') ||
    upper.includes('CHEESE') ||
    upper.includes('CLASSROOM')
  ) {
    return { kind: 'classroom', retryable: false };
  }
  if (
    upper.includes('PLAYBACK_REGION_RESTRICTED') ||
    upper.includes('GEO_BLOCKED') ||
    upper.includes('REGION') ||
    upper.includes('-10403') ||
    upper.includes('AREA_LIMIT')
  ) {
    return { kind: 'region', retryable: false };
  }
  if (
    upper.includes('PLAYBACK_VIP_OR_CHARGING_REQUIRED') ||
    upper.includes('CHARGING_REQUIRED') ||
    upper.includes('VIP')
  ) {
    return { kind: 'vip', retryable: false };
  }
  return { kind: 'network', retryable: true };
}

function resolveEpisodeLists(proj: WatchProjection): {
  readonly lists: readonly EpisodeListTabId[];
  readonly active: EpisodeListTabId;
} {
  const eps = proj.episodes;
  let lists: EpisodeListTabId[];
  if (eps.availableLists !== undefined) {
    lists = [...eps.availableLists];
  } else {
    lists = [];
    if (eps.chapters.length > 0) lists.push('chapters');
    if (eps.episodes.length > 0 || eps.seasons.length > 1) lists.push('season');
    if (eps.parts.length > 1) lists.push('parts');
    if (eps.queueEnabled && eps.queueItems.length > 0) lists.push('queue');
  }
  const wanted = (eps.requestedList ?? eps.activeList ?? '').trim() as EpisodeListTabId;
  const active = lists.includes(wanted)
    ? wanted
    : lists.includes('season')
      ? 'season'
      : lists.includes('parts')
        ? 'parts'
        : (lists[0] ?? 'parts');
  return { lists, active };
}

function resolveWatchTabs(proj: WatchProjection): {
  readonly tabs: readonly WatchTabId[];
  readonly active: WatchTabId;
} {
  const detail = proj.detail;
  const eps = proj.episodes;
  const epLists = resolveEpisodeLists(proj);
  const selected = proj.selectedTab !== undefined ? proj.selectedTab : (proj.activeTab ?? '');
  const isOffline = detail?.isOffline === true;
  const hasFocus = proj.hasFocusComment === true;
  const plan = watchEvent({
    now: '0',
    discussion: false,
    query: {
      type: 'query',
      route: proj.route,
      oid: detail && detail.aid > 0 ? String(detail.aid) : '',
      replyType: 1,
      commentId: '',
      commentType: 0,
      articleId: '',
      articleOid: '',
      articleType: 0,
      dynamicId: '',
      canonical: '',
      canonicalType: 0,
      video: detail?.videoId ?? '',
      aid: detail && detail.aid > 0 ? String(detail.aid) : '',
      detail: detail !== null,
      focus: hasFocus ? '1' : '',
      focusRoot: '',
      standalone: false,
      thread: '',
      first: true,
      sort: 'hot',
      routeSort: '',
      previous: '',
      loaded: proj.discussion !== null,
      cursor: false,
      show: proj.showComments,
      interact: detail?.canInteract !== false,
    },
    signed: proj.authenticated,
    offline: isOffline,
    hero: 'play',
    loading: proj.loading,
    hasContent: detail !== null,
    playing: proj.attached,
    positioned: false,
    started: proj.attached,
    pending: proj.pending,
    selected,
    tab: '',
    expanded: false,
    description: (detail?.description.length ?? 0) > 0,
    summaryClosed: false,
    summary: proj.aiSummary.available,
    summaryFailed: proj.aiSummary.failed,
    unsupported: false,
    tagsFailed: detail?.tagsFailed === true,
    staff: detail?.staff.length ?? 0,
    preview: detail?.isPreview === true,
    author: (detail?.authorName.length ?? 0) > 0,
    creator: (detail?.authorMid.length ?? 0) > 0,
    own: false,
    pgc: detail?.isPgc === true,
    season: eps.episodes.length > 0,
    seasonType: detail?.seasonType ?? 0,
    followStatus: detail?.pgcFollowStatus ?? 0,
    following: detail?.isFollowingAuthor === true,
    optedIn: detail?.pgcOptedIn === true,
    liked: detail?.liked === true,
    coined: String(detail?.coined ?? 0),
    saved: detail?.saved === true,
    episode: detail?.episodeId ?? '',
    part: eps.currentPartIndex >= 0 ? eps.currentPartIndex : null,
    hasPart: eps.parts.length > 0,
    resume: null,
    queue: {
      parts: eps.parts.length,
      chapters: eps.chapters.length,
      showChapters: proj.showChapters,
      episodes: eps.episodes.length,
      declared: '',
      seasons: eps.seasons.length,
      sections: eps.sections.length,
      preferred: null,
      current: eps.currentQueueIndex >= 0 ? eps.currentQueueIndex : null,
      items: eps.queueItems.length,
      index: '',
      selected: epLists.active,
      mode: eps.playMode,
      enabled: eps.queueEnabled,
      editing: false,
      auto: eps.autoNext,
      defaultAuto: true,
    },
    badges: true,
    related: proj.showRelated,
    subtitles: proj.showSubtitles,
    supplemented: proj.supplemented,
    relatedEmpty: proj.related.items.length === 0,
    relatedFailed: proj.related.failed,
    closed: false,
    commentFailed: false,
    moreFailed: false,
    cursor: false,
    end: false,
    dismissed: false,
    thread: false,
    error: { classroom: false, region: false, vip: false },
  });
  const derivedAvailable: WatchTabId[] = [];
  if (!isOffline && (proj.showComments || hasFocus)) derivedAvailable.push('comments');
  if (epLists.lists.length > 0) derivedAvailable.push('queue');
  if (!isOffline && proj.showRelated) derivedAvailable.push('related');
  if (proj.showSubtitles) derivedAvailable.push('subtitles');
  const allowedList: readonly WatchTabId[] = proj.availableTabs ?? derivedAvailable;
  const allowed = new Set<WatchTabId>(allowedList);
  const ordered: WatchTabId[] = [];
  for (const tab of plan.tabs) {
    const id = tab.id as WatchTabId;
    if (allowed.has(id) && !ordered.includes(id)) {
      ordered.push(id);
    }
  }
  for (const id of allowedList) {
    if (!ordered.includes(id)) ordered.push(id);
  }
  const tabs: readonly WatchTabId[] = ordered.length > 0 ? ordered : ['comments'];
  const planActive = plan.active as WatchTabId;
  const active =
    selected.length > 0 && tabs.includes(selected as WatchTabId)
      ? (selected as WatchTabId)
      : tabs.includes(planActive)
        ? planActive
        : (tabs[0] ?? 'comments');
  return { tabs, active };
}

export function createWatchStore(deps: WatchStoreDeps = {}): WatchStore {
  const emit = (intent: UiIntent): void => {
    (deps.emitIntent ?? emitUiIntent)(intent);
  };

  const projectionSig = signal<WatchProjection | null>(null);
  const loadFailureSig = signal<LoadFailure | null>(null);
  const localWatchTabSig = signal<WatchTabId | null>(null);
  const localEpisodeListSig = signal<EpisodeListTabId | null>(null);
  const infoExpandedSig = signal(false);
  const descriptionExpandedSig = signal(false);
  const aiSummaryExpandedSig = signal(false);
  const tagsExpandedSig = signal(false);
  const inlineDownloadOpenSig = signal(false);
  const inlineDownloadQualitySig = signal(80);
  const inlineDownloadAudioOnlySig = signal(false);
  const episodeFilterQuerySig = signal('');
  const queueReorderingSig = signal(false);
  const resumeDismissedLocalSig = signal(false);
  const initialScrollSeqSig = signal(0);
  let folded = false;
  let foldY = 0;
  const bodyOffsetByTab = new Map<string, number>();
  let lastVideoKey = '';
  let pendingInitialScrollY: number | null = null;
  let lastScrollResetToken: number | null = null;

  const errorState = computed<WatchErrorState | null>(() => {
    const proj = projectionSig();
    if (proj === null || proj.loading || proj.detail !== null) return null;
    if (proj.errorState != null) return proj.errorState;
    const reason = proj.failureReason ?? loadFailureSig()?.message;
    return classifyWatchErrorState(reason);
  });

  const resolvedEpisodeLists = computed(() => {
    const proj = projectionSig();
    if (proj === null) {
      return { lists: [] as readonly EpisodeListTabId[], active: 'parts' as EpisodeListTabId };
    }
    return resolveEpisodeLists(proj);
  });

  const availableEpisodeLists = computed<readonly EpisodeListTabId[]>(
    () => resolvedEpisodeLists().lists,
  );

  const resolvedTabs = computed(() => {
    const proj = projectionSig();
    if (proj === null) {
      return { tabs: ['comments'] as readonly WatchTabId[], active: 'comments' as WatchTabId };
    }
    return resolveWatchTabs(proj);
  });

  const availableTabs = computed<readonly WatchTabId[]>(() => resolvedTabs().tabs);

  const activeTab = computed<WatchTabId>(() => {
    const { tabs, active } = resolvedTabs();
    const local = localWatchTabSig();
    if (local !== null && tabs.includes(local)) return local;
    return active;
  });

  const activeEpisodeList = computed<EpisodeListTabId>(() => {
    const { lists, active } = resolvedEpisodeLists();
    const local = localEpisodeListSig();
    if (local !== null && lists.includes(local)) return local;
    return active;
  });

  const clearPerVideoUiState = (): void => {
    localWatchTabSig(null);
    localEpisodeListSig(null);
    infoExpandedSig(false);
    descriptionExpandedSig(false);
    aiSummaryExpandedSig(false);
    tagsExpandedSig(false);
    inlineDownloadOpenSig(false);
    episodeFilterQuerySig('');
    queueReorderingSig(false);
    resumeDismissedLocalSig(false);
    folded = false;
    foldY = 0;
    bodyOffsetByTab.clear();
  };

  const getFoldState = (): WatchFoldState => {
    const offsets: Record<string, number> = {};
    for (const [k, v] of bodyOffsetByTab.entries()) {
      offsets[k] = v;
    }
    return {
      folded,
      foldY,
      bodyOffsetByTab: offsets,
    };
  };

  const recordReadingScroll = (
    tabKey: string,
    rawScrollY: number,
    rawHeaderHeight: number,
  ): WatchFoldState => {
    const scrollY = Number.isFinite(rawScrollY) ? Math.max(0, rawScrollY) : 0;
    const headerH = Number.isFinite(rawHeaderHeight) ? Math.max(0, rawHeaderHeight) : 0;
    if (headerH > 0 ? scrollY >= headerH : scrollY > 0) {
      folded = true;
      foldY = headerH;
      if (tabKey.length > 0) {
        bodyOffsetByTab.set(tabKey, Math.max(0, scrollY - headerH));
      }
    } else {
      folded = false;
      foldY = scrollY;
      if (tabKey.length > 0) {
        bodyOffsetByTab.set(tabKey, 0);
      }
    }
    return getFoldState();
  };

  const computeRestoreScrollY = (tabKey: string, rawHeaderHeight: number): number => {
    if (pendingInitialScrollY !== null && pendingInitialScrollY > 0) {
      return pendingInitialScrollY;
    }
    const headerH = Number.isFinite(rawHeaderHeight) ? Math.max(0, rawHeaderHeight) : 0;
    const savedBodyY = tabKey.length > 0 ? (bodyOffsetByTab.get(tabKey) ?? 0) : 0;
    return folded ? headerH + savedBodyY : Math.min(foldY, headerH);
  };

  const peekInitialScrollY = (): number | null => pendingInitialScrollY;

  const consumeInitialScrollY = (tabKey: string, rawHeaderHeight: number): number | null => {
    if (pendingInitialScrollY === null) return null;
    const targetY = pendingInitialScrollY;
    pendingInitialScrollY = null;
    recordReadingScroll(tabKey, targetY, rawHeaderHeight);
    return targetY;
  };

  const resetFoldState = (): void => {
    folded = false;
    foldY = 0;
    bodyOffsetByTab.clear();
  };

  const requireAuthDetail = (): WatchProjection | null => {
    const proj = untrack(projectionSig);
    if (proj === null || proj.detail === null) return null;
    if (!proj.authenticated) {
      emit({ kind: 'go', route: 'login' });
      return null;
    }
    return proj;
  };

  const openAuthor = (mid: string): void => {
    const trimmed = mid.trim();
    if (isDecimalId(trimmed)) emit({ kind: 'watchAction', op: 'openAuthor', mid: trimmed });
  };

  const openRelatedAuthor = (mid: string): void => {
    const trimmed = mid.trim();
    if (isDecimalId(trimmed)) emit({ kind: 'watchAction', op: 'openRelatedAuthor', mid: trimmed });
  };

  return {
    projection: () => projectionSig(),
    loadFailure: () => loadFailureSig(),
    errorState,
    availableTabs,
    activeTab,
    availableEpisodeLists,
    activeEpisodeList,
    infoExpanded: () => infoExpandedSig(),
    descriptionExpanded: () => descriptionExpandedSig(),
    aiSummaryExpanded: () => aiSummaryExpandedSig(),
    tagsExpanded: () => tagsExpandedSig(),
    inlineDownloadOpen: () => inlineDownloadOpenSig(),
    inlineDownloadQuality: () => inlineDownloadQualitySig(),
    inlineDownloadAudioOnly: () => inlineDownloadAudioOnlySig(),
    episodeFilterQuery: () => episodeFilterQuerySig(),
    queueReordering: () => queueReorderingSig(),
    resumeDismissedLocal: () => resumeDismissedLocalSig(),
    initialScrollSeq: () => initialScrollSeqSig(),

    getTabScrollOffset(key: string): number {
      return bodyOffsetByTab.get(key) ?? 0;
    },
    setTabScrollOffset(key: string, offsetY: number): void {
      if (key.length === 0 || !Number.isFinite(offsetY)) return;
      bodyOffsetByTab.set(key, Math.max(0, offsetY));
    },
    getFoldState,
    recordReadingScroll,
    computeRestoreScrollY,
    peekInitialScrollY,
    consumeInitialScrollY,
    resetFoldState,

    sync(next, externalFailure) {
      const resolved = next ?? null;
      const rawFailure = normalizeLoadFailure(externalFailure ?? resolved?.loadFailure ?? null);
      const classified =
        resolved !== null && !resolved.loading && resolved.detail === null
          ? (resolved.errorState ??
            classifyWatchErrorState(resolved.failureReason ?? rawFailure?.message))
          : null;
      const nextFailure =
        rawFailure !== null && classified !== null && rawFailure.retryable !== classified.retryable
          ? { ...rawFailure, retryable: classified.retryable }
          : rawFailure;
      const nextKey =
        resolved?.detail != null ? `${resolved.detail.videoId}:${resolved.detail.partId}` : '';
      const rawInitY =
        resolved !== null && Number.isFinite(resolved.initialScrollY)
          ? Math.max(0, resolved.initialScrollY)
          : 0;
      const nextResetToken =
        resolved !== null && Number.isFinite(resolved.scrollResetToken)
          ? resolved.scrollResetToken
          : 0;
      setFeedMenuAuthenticated(deps.overlay, resolved?.authenticated === true);

      batch(() => {
        if (nextKey.length > 0 && nextKey !== lastVideoKey) {
          lastVideoKey = nextKey;
          lastScrollResetToken = nextResetToken;
          clearPerVideoUiState();
          if (rawInitY > 0) {
            pendingInitialScrollY = rawInitY;
            initialScrollSeqSig(untrack(initialScrollSeqSig) + 1);
          } else {
            pendingInitialScrollY = null;
          }
        } else if (resolved !== null) {
          if (lastScrollResetToken !== null && nextResetToken !== lastScrollResetToken) {
            lastScrollResetToken = nextResetToken;
            resetFoldState();
            pendingInitialScrollY = rawInitY;
            initialScrollSeqSig(untrack(initialScrollSeqSig) + 1);
          } else if (nextKey.length === 0 && rawInitY > 0 && pendingInitialScrollY === null) {
            lastScrollResetToken = nextResetToken;
            pendingInitialScrollY = rawInitY;
            initialScrollSeqSig(untrack(initialScrollSeqSig) + 1);
          }
          const resolvedTab = resolved.selectedTab ?? resolved.activeTab;
          if (localWatchTabSig() === resolvedTab) localWatchTabSig(null);
          const resolvedList = resolved.episodes.requestedList ?? resolved.episodes.activeList;
          if (localEpisodeListSig() === resolvedList) localEpisodeListSig(null);
          if (resolved.resumePrompt === null && resumeDismissedLocalSig()) {
            resumeDismissedLocalSig(false);
          }
        }
        projectionSig(resolved);
        if (!sameLoadFailure(untrack(loadFailureSig), nextFailure)) loadFailureSig(nextFailure);
      });
    },

    reset() {
      lastVideoKey = '';
      pendingInitialScrollY = null;
      lastScrollResetToken = null;
      resetFeedCardMenuSession(deps.overlay);
      setFeedMenuAuthenticated(deps.overlay, false);
      batch(() => {
        projectionSig(null);
        loadFailureSig(null);
        clearPerVideoUiState();
        inlineDownloadQualitySig(80);
        inlineDownloadAudioOnlySig(false);
      });
    },

    toggleInfoExpanded: () => infoExpandedSig(!untrack(infoExpandedSig)),
    toggleDescriptionExpanded: () => descriptionExpandedSig(!untrack(descriptionExpandedSig)),
    toggleAiSummaryExpanded() {
      const next = !untrack(aiSummaryExpandedSig);
      aiSummaryExpandedSig(next);
      const ai = untrack(projectionSig)?.aiSummary;
      if (
        next &&
        ai !== undefined &&
        ai.available &&
        !ai.loading &&
        !ai.unsupported &&
        ai.summary.length === 0 &&
        ai.outlines.length === 0
      ) {
        emit({ kind: 'watchAction', op: 'fetchAiSummary' });
      }
    },
    toggleTagsExpanded: () => tagsExpandedSig(!untrack(tagsExpandedSig)),
    setInlineDownloadOpen: (open) => inlineDownloadOpenSig(open),
    setInlineDownloadQuality(quality) {
      if (Number.isFinite(quality) && quality > 0) inlineDownloadQualitySig(Math.floor(quality));
    },
    setInlineDownloadAudioOnly: (audioOnly) => inlineDownloadAudioOnlySig(audioOnly),
    setEpisodeFilterQuery: (query) => episodeFilterQuerySig(query),
    toggleQueueReordering: () => queueReorderingSig(!untrack(queueReorderingSig)),

    back: () => emit({ kind: 'back' }),
    retry: (phase) => emit(phase !== undefined ? { kind: 'retry', phase } : { kind: 'retry' }),
    retryDetail: () => emit({ kind: 'watchAction', op: 'retryDetail' }),
    playCurrent: () => emit({ kind: 'watchAction', op: 'playCurrent' }),
    restartFromZero: () => emit({ kind: 'watchAction', op: 'restartFromZero' }),

    selectTab(tab) {
      if (!untrack(availableTabs).includes(tab)) return;
      localWatchTabSig(tab);
      emit({ kind: 'watchAction', op: 'selectTab', tab });
    },
    selectEpisodeListTab(tab) {
      if (!untrack(availableEpisodeLists).includes(tab)) return;
      batch(() => {
        localEpisodeListSig(tab);
        episodeFilterQuerySig('');
        if (tab !== 'queue') queueReorderingSig(false);
      });
      emit({ kind: 'watchAction', op: 'selectEpisodeListTab', tab });
    },
    selectPart(partId) {
      const id = partId.trim();
      if (id.length > 0) emit({ kind: 'watchAction', op: 'selectPart', partId: id });
    },
    selectEpisode(episodeId) {
      const id = episodeId.trim();
      if (id.length > 0) emit({ kind: 'watchAction', op: 'selectEpisode', episodeId: id });
    },
    selectSeason(seasonId) {
      const id = seasonId.trim();
      if (id.length > 0) emit({ kind: 'watchAction', op: 'selectSeason', seasonId: id });
    },
    selectSection(sectionIndex) {
      if (!Number.isInteger(sectionIndex) || sectionIndex < 0) return;
      episodeFilterQuerySig('');
      emit({ kind: 'watchAction', op: 'selectSection', sectionIndex });
    },
    seekChapter(ms) {
      if (Number.isFinite(ms) && ms >= 0) {
        emit({ kind: 'watchAction', op: 'seekChapter', ms: Math.floor(ms) });
      }
    },

    toggleLike() {
      const proj = requireAuthDetail();
      if (proj?.detail == null || !proj.detail.canInteract) return;
      emit({ kind: 'watchAction', op: 'interact', action: proj.detail.liked ? 'unlike' : 'like' });
    },
    coin(multiply, selectLike = false) {
      const proj = requireAuthDetail();
      if (proj?.detail == null || !proj.detail.canInteract || proj.detail.coined + multiply > 2) {
        return;
      }
      emit({ kind: 'watchAction', op: 'interact', action: 'coin', multiply, selectLike });
    },
    triple() {
      const proj = requireAuthDetail();
      if (proj?.detail == null || !proj.detail.canInteract || proj.detail.coined >= 2) return;
      emit({
        kind: 'watchAction',
        op: 'interact',
        action: 'triple',
        multiply: 2,
        selectLike: true,
      });
    },
    openFavoritesPicker() {
      if (untrack(projectionSig)?.detail?.canInteract) {
        emit({ kind: 'watchAction', op: 'openFavoritesPicker' });
      }
    },
    toggleWatchLater() {
      const proj = requireAuthDetail();
      if (proj?.detail?.canInteract) emit({ kind: 'watchAction', op: 'toggleWatchLater' });
    },
    enqueueCurrent: () => emit({ kind: 'watchAction', op: 'enqueueCurrent' }),
    followAuthor(follow) {
      const proj = requireAuthDetail();
      if (proj?.detail == null || proj.detail.isPgc || proj.detail.isOwnVideo) return;
      emit({ kind: 'watchAction', op: 'followAuthor', follow });
    },
    followSeries(follow) {
      const proj = requireAuthDetail();
      if (proj?.detail?.isPgc) emit({ kind: 'watchAction', op: 'followSeries', follow });
    },
    setPgcFollowStatus(status) {
      const proj = requireAuthDetail();
      if (proj?.detail?.isPgc) emit({ kind: 'watchAction', op: 'setPgcFollowStatus', status });
    },
    copyVideoLink: () => emit({ kind: 'watchAction', op: 'copyVideoLink' }),
    copyProgressLink: () => emit({ kind: 'watchAction', op: 'copyProgressLink' }),
    startInlineDownload(quality, audioOnly) {
      emit({
        kind: 'watchAction',
        op: 'startInlineDownload',
        quality: Math.max(0, Math.floor(quality ?? untrack(inlineDownloadQualitySig))),
        audioOnly: audioOnly ?? untrack(inlineDownloadAudioOnlySig),
      });
    },
    fetchAiSummary: () => emit({ kind: 'watchAction', op: 'fetchAiSummary' }),
    toggleAutoNext: (enabled) => emit({ kind: 'watchAction', op: 'toggleAutoNext', enabled }),
    queuePlay(item) {
      if (item.videoId.trim().length > 0) {
        emit({
          kind: 'watchAction',
          op: 'queuePlay',
          index: item.index,
          videoId: item.videoId,
          partId: item.partId,
        });
      }
    },
    queueRemove(item) {
      if (item.videoId.trim().length > 0) {
        emit({
          kind: 'watchAction',
          op: 'queueRemove',
          index: item.index,
          videoId: item.videoId,
          partId: item.partId,
        });
      }
    },
    queueMove(item, to) {
      if (item.videoId.trim().length > 0 && Number.isInteger(to) && to >= 0 && to !== item.index) {
        emit({
          kind: 'watchAction',
          op: 'queueMove',
          index: item.index,
          to,
          videoId: item.videoId,
          partId: item.partId,
        });
      }
    },
    queueClear() {
      queueReorderingSig(false);
      emit({ kind: 'watchAction', op: 'queueClear' });
    },
    queueCycleMode: () => emit({ kind: 'watchAction', op: 'queueCycleMode' }),
    enqueueAllEpisodes: () => emit({ kind: 'watchAction', op: 'enqueueAllEpisodes' }),
    openRelated(index) {
      if (Number.isInteger(index) && index >= 0) {
        emit({ kind: 'watchAction', op: 'openRelated', index });
      }
    },
    openRelatedAuthor,
    retryRelated: () => emit({ kind: 'watchAction', op: 'retryRelated' }),
    openRelatedCardMenu(item, anchor, overlayOverride) {
      openFeedCardMenu({
        overlay: overlayOverride ?? deps.overlay,
        target: {
          videoId: item.videoId,
          aid: item.aid > 0 ? item.aid : null,
          author: item.authorName,
          authorId: item.authorMid,
        },
        queueVisible: untrack(projectionSig)?.episodes.queueEnabled === true,
        anchor,
        emitIntent: emit,
        onQueryFacts: (videoId) => emit({ kind: 'watchAction', op: 'queryCardFacts', videoId }),
        onQueueNext: (videoId) => emit({ kind: 'watchAction', op: 'queueNext', videoId }),
        onEnqueue: (videoId) => emit({ kind: 'watchAction', op: 'enqueue', videoId }),
        onAddWatchLater: (videoId, aid) =>
          emit({ kind: 'watchAction', op: 'addWatchLater', videoId, aid }),
        onRemoveWatchLater: (videoId, aid) =>
          emit({ kind: 'watchAction', op: 'removeWatchLater', videoId, aid }),
        onOpenAuthor: openRelatedAuthor,
        onBlockAuthor: (videoId) => emit({ kind: 'watchAction', op: 'blockAuthor', videoId }),
        onUnblockAuthor: (videoId) => emit({ kind: 'watchAction', op: 'unblockAuthor', videoId }),
      });
    },
    openAuthor,
    searchTag(tagName) {
      const q = tagName.trim();
      if (q.length > 0) emit({ kind: 'go', route: 'search', params: { query: q } });
    },
    openDownloads: () => emit({ kind: 'go', route: 'downloads' }),
    goLogin: () => emit({ kind: 'go', route: 'login' }),
    resumePlay(partIndex, positionMs) {
      if (!Number.isInteger(partIndex) || partIndex < 0 || !Number.isFinite(positionMs)) return;
      resumeDismissedLocalSig(true);
      emit({
        kind: 'watchAction',
        op: 'resumePlay',
        partIndex,
        positionMs: Math.max(0, Math.floor(positionMs)),
      });
    },
    dismissResume() {
      resumeDismissedLocalSig(true);
      emit({ kind: 'watchAction', op: 'dismissResume' });
    },
    dismissFocus: () => emit({ kind: 'watchAction', op: 'dismissFocus' }),
    retryFocus: () => emit({ kind: 'watchAction', op: 'retryFocus' }),
    subtitleActions: createSubtitleActions(emit),
    playerAction: emit,
    openDrawer: (section, anchor) =>
      emit({
        kind: 'watchAction',
        op: 'openDrawer',
        section,
        ...(anchor !== undefined ? { anchor } : {}),
      }),
  };
}
