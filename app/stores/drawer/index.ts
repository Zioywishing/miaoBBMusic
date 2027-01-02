import { drawerLayout } from '../../domain/drawerLayout';
/**
 * Application-scoped reactive store (`DrawerStore`) for `PlayerDrawerHost`,
 * `TrackPanel`, `DownloadDrawer`, and `ExtensionDrawer`.
 *
 * Owned as a singleton by `app/createOwners.ts` with atomic `reset()` on account switch.
 */

import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type {
  DrawerFacts,
  DownloadCandidateItem,
  DrawerSectionId,
  PlayerDrawerProjection,
} from '../../contracts/drawer';
import type { EpisodeListTabId } from '../../contracts/watch';
import {
  UI_INTENT_LIMITS,
  clampUnicodeChars,
  emitUiIntent,
  type DrawerActionIntent,
  type ExtensionGraphOpKind,
  type UiIntentEmitter,
} from '../../native/uiIntents';
import { sameStringList } from '../../utils/collections';
import type { TsOverlayStore } from '../overlay';

export const DRAWER_BATCH_DOWNLOAD_LIMIT = 30;
export const DRAWER_DANMAKU_COLORS = Object.freeze([
  '#FFFFFF',
  '#FE0302',
  '#FF7204',
  '#FFFF00',
  '#00CD00',
  '#66CCFF',
  '#CC0273',
  '#89D5FF',
] as const);

const EMPTY_IDS: readonly string[] = Object.freeze([]);
const HEX_COLOR_RE = /^#[0-9A-Fa-f]{6}$/;

export type DrawerTrackRetryTarget = Extract<
  DrawerActionIntent,
  { readonly op: 'tracksRetry' }
>['target'];
export type DrawerLyricOpKind = Extract<
  DrawerActionIntent,
  { readonly op: 'tracksLyricOp' }
>['lyricOp'];

export interface DrawerStoreDeps {
  readonly emitIntent?: UiIntentEmitter | undefined;
  readonly overlay?: TsOverlayStore | undefined;
}

export function isDownloadCandidateSelectable(
  candidate: Pick<DownloadCandidateItem, 'videoStatus' | 'audioStatus'>,
  audioOnly: boolean,
): boolean {
  const status = (audioOnly ? candidate.audioStatus : candidate.videoStatus).trim();
  return status === '' || status === 'none' || status === 'failed';
}

export interface DrawerStore {
  readonly projection: Accessor<PlayerDrawerProjection | null>;
  readonly selectedPartIds: Accessor<readonly string[]>;
  readonly downloadQuality: Accessor<number>;
  readonly downloadAudioOnly: Accessor<boolean>;
  readonly eligibleDownloadPartIds: Accessor<readonly string[]>;
  readonly allDownloadsSelected: Accessor<boolean>;
  readonly danmakuDraft: Accessor<string>;
  readonly danmakuMode: Accessor<1 | 4 | 5>;
  readonly danmakuColor: Accessor<string>;
  readonly queueSearchQuery: Accessor<string>;
  readonly availableQueueTabs: Accessor<readonly EpisodeListTabId[]>;
  readonly queueTab: Accessor<EpisodeListTabId>;
  readonly queueReorderMode: Accessor<boolean>;
  readonly subtitleSearchQuery: Accessor<string>;
  readonly bookmarkDraft: Accessor<string>;
  readonly sceneDraft: Accessor<string>;
  readonly sceneManageMode: Accessor<boolean>;
  readonly pluginOrderExpanded: Accessor<boolean>;
  readonly isExitFrozen: Accessor<boolean>;
  sync(next: DrawerFacts | PlayerDrawerProjection | null): void;
  settleExit(): void;
  reset(): void;
  close(): void;
  selectSection(section: DrawerSectionId): void;
  goBack(): void;
  setQuality(quality: number): void;
  setAudioQuality(quality: number): void;
  setLine(index: number): void;
  setSpeed(speed: number): void;
  setVolume(volume: number): void;
  toggleMute(): void;
  setAudioFocus(enabled: boolean): void;
  screenshot(): void;
  goLogin(): void;
  seekSubtitle(ms: number): void;
  setAspect(ratio: 'fit' | 'fill' | '16:9' | '4:3'): void;
  setMirror(enabled: boolean): void;
  setSleepMinutes(minutes: number): void;
  setSleepStopAt(mode: 'off' | 'end-of-track' | 'end-of-queue'): void;
  setLoopA(): void;
  setLoopB(): void;
  clearLoop(): void;
  setBookmarkDraft(text: string): void;
  addBookmark(label?: string): void;
  removeBookmark(id: string): void;
  seekBookmark(ms: number): void;
  setDanmakuEnabled(enabled: boolean): void;
  setSubtitlesEnabled(enabled: boolean): void;
  setChaptersEnabled(enabled: boolean): void;
  setDanmakuStyleToggle(key: 'top' | 'bottom' | 'scroll' | 'overlap', value: boolean): void;
  setDanmakuStyleNumber(key: 'opacity' | 'area' | 'fontSize' | 'speed', value: number): void;
  setDanmakuDraft(text: string): void;
  setDanmakuMode(mode: 1 | 4 | 5): void;
  setDanmakuColor(color: string): void;
  sendDanmaku(): boolean;
  selectPrimaryTrack(track: string | null): void;
  selectSecondaryTrack(track: string | null): void;
  setSubtitleOffset(ms: number): void;
  retryTrack(target: DrawerTrackRetryTarget): void;
  tracksManual(): void;
  lyricOp(
    lyricOp: DrawerLyricOpKind,
    opts?: {
      readonly line?: number | undefined;
      readonly input?: string | undefined;
      readonly version?: number | undefined;
    },
  ): void;
  setSubtitleSearchQuery(query: string): void;
  setQueueSearchQuery(query: string): void;
  setQueueTab(tab: EpisodeListTabId): void;
  toggleQueueReorderMode(): void;
  queueCycleMode(): void;
  queueToggleAutoNext(enabled: boolean): void;
  queueClear(): void;
  enqueueAllEpisodes(): void;
  queuePlay(index: number, videoId: string, partId: string): void;
  queueRemove(index: number, videoId: string, partId: string): void;
  queueMove(index: number, to: number, videoId: string, partId: string): void;
  selectQueueRow(index: number): void;
  selectPart(partId: string): void;
  selectEpisode(episodeId: string): void;
  selectSeason(seasonId: string): void;
  selectSectionIndex(sectionIndex: number): void;
  seekChapter(ms: number): void;
  isPartSelected(partId: string): boolean;
  setDownloadQuality(quality: number): void;
  setDownloadAudioOnly(audioOnly: boolean): void;
  toggleDownloadPart(partId: string): void;
  toggleSelectAllDownloads(): void;
  submitBatchDownload(): boolean;
  setPluginBypass(enabled: boolean): void;
  movePlugin(id: string, delta: -1 | 1): void;
  openExtension(id: string): void;
  setSceneDraft(name: string): void;
  toggleSceneManageMode(): void;
  togglePluginOrderExpanded(): void;
  saveScene(name?: string): boolean;
  restoreScene(id: string): void;
  overwriteScene(id: string): void;
  renameScene(id: string, name: string): boolean;
  copyScene(id: string, name: string): boolean;
  deleteScene(id: string): void;
  extensionRefresh(): void;
  extensionToggle(id: string, kind: 'enable' | 'disable' | 'modelCancel'): void;
  extensionReload(id: string): void;
  extensionCancelTask(id: string): void;
  extensionSetParam(id: string, paramId: string, value: number): void;
  extensionSetPreset(id: string, presetLabel: string): void;
  extensionRunTask(id: string, taskId: string): void;
  extensionControllerAction(id: string, actionKey: string): void;
  extensionControllerJob(id: string, cancel: boolean): void;
  extensionGraphPreset(id: string, preset: string): void;
  extensionGraphOp(id: string, graphOp: ExtensionGraphOpKind, value: string): void;
  extensionPanelHit(id: string, hitIndex: number, mount: string, revision: number): void;
  extensionPanelSlider(
    id: string,
    hitIndex: number,
    value: number,
    mount?: string,
    paramIndex?: number,
    revision?: number,
    dragContinue?: boolean,
  ): void;
  extensionModelOp(
    id: string,
    op: 'modelSelect' | 'modelRemove' | 'modelImport',
    model: string,
  ): void;
}

function projectDrawer(
  input: DrawerFacts | PlayerDrawerProjection | null,
): PlayerDrawerProjection | null {
  if (!input) return null;
  if ('split' in input && input.viewportWidth === undefined) return input;
  const { live, section, fullscreen, viewportWidth, anchorRect, mediaInfo } = input;
  const codec = mediaInfo.audioCodec.trim().toLowerCase();
  const hires =
    !mediaInfo.flacFallback &&
    (codec === 'hi-res flac' || (mediaInfo.audioQuality === 30251 && (!codec || codec === 'flac')));
  const lineLabel = input.liveLines[input.liveLineIndex]?.trim() ?? '';
  return {
    ...input,
    ...drawerLayout(live, section, fullscreen, viewportWidth ?? 0, anchorRect),
    mediaInfo: { ...mediaInfo, hires, lineLabel },
  };
}

export type SubtitleActions = Pick<
  DrawerStore,
  | 'setSubtitlesEnabled'
  | 'setChaptersEnabled'
  | 'selectPrimaryTrack'
  | 'selectSecondaryTrack'
  | 'setSubtitleOffset'
  | 'retryTrack'
  | 'tracksManual'
  | 'lyricOp'
  | 'goLogin'
  | 'seekSubtitle'
>;

export function createSubtitleActions(emit: UiIntentEmitter = emitUiIntent): SubtitleActions {
  return {
    goLogin: () => emit({ kind: 'go', route: 'login' }),
    seekSubtitle: (ms) =>
      emit({ kind: 'playerAction', op: 'seek', ms: Math.max(0, Math.floor(ms)) }),
    setSubtitlesEnabled: (enabled) =>
      emit({ kind: 'drawerAction', op: 'tracksSubtitles', enabled }),
    setChaptersEnabled: (enabled) => emit({ kind: 'drawerAction', op: 'tracksChapters', enabled }),
    selectPrimaryTrack: (track) => emit({ kind: 'drawerAction', op: 'tracksPrimary', track }),
    selectSecondaryTrack: (track) => emit({ kind: 'drawerAction', op: 'tracksSecondary', track }),
    setSubtitleOffset: (ms) =>
      emit({
        kind: 'drawerAction',
        op: 'tracksOffset',
        ms: Math.max(-5000, Math.min(5000, Math.round(ms))),
      }),
    retryTrack: (target) => emit({ kind: 'drawerAction', op: 'tracksRetry', target }),
    tracksManual: () => emit({ kind: 'drawerAction', op: 'tracksManual' }),
    lyricOp: (lyricOp, opts) =>
      emit({
        kind: 'drawerAction',
        op: 'tracksLyricOp',
        lyricOp,
        ...(opts?.line !== undefined ? { line: opts.line } : {}),
        ...(opts?.input !== undefined ? { input: opts.input } : {}),
        ...(opts?.version !== undefined ? { version: opts.version } : {}),
      }),
  };
}

export function createDrawerStore(
  deps?: DrawerStoreDeps,
  facts: DrawerFacts | PlayerDrawerProjection | null = null,
): DrawerStore {
  const emit: UiIntentEmitter = deps?.emitIntent ?? emitUiIntent;

  const initial = projectDrawer(facts);
  const projectionSig = signal<PlayerDrawerProjection | null>(initial);
  const frozenProjectionSig = signal<PlayerDrawerProjection | null>(null);
  const selectedPartIdsSig = signal<readonly string[]>(EMPTY_IDS);
  const explicitQualitySig = signal<number | null>(null);
  const downloadAudioOnlySig = signal(false);
  const danmakuDraftSig = signal('');
  const danmakuModeSig = signal<1 | 4 | 5>(1);
  const danmakuColorSig = signal<string>('#FFFFFF');
  const queueSearchQuerySig = signal('');
  const localQueueTabSig = signal<EpisodeListTabId | null>(null);
  const queueReorderModeSig = signal(false);
  const subtitleSearchQuerySig = signal('');
  const bookmarkDraftSig = signal('');
  const sceneDraftSig = signal('');
  const sceneManageModeSig = signal(false);
  const pluginOrderExpandedSig = signal(false);

  let lastCandidateScope = '';

  const effectiveProjection = computed<PlayerDrawerProjection | null>(() => {
    const cur = projectionSig();
    if (cur !== null && cur.open) return cur;
    return frozenProjectionSig() ?? cur;
  });
  const isExitFrozen = computed<boolean>(() => frozenProjectionSig() !== null);

  const downloadQuality = computed<number>(() => {
    const explicit = explicitQualitySig();
    const p = effectiveProjection();
    const allowed = p?.download.qualities ?? [];
    if (explicit !== null && (allowed.length === 0 || allowed.includes(explicit))) return explicit;
    return p?.download.defaultQuality ?? allowed[0] ?? 80;
  });

  const eligibleDownloadPartIds = computed<readonly string[]>((prev) => {
    const p = effectiveProjection();
    if (p === null) return EMPTY_IDS;
    const audioOnly = downloadAudioOnlySig();
    const ids = p.download.candidates
      .filter((c) => c.partId.length > 0 && isDownloadCandidateSelectable(c, audioOnly))
      .map((c) => c.partId);
    if (prev !== undefined && sameStringList(prev, ids)) return prev;
    return ids.length === 0 ? EMPTY_IDS : ids;
  });

  const selectedPartIds = computed<readonly string[]>((prev) => {
    const eligible = new Set(eligibleDownloadPartIds());
    const next = selectedPartIdsSig()
      .filter((id) => eligible.has(id))
      .slice(0, DRAWER_BATCH_DOWNLOAD_LIMIT);
    if (prev !== undefined && sameStringList(prev, next)) return prev;
    return next.length === 0 ? EMPTY_IDS : next;
  });

  const allDownloadsSelected = computed<boolean>(() => {
    const eligibleCount = Math.min(eligibleDownloadPartIds().length, DRAWER_BATCH_DOWNLOAD_LIMIT);
    return eligibleCount > 0 && selectedPartIds().length === eligibleCount;
  });

  const availableQueueTabs = computed<readonly EpisodeListTabId[]>(() => {
    const p = effectiveProjection();
    if (p === null) return ['queue'];
    if (p.queue.availableTabs !== undefined) return p.queue.availableTabs;
    const tabs: EpisodeListTabId[] = [];
    if (p.queue.chapters.length > 0) tabs.push('chapters');
    if (p.queue.episodes.length > 0 || p.queue.seasons.length > 1) tabs.push('season');
    if (p.queue.parts.length > 1) tabs.push('parts');
    if (p.queue.enabled) tabs.push('queue');
    return tabs.length > 0 ? tabs : ['queue'];
  });

  const queueTab = computed<EpisodeListTabId>(() => {
    const p = effectiveProjection();
    const avail = availableQueueTabs();
    const override = localQueueTabSig();
    if (override !== null && avail.includes(override)) return override;
    if (p === null) return 'queue';
    const req = (p.queue.requestedTab ?? p.queue.activeTab ?? '').trim() as EpisodeListTabId;
    if (req.length > 0 && avail.includes(req)) return req;
    if (p.queue.enabled && p.queue.items.length > 0 && p.queue.currentIndex >= 0) return 'queue';
    if (avail.includes('season')) return 'season';
    if (avail.includes('parts')) return 'parts';
    return avail[0] ?? 'queue';
  });

  function reconcileDownloadSelection(next: PlayerDrawerProjection | null): void {
    if (next === null || !next.open) {
      lastCandidateScope = '';
      selectedPartIdsSig(EMPTY_IDS);
      return;
    }
    const current = next.download.candidates.find((c) => c.current);
    const scopeKey = current ? `${current.videoId}::${current.partId}` : '';
    if (scopeKey !== lastCandidateScope) {
      lastCandidateScope = scopeKey;
      const audioOnly = untrack(downloadAudioOnlySig);
      selectedPartIdsSig(
        current && current.partId.length > 0 && isDownloadCandidateSelectable(current, audioOnly)
          ? [current.partId]
          : EMPTY_IDS,
      );
    }
  }

  function sync(input: DrawerFacts | PlayerDrawerProjection | null): void {
    const next = projectDrawer(input);
    batch(() => {
      const prev = untrack(projectionSig);
      const prevActive = prev !== null && prev.open ? prev : untrack(frozenProjectionSig);
      const prevSection = prevActive?.section ?? null;

      if (next !== null && next.open) {
        frozenProjectionSig(null);
        projectionSig(next);
        reconcileDownloadSelection(next);
        if (prevSection !== next.section) {
          if (next.section !== 'queue') {
            queueSearchQuerySig('');
            queueReorderModeSig(false);
          }
          if (next.section !== 'subtitles') subtitleSearchQuerySig('');
        }
        return;
      }

      // Closing (`open: true -> false | null`): freeze active section, sub-tab, download/plugin
      // selections & modes until `PlayerDrawerHost` finishes exit animation and calls `settleExit()`.
      if (prev !== null && prev.open) {
        frozenProjectionSig(prev);
        projectionSig(next);
        return;
      }

      projectionSig(next);
      if (untrack(frozenProjectionSig) === null) {
        reconcileDownloadSelection(next);
        queueReorderModeSig(false);
        sceneManageModeSig(false);
        pluginOrderExpandedSig(false);
      }
    });
  }

  function settleExit(): void {
    batch(() => {
      const cur = untrack(projectionSig);
      if (cur !== null && cur.open) return;
      frozenProjectionSig(null);
      queueReorderModeSig(false);
      sceneManageModeSig(false);
      pluginOrderExpandedSig(false);
      localQueueTabSig(null);
      queueSearchQuerySig('');
      subtitleSearchQuerySig('');
      reconcileDownloadSelection(cur);
    });
  }

  function reset(): void {
    batch(() => {
      lastCandidateScope = '';
      projectionSig(null);
      frozenProjectionSig(null);
      selectedPartIdsSig(EMPTY_IDS);
      explicitQualitySig(null);
      downloadAudioOnlySig(false);
      danmakuDraftSig('');
      danmakuModeSig(1);
      danmakuColorSig('#FFFFFF');
      queueSearchQuerySig('');
      localQueueTabSig(null);
      queueReorderModeSig(false);
      subtitleSearchQuerySig('');
      bookmarkDraftSig('');
      sceneDraftSig('');
      sceneManageModeSig(false);
      pluginOrderExpandedSig(false);
    });
  }

  function sendDanmaku(): boolean {
    const text = untrack(danmakuDraftSig).trim();
    const color = untrack(danmakuColorSig).trim().toUpperCase();
    if (text.length === 0 || !HEX_COLOR_RE.test(color)) return false;
    const res = emit({
      kind: 'drawerAction',
      op: 'sendDanmaku',
      text: clampUnicodeChars(text, UI_INTENT_LIMITS.danmakuText),
      mode: untrack(danmakuModeSig),
      color,
    });
    if (typeof res === 'object' && res !== null && 'ok' in res && res.ok === false) return false;
    danmakuDraftSig('');
    return true;
  }

  function toggleDownloadPart(partId: string): void {
    if (!untrack(eligibleDownloadPartIds).includes(partId)) return;
    const current = untrack(selectedPartIds).slice();
    const idx = current.indexOf(partId);
    if (idx >= 0) {
      current.splice(idx, 1);
      selectedPartIdsSig(current.length === 0 ? EMPTY_IDS : current);
    } else if (current.length < DRAWER_BATCH_DOWNLOAD_LIMIT) {
      current.push(partId);
      selectedPartIdsSig(current);
    }
  }

  function toggleSelectAllDownloads(): void {
    const eligible = untrack(eligibleDownloadPartIds);
    if (eligible.length === 0) return;
    selectedPartIdsSig(
      untrack(allDownloadsSelected) ? EMPTY_IDS : eligible.slice(0, DRAWER_BATCH_DOWNLOAD_LIMIT),
    );
  }

  function submitBatchDownload(): boolean {
    const p = untrack(projectionSig);
    const partIds = untrack(selectedPartIds);
    if (p === null || p.download.pending || p.download.loading || partIds.length === 0)
      return false;
    emit({
      kind: 'drawerAction',
      op: 'downloadStartBatch',
      quality: untrack(downloadQuality),
      audioOnly: untrack(downloadAudioOnlySig),
      partIds,
    });
    return true;
  }

  function saveScene(explicitName?: string): boolean {
    const trimmed = clampUnicodeChars(
      (explicitName ?? untrack(sceneDraftSig)).trim(),
      UI_INTENT_LIMITS.sceneName,
    );
    if (trimmed.length === 0) return false;
    emit({ kind: 'drawerAction', op: 'sceneSave', name: trimmed });
    if (explicitName === undefined) sceneDraftSig('');
    return true;
  }

  if (initial !== null) reconcileDownloadSelection(initial);

  return {
    projection: projectionSig,
    selectedPartIds,
    downloadQuality,
    downloadAudioOnly: downloadAudioOnlySig,
    eligibleDownloadPartIds,
    allDownloadsSelected,
    danmakuDraft: danmakuDraftSig,
    danmakuMode: danmakuModeSig,
    danmakuColor: danmakuColorSig,
    queueSearchQuery: queueSearchQuerySig,
    availableQueueTabs,
    queueTab,
    queueReorderMode: queueReorderModeSig,
    subtitleSearchQuery: subtitleSearchQuerySig,
    bookmarkDraft: bookmarkDraftSig,
    sceneDraft: sceneDraftSig,
    sceneManageMode: sceneManageModeSig,
    pluginOrderExpanded: pluginOrderExpandedSig,
    isExitFrozen,
    sync,
    settleExit,
    reset,
    close: () => emit({ kind: 'drawerAction', op: 'close' }),
    selectSection: (section) => emit({ kind: 'drawerAction', op: 'selectSection', section }),
    goBack: () => {
      const p = untrack(projectionSig);
      if (p?.section === 'extension') {
        emit({ kind: 'drawerAction', op: 'selectSection', section: 'plugins' });
      } else if (p?.fromHub && p.section !== 'hub') {
        emit({ kind: 'drawerAction', op: 'selectSection', section: 'hub' });
      } else {
        emit({ kind: 'drawerAction', op: 'close' });
      }
    },
    setQuality: (quality) => {
      const live = untrack(projectionSig)?.live;
      emit({ kind: 'playerAction', op: 'setQuality', quality });
      if (live) emit({ kind: 'drawerAction', op: 'close' });
    },
    setAudioQuality: (quality) => emit({ kind: 'playerAction', op: 'setAudioQuality', quality }),
    setLine: (index) => {
      const live = untrack(projectionSig)?.live;
      emit({ kind: 'playerAction', op: 'setLine', index });
      if (live) emit({ kind: 'drawerAction', op: 'close' });
    },
    setSpeed: (speed) => emit({ kind: 'playerAction', op: 'setSpeed', speed }),
    setVolume: (volume) =>
      emit({ kind: 'playerAction', op: 'setVolume', volume: Math.max(0, Math.min(1, volume)) }),
    toggleMute: () => emit({ kind: 'playerAction', op: 'toggleMute' }),
    setAudioFocus: (enabled) => emit({ kind: 'playerAction', op: 'setAudioFocus', enabled }),
    screenshot: () => emit({ kind: 'playerAction', op: 'screenshot' }),
    setAspect: (ratio) => emit({ kind: 'drawerAction', op: 'setAspect', ratio }),
    setMirror: (enabled) => emit({ kind: 'drawerAction', op: 'setMirror', enabled }),
    setSleepMinutes: (minutes) =>
      emit({
        kind: 'drawerAction',
        op: 'setSleepMinutes',
        minutes: Math.max(0, Math.min(240, Math.round(minutes))),
      }),
    setSleepStopAt: (mode) => emit({ kind: 'drawerAction', op: 'setSleepStopAt', mode }),
    setLoopA: () => emit({ kind: 'drawerAction', op: 'setLoopA' }),
    setLoopB: () => emit({ kind: 'drawerAction', op: 'setLoopB' }),
    clearLoop: () => emit({ kind: 'drawerAction', op: 'clearLoop' }),
    setBookmarkDraft: (text) =>
      bookmarkDraftSig(clampUnicodeChars(text, UI_INTENT_LIMITS.bookmarkLabel)),
    addBookmark: (explicitLabel) => {
      const label = clampUnicodeChars(
        (explicitLabel ?? untrack(bookmarkDraftSig)).trim(),
        UI_INTENT_LIMITS.bookmarkLabel,
      );
      emit({ kind: 'drawerAction', op: 'addBookmark', label });
      if (explicitLabel === undefined) bookmarkDraftSig('');
    },
    removeBookmark: (id) => {
      if (id.length > 0) emit({ kind: 'drawerAction', op: 'removeBookmark', id });
    },
    seekBookmark: (ms) =>
      emit({ kind: 'drawerAction', op: 'seekBookmark', ms: Math.max(0, Math.floor(ms)) }),
    setDanmakuEnabled: (enabled) => emit({ kind: 'drawerAction', op: 'tracksDanmaku', enabled }),
    ...createSubtitleActions(emit),
    setDanmakuStyleToggle: (key, value) =>
      emit({ kind: 'drawerAction', op: 'tracksStyleToggle', key, value }),
    setDanmakuStyleNumber: (key, value) =>
      emit({ kind: 'drawerAction', op: 'tracksStyleNumber', key, value }),
    setDanmakuDraft: (text) =>
      danmakuDraftSig(clampUnicodeChars(text, UI_INTENT_LIMITS.danmakuText)),
    setDanmakuMode: (mode) => danmakuModeSig(mode),
    setDanmakuColor: (color) => {
      const norm = color.trim().toUpperCase();
      if (HEX_COLOR_RE.test(norm)) danmakuColorSig(norm);
    },
    sendDanmaku,
    setSubtitleSearchQuery: (q) =>
      subtitleSearchQuerySig(clampUnicodeChars(q, UI_INTENT_LIMITS.queryText)),
    setQueueSearchQuery: (q) =>
      queueSearchQuerySig(clampUnicodeChars(q, UI_INTENT_LIMITS.queryText)),
    setQueueTab: (tab) => localQueueTabSig(tab),
    toggleQueueReorderMode: () => queueReorderModeSig(!untrack(queueReorderModeSig)),
    queueCycleMode: () => emit({ kind: 'drawerAction', op: 'queueCycleMode' }),
    queueToggleAutoNext: (enabled) =>
      emit({ kind: 'drawerAction', op: 'queueToggleAutoNext', enabled }),
    queueClear: () => emit({ kind: 'drawerAction', op: 'queueClear' }),
    enqueueAllEpisodes: () => emit({ kind: 'drawerAction', op: 'enqueueAllEpisodes' }),
    queuePlay: (index, videoId, partId) =>
      emit({ kind: 'drawerAction', op: 'queuePlay', index, videoId, partId }),
    queueRemove: (index, videoId, partId) =>
      emit({ kind: 'drawerAction', op: 'queueRemove', index, videoId, partId }),
    queueMove: (index, to, videoId, partId) =>
      emit({ kind: 'drawerAction', op: 'queueMove', index, to, videoId, partId }),
    selectQueueRow: (index) => {
      if (Number.isInteger(index) && index >= 0) {
        emit({ kind: 'drawerAction', op: 'selectQueueRow', index });
      }
    },
    selectPart: (partId) => emit({ kind: 'drawerAction', op: 'selectPart', partId }),
    selectEpisode: (episodeId) => emit({ kind: 'drawerAction', op: 'selectEpisode', episodeId }),
    selectSeason: (seasonId) => emit({ kind: 'drawerAction', op: 'selectSeason', seasonId }),
    selectSectionIndex: (sectionIndex) =>
      emit({ kind: 'drawerAction', op: 'selectSectionIndex', sectionIndex }),
    seekChapter: (ms) =>
      emit({ kind: 'drawerAction', op: 'seekChapter', ms: Math.max(0, Math.floor(ms)) }),
    isPartSelected: (partId) => selectedPartIds().includes(partId),
    setDownloadQuality: (quality) => explicitQualitySig(quality),
    setDownloadAudioOnly: (audioOnly) => {
      if (untrack(downloadAudioOnlySig) !== audioOnly) downloadAudioOnlySig(audioOnly);
    },
    toggleDownloadPart,
    toggleSelectAllDownloads,
    submitBatchDownload,
    setPluginBypass: (enabled) => emit({ kind: 'drawerAction', op: 'pluginBypass', enabled }),
    movePlugin: (id, delta) => emit({ kind: 'drawerAction', op: 'pluginMove', id, delta }),
    openExtension: (id) => {
      if (id.length > 0) emit({ kind: 'drawerAction', op: 'openExtension', id });
    },
    setSceneDraft: (name) => sceneDraftSig(clampUnicodeChars(name, UI_INTENT_LIMITS.sceneName)),
    toggleSceneManageMode: () => sceneManageModeSig(!untrack(sceneManageModeSig)),
    togglePluginOrderExpanded: () => pluginOrderExpandedSig(!untrack(pluginOrderExpandedSig)),
    saveScene,
    restoreScene: (id) => {
      if (id.length > 0) emit({ kind: 'drawerAction', op: 'sceneRestore', id });
    },
    overwriteScene: (id) => {
      if (id.length > 0) emit({ kind: 'drawerAction', op: 'sceneOverwrite', id });
    },
    renameScene: (id, name) => {
      const trimmed = clampUnicodeChars(name.trim(), UI_INTENT_LIMITS.sceneName);
      if (id.length === 0 || trimmed.length === 0) return false;
      emit({ kind: 'drawerAction', op: 'sceneRename', id, name: trimmed });
      return true;
    },
    copyScene: (id, name) => {
      const trimmed = clampUnicodeChars(name.trim(), UI_INTENT_LIMITS.sceneName);
      if (id.length === 0 || trimmed.length === 0) return false;
      emit({ kind: 'drawerAction', op: 'sceneCopy', id, name: trimmed });
      return true;
    },
    deleteScene: (id) => {
      if (id.length > 0) emit({ kind: 'drawerAction', op: 'sceneDelete', id });
    },
    extensionRefresh: () => emit({ kind: 'extensionAction', op: 'refresh' }),
    extensionToggle: (id, op) => {
      if (id.length > 0) emit({ kind: 'extensionAction', op, id });
    },
    extensionReload: (id) => {
      if (id.length > 0) emit({ kind: 'extensionAction', op: 'reload', id });
    },
    extensionCancelTask: (id) => {
      if (id.length > 0) emit({ kind: 'extensionAction', op: 'cancel', id });
    },
    extensionSetParam: (id, paramId, value) => {
      if (id.length > 0) emit({ kind: 'extensionAction', op: 'setParam', id, paramId, value });
    },
    extensionSetPreset: (id, presetLabel) => {
      if (id.length > 0) emit({ kind: 'extensionAction', op: 'setPreset', id, presetLabel });
    },
    extensionRunTask: (id, taskId) => {
      if (id.length > 0) emit({ kind: 'extensionAction', op: 'runTask', id, taskId });
    },
    extensionControllerAction: (id, actionKey) => {
      if (id.length > 0) emit({ kind: 'extensionAction', op: 'controllerAction', id, actionKey });
    },
    extensionControllerJob: (id, cancel) => {
      if (id.length > 0) emit({ kind: 'extensionAction', op: 'controllerJob', id, cancel });
    },
    extensionGraphPreset: (id, preset) => {
      if (id.length > 0) emit({ kind: 'extensionAction', op: 'graphPreset', id, preset });
    },
    extensionGraphOp: (id, graphOp, value) => {
      if (id.length > 0) emit({ kind: 'extensionAction', op: 'graphOp', id, graphOp, value });
    },
    extensionPanelHit: (id, hitIndex, mount, revision) => {
      const m = mount.trim();
      if (id.length === 0 || m.length === 0 || !Number.isSafeInteger(revision) || revision < 0)
        return;
      emit({ kind: 'extensionAction', op: 'panelHit', id, hitIndex, mount: m, revision });
    },
    extensionPanelSlider: (id, hitIndex, value, mount, paramIndex, revision, dragContinue) => {
      if (id.length === 0 || !Number.isFinite(value)) return;
      emit({
        kind: 'extensionAction',
        op: 'panelSlider',
        id,
        hitIndex,
        value: Math.max(0, Math.min(1, value)),
        ...(mount !== undefined && mount.length > 0 ? { mount } : {}),
        ...(paramIndex !== undefined ? { paramIndex } : {}),
        ...(revision !== undefined && Number.isSafeInteger(revision) && revision >= 0
          ? { revision }
          : {}),
        ...(dragContinue === true ? { dragContinue: true } : {}),
      });
    },
    extensionModelOp: (id, op, model) => {
      if (id.length > 0 && model.length > 0) emit({ kind: 'extensionAction', op, id, model });
    },
  };
}
