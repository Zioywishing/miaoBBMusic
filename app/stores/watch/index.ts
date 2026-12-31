/**
 * Application-scoped domain store for `VideoDetail` and `Player` pages.
 *
 * Strictly unidirectional data flow: private signals hold projected state,
 * load failure, and local disclosures; all business mutations emit closed-enum
 * `UiIntent` commands; `reset()` atomically clears state on account switch.
 */

import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { DrawerSectionId } from '../../contracts/drawer';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  EpisodeListTabId,
  WatchProjection,
  WatchQueueItem,
  WatchRelatedItem,
  WatchTabId,
} from '../../contracts/watch';
import { watchEvent } from '../../features/playback/watch';
import {
  openFeedCardMenu,
  resetFeedCardMenuSession,
  setFeedMenuAuthenticated,
} from '../../features/videoCard/feedMenu';
import { emitUiIntent, type AnchorBoxTuple, type UiIntent } from '../../native/uiIntents';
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

export interface WatchStore {
  readonly projection: Accessor<WatchProjection | null>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  readonly availableTabs: Accessor<readonly WatchTabId[]>;
  readonly activeTab: Accessor<WatchTabId>;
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

  sync(next: WatchProjection | null | undefined, externalFailure?: LoadFailure | null): void;
  reset(): void;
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
  openDrawer(section: DrawerSectionId): void;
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

function resolveWatchTabs(proj: WatchProjection): {
  readonly tabs: readonly WatchTabId[];
  readonly active: WatchTabId;
} {
  const detail = proj.detail;
  const eps = proj.episodes;
  const selected = proj.selectedTab !== undefined ? proj.selectedTab : proj.activeTab;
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
      focus: '',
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
    offline: detail?.isOffline === true,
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
      selected: eps.activeList,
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
  const allowed = new Set<WatchTabId>(proj.availableTabs);
  const ordered: WatchTabId[] = [];
  for (const tab of plan.tabs) {
    const id = tab.id as WatchTabId;
    if (allowed.has(id) && !ordered.includes(id)) {
      ordered.push(id);
    }
  }
  for (const id of proj.availableTabs) {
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
  let lastVideoKey = '';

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
    const proj = projectionSig();
    if (proj === null) return 'parts';
    const eps = proj.episodes;
    const local = localEpisodeListSig();
    if (local !== null && eps.availableLists.includes(local)) return local;
    return eps.availableLists.includes(eps.activeList)
      ? eps.activeList
      : (eps.availableLists[0] ?? 'parts');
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
    availableTabs,
    activeTab,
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

    sync(next, externalFailure) {
      const resolved = next ?? null;
      const nextFailure = normalizeLoadFailure(externalFailure ?? resolved?.loadFailure ?? null);
      const nextKey =
        resolved?.detail != null ? `${resolved.detail.videoId}:${resolved.detail.partId}` : '';
      setFeedMenuAuthenticated(resolved?.authenticated === true);

      batch(() => {
        if (nextKey.length > 0 && nextKey !== lastVideoKey) {
          lastVideoKey = nextKey;
          clearPerVideoUiState();
        } else if (resolved !== null) {
          if (localWatchTabSig() === resolved.activeTab) localWatchTabSig(null);
          if (localEpisodeListSig() === resolved.episodes.activeList) localEpisodeListSig(null);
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
      resetFeedCardMenuSession();
      setFeedMenuAuthenticated(false);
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
      const proj = untrack(projectionSig);
      if (proj !== null && !proj.availableTabs.includes(tab)) return;
      localWatchTabSig(tab);
      emit({ kind: 'watchAction', op: 'selectTab', tab });
    },
    selectEpisodeListTab(tab) {
      const proj = untrack(projectionSig);
      if (proj !== null && !proj.episodes.availableLists.includes(tab)) return;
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
    openDrawer: (section) => emit({ kind: 'watchAction', op: 'openDrawer', section }),
  };
}
