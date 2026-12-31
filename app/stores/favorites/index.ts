import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  FavoritesChildFolderChip,
  FavoritesCloudProjection,
  FavoritesFolderItemProjection,
  FavoritesLocalProjection,
  FavoritesMode,
  FavoritesPgcNotice,
  FavoritesPgcProjection,
  FavoritesPgcSeasonItem,
  FavoritesPgcTabOption,
  FavoritesPickerKind,
  FavoritesPickerProjection,
  FavoritesPickerRowProjection,
  FavoritesProjection,
  FavoritesTimelineEpisodeItem,
  FavoritesTimelineProjection,
  LibraryGateProjection,
  LibraryOptionProjection,
  LibraryTopTabProjection,
  LibraryVideoItemProjection,
} from '../../contracts/m4';
import {
  UI_INTENT_LIMITS,
  clampUnicodeChars,
  emitUiIntent,
  isUiIntentEmitResult,
  type AnchorBoxTuple,
  type FavoritesActionIntent,
  type UiIntentEmitter,
} from '../../native/uiIntents';

export type {
  FavoritesChildFolderChip,
  FavoritesCloudProjection,
  FavoritesFolderItemProjection,
  FavoritesLocalProjection,
  FavoritesMode,
  FavoritesPgcNotice,
  FavoritesPgcProjection,
  FavoritesPgcSeasonItem,
  FavoritesPgcTabOption,
  FavoritesPickerKind,
  FavoritesPickerProjection,
  FavoritesPickerRowProjection,
  FavoritesProjection,
  FavoritesTimelineEpisodeItem,
  FavoritesTimelineProjection,
  LibraryGateProjection,
  LibraryOptionProjection,
  LibraryTopTabProjection,
  LibraryVideoItemProjection,
  LoadFailure,
  LoadFailurePhase,
};

export type FavoritesTopTabId = 'local' | 'cloud' | 'later' | 'pgc';
export type FavoritesFolderScope = 'local' | 'cloud';
export type LocalSortId = 'added' | 'title' | 'author' | 'duration';
export type CloudOrderId = 'mtime' | 'view' | 'pubtime';

export interface PgcTargetInput {
  readonly tab: 'pgc' | 'timeline';
  readonly followType?: number | undefined;
  readonly followStatus?: number | undefined;
  readonly timelineType?: number | undefined;
  readonly date?: string | undefined;
}

export const LOCAL_SORT_OPTIONS: readonly {
  readonly id: LocalSortId;
  readonly label: string;
}[] = Object.freeze([
  { id: 'added', label: '默认顺序' },
  { id: 'title', label: '标题' },
  { id: 'author', label: 'UP 主' },
  { id: 'duration', label: '时长' },
]);

export const CLOUD_ORDER_OPTIONS: readonly {
  readonly id: CloudOrderId;
  readonly label: string;
}[] = Object.freeze([
  { id: 'mtime', label: '最近收藏' },
  { id: 'view', label: '最多播放' },
  { id: 'pubtime', label: '最新投稿' },
]);

export const DEFAULT_FAVORITES_TOP_TABS: readonly LibraryTopTabProjection[] = Object.freeze([
  { id: 'local', label: '本地收藏', active: true },
  { id: 'cloud', label: 'B 站收藏', active: false },
  { id: 'later', label: '稍后再看', active: false },
  { id: 'pgc', label: '追番追剧', active: false },
]);

export const DEFAULT_FAVORITES_PROJECTION: FavoritesProjection = Object.freeze({
  mode: 'local',
  organize: false,
  topTabs: DEFAULT_FAVORITES_TOP_TABS,
  gate: null,
  queueVisible: false,
  loading: false,
  pending: false,
  coarse: false,
  initialScrollY: 0,
  local: null,
  cloud: null,
  picker: null,
  pgc: null,
  timeline: null,
});

const EMPTY_FOLDERS: readonly FavoritesFolderItemProjection[] = Object.freeze([]);
const EMPTY_PICKER_ROWS: readonly FavoritesPickerRowProjection[] = Object.freeze([]);
const EMPTY_PICKER_OVERRIDES: ReadonlyMap<number, boolean> = new Map();

export interface FavoritesStore {
  readonly mode: Accessor<FavoritesMode>;
  readonly organize: Accessor<boolean>;
  readonly topTabs: Accessor<readonly LibraryTopTabProjection[]>;
  readonly activeTopTab: Accessor<FavoritesTopTabId>;
  readonly gate: Accessor<LibraryGateProjection | null>;
  readonly queueVisible: Accessor<boolean>;
  readonly loading: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly initialScrollY: Accessor<number>;
  readonly local: Accessor<FavoritesLocalProjection | null>;
  readonly localQuery: Accessor<string>;
  readonly localSortId: Accessor<LocalSortId>;
  readonly localSortLabel: Accessor<string>;
  readonly localSortChoices: Accessor<readonly LibraryOptionProjection[]>;
  readonly cloud: Accessor<FavoritesCloudProjection | null>;
  readonly cloudKeyword: Accessor<string>;
  readonly cloudOrder: Accessor<CloudOrderId>;
  readonly cloudCreatedFolders: Accessor<readonly FavoritesFolderItemProjection[]>;
  readonly cloudSubscribedFolders: Accessor<readonly FavoritesFolderItemProjection[]>;
  readonly picker: Accessor<FavoritesPickerProjection | null>;
  readonly pickerRows: Accessor<readonly FavoritesPickerRowProjection[]>;
  readonly pgc: Accessor<FavoritesPgcProjection | null>;
  readonly timeline: Accessor<FavoritesTimelineProjection | null>;
  readonly hasPlayableVideos: Accessor<boolean>;
  readonly hasMore: Accessor<boolean>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  sync(input: FavoritesProjection, loadFailure?: LoadFailure | null): void;
  retry(phase?: LoadFailurePhase): void;
  switchTopTab(tab: FavoritesTopTabId): void;
  selectFolder(scope: FavoritesFolderScope, folderId: string, replace?: boolean): void;
  openFolderMenu(scope: FavoritesFolderScope, folderId: string, anchor?: AnchorBoxTuple): void;
  openFolderSelectMenu(anchor?: AnchorBoxTuple): void;
  openSortMenu(anchor?: AnchorBoxTuple): void;
  setLocalQuery(query: string): void;
  setLocalSort(sort: LocalSortId): void;
  promptLocalQuery(): void;
  setCloudOrder(order: CloudOrderId): void;
  setCloudKeyword(keyword: string): void;
  promptCloudKeyword(): void;
  createFolder(scope: FavoritesFolderScope, anchor?: AnchorBoxTuple): void;
  openDetailMenu(scope: FavoritesFolderScope, anchor?: AnchorBoxTuple): void;
  playAll(): void;
  enqueueAll(): void;
  openVideo(index: number): void;
  removeVideo(index: number, id?: string): void;
  openVideoAuthor(mid: string): void;
  openVideoMenu(index: number, anchor?: AnchorBoxTuple): void;
  pickerToggle(index: number, id?: string): void;
  pickerSubmit(): void;
  pickerCancel(): void;
  pickerRetry(): void;
  selectPgcTarget(target: PgcTargetInput): void;
  openSeason(index: number): void;
  openSeasonMenu(index: number, anchor?: AnchorBoxTuple): void;
  openEpisode(index: number): void;
  triggerPgcNoticeAction(): void;
  loadMore(): void;
  refresh(): void;
  back(): void;
  goLogin(): void;
  goSearch(): void;
}

export function normalizeLocalSortId(raw: string | undefined): LocalSortId {
  switch (raw) {
    case 'title':
    case 'author':
    case 'duration':
      return raw;
    case 'added':
    default:
      return 'added';
  }
}

export function localSortLabelFor(id: LocalSortId): string {
  return LOCAL_SORT_OPTIONS.find((opt) => opt.id === id)?.label ?? '默认顺序';
}

export function normalizeCloudOrderId(raw: string | undefined): CloudOrderId {
  switch (raw) {
    case 'view':
    case 'pubtime':
      return raw;
    case 'mtime':
    default:
      return 'mtime';
  }
}

function buildLocalSortChoices(
  sortId: LocalSortId,
  rawChoices?: readonly LibraryOptionProjection[],
): readonly LibraryOptionProjection[] {
  const source =
    rawChoices !== undefined && rawChoices.length > 0 ? rawChoices : LOCAL_SORT_OPTIONS;
  return source.map((opt) => ({
    id: opt.id,
    label: opt.label,
    active: opt.id === sortId,
  }));
}

function buildCloudOrderChoices(
  orderId: CloudOrderId,
  rawOrders?: readonly LibraryOptionProjection[],
): readonly LibraryOptionProjection[] {
  const source = rawOrders !== undefined && rawOrders.length > 0 ? rawOrders : CLOUD_ORDER_OPTIONS;
  return source.map((opt) => ({
    id: opt.id,
    label: opt.label,
    active: opt.id === orderId,
  }));
}

function normalizeTopTabs(
  mode: FavoritesMode,
  organize: boolean,
  pickerCloud: boolean,
  raw: readonly LibraryTopTabProjection[],
): readonly LibraryTopTabProjection[] {
  if (raw.length > 0) {
    if (mode === 'picker' && !organize && raw.length > 2) {
      return raw.slice(0, 2);
    }
    return raw.slice();
  }
  const activeId: FavoritesTopTabId =
    mode === 'cloud'
      ? 'cloud'
      : mode === 'pgc' || mode === 'timeline'
        ? 'pgc'
        : mode === 'picker'
          ? pickerCloud
            ? 'cloud'
            : 'local'
          : 'local';
  const base =
    mode === 'picker' ? DEFAULT_FAVORITES_TOP_TABS.slice(0, 2) : DEFAULT_FAVORITES_TOP_TABS;
  return base.map((tab) => ({ ...tab, active: tab.id === activeId }));
}

function sameTopTabs(
  a: readonly LibraryTopTabProjection[],
  b: readonly LibraryTopTabProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const left = a[i];
    const right = b[i];
    if (
      left === undefined ||
      right === undefined ||
      left.id !== right.id ||
      left.label !== right.label ||
      left.active !== right.active
    ) {
      return false;
    }
  }
  return true;
}

function sameGate(a: LibraryGateProjection | null, b: LibraryGateProjection | null): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.icon === b.icon && a.title === b.title && a.hint === b.hint && a.buttonLabel === b.buttonLabel
  );
}

function sameOptionList(
  a: readonly LibraryOptionProjection[],
  b: readonly LibraryOptionProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const l = a[i];
    const r = b[i];
    if (
      l === undefined ||
      r === undefined ||
      l.id !== r.id ||
      l.label !== r.label ||
      l.active !== r.active
    ) {
      return false;
    }
  }
  return true;
}

function sameFolder(a: FavoritesFolderItemProjection, b: FavoritesFolderItemProjection): boolean {
  return (
    a.id === b.id &&
    a.title === b.title &&
    a.meta === b.meta &&
    a.countText === b.countText &&
    a.coverAsset === b.coverAsset &&
    a.active === b.active &&
    a.isPrivate === b.isPrivate &&
    a.subscribed === b.subscribed &&
    a.hasMenu === b.hasMenu
  );
}

function sameFolderList(
  a: readonly FavoritesFolderItemProjection[],
  b: readonly FavoritesFolderItemProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const l = a[i];
    const r = b[i];
    if (l === undefined || r === undefined || !sameFolder(l, r)) return false;
  }
  return true;
}

function sameChildFolderList(
  a: readonly FavoritesChildFolderChip[],
  b: readonly FavoritesChildFolderChip[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const l = a[i];
    const r = b[i];
    if (l === undefined || r === undefined || l.id !== r.id || l.name !== r.name) return false;
  }
  return true;
}

function sameVideo(a: LibraryVideoItemProjection, b: LibraryVideoItemProjection): boolean {
  return (
    a.index === b.index &&
    a.id === b.id &&
    a.mediaKey === b.mediaKey &&
    a.coverAsset === b.coverAsset &&
    a.title === b.title &&
    a.author === b.author &&
    a.authorId === b.authorId &&
    a.canOpenAuthor === b.canOpenAuthor &&
    a.durationText === b.durationText &&
    a.playCountText === b.playCountText &&
    a.statusText === b.statusText &&
    a.timeText === b.timeText &&
    a.progress === b.progress &&
    a.watched === b.watched &&
    a.unavailable === b.unavailable &&
    a.isLive === b.isLive &&
    a.liveOnline === b.liveOnline &&
    a.isArticle === b.isArticle &&
    a.canOpen === b.canOpen &&
    a.hasMenu === b.hasMenu &&
    a.canRemove === b.canRemove &&
    a.dateBucket === b.dateBucket
  );
}

function sameVideoList(
  a: readonly LibraryVideoItemProjection[],
  b: readonly LibraryVideoItemProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const l = a[i];
    const r = b[i];
    if (l === undefined || r === undefined || !sameVideo(l, r)) return false;
  }
  return true;
}

function sameLocal(
  a: FavoritesLocalProjection | null,
  b: FavoritesLocalProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.activeFolderId === b.activeFolderId &&
    a.hasFolderParam === b.hasFolderParam &&
    a.selectedPath === b.selectedPath &&
    a.canCreate === b.canCreate &&
    a.canCreateChild === b.canCreateChild &&
    a.hasDetailMenu === b.hasDetailMenu &&
    a.query === b.query &&
    a.sortId === b.sortId &&
    a.sortLabel === b.sortLabel &&
    a.loading === b.loading &&
    a.folderLoading === b.folderLoading &&
    a.emptyText === b.emptyText &&
    a.canClearQuery === b.canClearQuery &&
    sameOptionList(a.sortChoices, b.sortChoices) &&
    sameFolderList(a.folders, b.folders) &&
    sameChildFolderList(a.childFolders, b.childFolders) &&
    sameVideoList(a.videos, b.videos)
  );
}

function sameCloud(
  a: FavoritesCloudProjection | null,
  b: FavoritesCloudProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.external === b.external &&
    a.createdCount === b.createdCount &&
    a.subscribedCount === b.subscribedCount &&
    a.activeFolderId === b.activeFolderId &&
    a.hasFolderParam === b.hasFolderParam &&
    a.detailTitle === b.detailTitle &&
    a.detailSubtitle === b.detailSubtitle &&
    a.detailIntro === b.detailIntro &&
    a.detailPrivate === b.detailPrivate &&
    a.mediaCount === b.mediaCount &&
    a.canCreate === b.canCreate &&
    a.hasDetailMenu === b.hasDetailMenu &&
    a.showSearch === b.showSearch &&
    a.keyword === b.keyword &&
    a.resourcesError === b.resourcesError &&
    a.loading === b.loading &&
    a.hasMore === b.hasMore &&
    a.emptyText === b.emptyText &&
    a.footerText === b.footerText &&
    sameOptionList(a.orders, b.orders) &&
    sameFolderList(a.folders, b.folders) &&
    sameVideoList(a.videos, b.videos)
  );
}

function samePickerRow(a: FavoritesPickerRowProjection, b: FavoritesPickerRowProjection): boolean {
  return (
    a.index === b.index &&
    a.id === b.id &&
    a.title === b.title &&
    a.countText === b.countText &&
    a.checked === b.checked &&
    a.isPrivate === b.isPrivate &&
    a.disabled === b.disabled
  );
}

function samePicker(
  a: FavoritesPickerProjection | null,
  b: FavoritesPickerProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  if (
    a.cloud !== b.cloud ||
    a.kind !== b.kind ||
    a.organize !== b.organize ||
    a.title !== b.title ||
    a.sourceTitle !== b.sourceTitle ||
    a.submitLabel !== b.submitLabel ||
    a.canSubmit !== b.canSubmit ||
    a.canCancel !== b.canCancel ||
    a.canCreate !== b.canCreate ||
    a.emptyText !== b.emptyText ||
    a.error !== b.error ||
    a.loading !== b.loading ||
    a.pending !== b.pending ||
    a.rows.length !== b.rows.length
  ) {
    return false;
  }
  for (let i = 0; i < a.rows.length; i++) {
    const l = a.rows[i];
    const r = b.rows[i];
    if (l === undefined || r === undefined || !samePickerRow(l, r)) return false;
  }
  return true;
}

function samePgcTabOption(a: FavoritesPgcTabOption, b: FavoritesPgcTabOption): boolean {
  return (
    a.label === b.label &&
    a.active === b.active &&
    a.tab === b.tab &&
    a.followType === b.followType &&
    a.followStatus === b.followStatus &&
    a.timelineType === b.timelineType &&
    a.date === b.date
  );
}

function samePgcTabList(
  a: readonly FavoritesPgcTabOption[],
  b: readonly FavoritesPgcTabOption[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const l = a[i];
    const r = b[i];
    if (l === undefined || r === undefined || !samePgcTabOption(l, r)) return false;
  }
  return true;
}

function samePgcNotice(a: FavoritesPgcNotice | null, b: FavoritesPgcNotice | null): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  return (
    a.title === b.title &&
    a.hint === b.hint &&
    a.buttonLabel === b.buttonLabel &&
    a.actionKind === b.actionKind &&
    a.followType === b.followType
  );
}

function sameSeasonItem(a: FavoritesPgcSeasonItem, b: FavoritesPgcSeasonItem): boolean {
  return (
    a.index === b.index &&
    a.seasonId === b.seasonId &&
    a.mediaKey === b.mediaKey &&
    a.title === b.title &&
    a.coverAsset === b.coverAsset &&
    a.metaText === b.metaText &&
    a.progressText === b.progressText &&
    a.watched === b.watched &&
    a.followStatus === b.followStatus
  );
}

function samePgc(a: FavoritesPgcProjection | null, b: FavoritesPgcProjection | null): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  if (
    a.countText !== b.countText ||
    a.loading !== b.loading ||
    a.hasMore !== b.hasMore ||
    a.footerText !== b.footerText ||
    !samePgcNotice(a.notice, b.notice) ||
    !samePgcTabList(a.kindTabs, b.kindTabs) ||
    !samePgcTabList(a.statusTabs, b.statusTabs) ||
    a.items.length !== b.items.length
  ) {
    return false;
  }
  for (let i = 0; i < a.items.length; i++) {
    const l = a.items[i];
    const r = b.items[i];
    if (l === undefined || r === undefined || !sameSeasonItem(l, r)) return false;
  }
  return true;
}

function sameTimelineEpisode(
  a: FavoritesTimelineEpisodeItem,
  b: FavoritesTimelineEpisodeItem,
): boolean {
  return (
    a.index === b.index &&
    a.mediaKey === b.mediaKey &&
    a.title === b.title &&
    a.coverAsset === b.coverAsset &&
    a.pubTime === b.pubTime &&
    a.stateText === b.stateText &&
    a.published === b.published &&
    a.followsText === b.followsText
  );
}

function sameTimeline(
  a: FavoritesTimelineProjection | null,
  b: FavoritesTimelineProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  if (
    a.countText !== b.countText ||
    a.loading !== b.loading ||
    a.emptyText !== b.emptyText ||
    !samePgcTabList(a.kindTabs, b.kindTabs) ||
    !samePgcTabList(a.typeTabs, b.typeTabs) ||
    !samePgcTabList(a.dayTabs, b.dayTabs) ||
    a.items.length !== b.items.length
  ) {
    return false;
  }
  for (let i = 0; i < a.items.length; i++) {
    const l = a.items[i];
    const r = b.items[i];
    if (l === undefined || r === undefined || !sameTimelineEpisode(l, r)) return false;
  }
  return true;
}

function applyOptimisticPickerRows(
  rows: readonly FavoritesPickerRowProjection[],
  overrides: ReadonlyMap<number, boolean>,
): readonly FavoritesPickerRowProjection[] {
  if (overrides.size === 0 || rows.length === 0) {
    return rows;
  }
  let changed = false;
  const next = rows.map((row) => {
    const override = overrides.get(row.index);
    if (override === undefined || override === row.checked) return row;
    changed = true;
    return { ...row, checked: override };
  });
  return changed ? next : rows;
}

export function createFavoritesStore(
  initial?: FavoritesProjection | null,
  emitIntent: UiIntentEmitter = emitUiIntent,
  initialLoadFailure?: LoadFailure | null,
): FavoritesStore {
  const modeSig = signal<FavoritesMode>('local');
  const organizeSig = signal(false);
  const topTabsSig = signal<readonly LibraryTopTabProjection[]>(DEFAULT_FAVORITES_TOP_TABS);
  const gateSig = signal<LibraryGateProjection | null>(null);
  const queueVisibleSig = signal(false);
  const loadingSig = signal(false);
  const pendingSig = signal(false);
  const coarseSig = signal(false);
  const initialScrollYSig = signal(0);

  const rawLocalSig = signal<FavoritesLocalProjection | null>(null);
  const rawCloudSig = signal<FavoritesCloudProjection | null>(null);
  const rawPickerSig = signal<FavoritesPickerProjection | null>(null);
  const rawPgcSig = signal<FavoritesPgcProjection | null>(null);
  const rawTimelineSig = signal<FavoritesTimelineProjection | null>(null);
  const loadFailureSig = signal<LoadFailure | null>(normalizeLoadFailure(initialLoadFailure));

  // Optimistic local/cloud filter drafts & picker check overrides (cleared on next host sync).
  const localQueryOverrideSig = signal<string | null>(null);
  const localSortOverrideSig = signal<LocalSortId | null>(null);
  const cloudKeywordOverrideSig = signal<string | null>(null);
  const cloudOrderOverrideSig = signal<CloudOrderId | null>(null);
  const optimisticPickerChecksSig = signal<ReadonlyMap<number, boolean>>(EMPTY_PICKER_OVERRIDES);

  let appendInFlight = false;

  function emitFavorites(intent: FavoritesActionIntent): unknown {
    return emitIntent(intent);
  }

  // Read-only computed accessors (strict unidirectional data flow).
  const mode = computed<FavoritesMode>(() => modeSig());
  const organize = computed<boolean>(() => organizeSig());
  const topTabs = computed<readonly LibraryTopTabProjection[]>(() => topTabsSig());
  const gate = computed<LibraryGateProjection | null>(() => gateSig());
  const queueVisible = computed<boolean>(() => queueVisibleSig());
  const loading = computed<boolean>(() => loadingSig());
  const pending = computed<boolean>(() => pendingSig());
  const coarse = computed<boolean>(() => coarseSig());
  const initialScrollY = computed<number>(() => initialScrollYSig());

  const activeTopTab = computed<FavoritesTopTabId>(() => {
    const found = topTabsSig().find((t) => t.active);
    if (found !== undefined) return found.id;
    const m = modeSig();
    if (m === 'cloud') return 'cloud';
    if (m === 'pgc' || m === 'timeline') return 'pgc';
    if (m === 'picker') return rawPickerSig()?.cloud === true ? 'cloud' : 'local';
    return 'local';
  });

  const localQuery = computed<string>(() => {
    const draft = localQueryOverrideSig();
    if (draft !== null) return draft;
    return rawLocalSig()?.query ?? '';
  });

  const localSortId = computed<LocalSortId>(() => {
    const override = localSortOverrideSig();
    if (override !== null) return override;
    return normalizeLocalSortId(rawLocalSig()?.sortId);
  });

  const localSortLabel = computed<string>(() => {
    const override = localSortOverrideSig();
    if (override !== null) return localSortLabelFor(override);
    const raw = rawLocalSig();
    if (raw !== null && raw.sortLabel.length > 0) return raw.sortLabel;
    return localSortLabelFor(localSortId());
  });

  const localSortChoices = computed<readonly LibraryOptionProjection[]>(() =>
    buildLocalSortChoices(localSortId(), rawLocalSig()?.sortChoices),
  );

  const local = computed<FavoritesLocalProjection | null>(() => {
    const raw = rawLocalSig();
    if (raw === null) return null;
    const qOverride = localQueryOverrideSig();
    const sOverride = localSortOverrideSig();
    if (qOverride === null && sOverride === null) {
      return raw;
    }
    const query = qOverride ?? raw.query;
    const sortId = sOverride ?? normalizeLocalSortId(raw.sortId);
    const sortLabel = sOverride !== null ? localSortLabelFor(sortId) : raw.sortLabel;
    const sortChoices = buildLocalSortChoices(sortId, raw.sortChoices);
    return {
      ...raw,
      query,
      sortId,
      sortLabel,
      sortChoices,
      canClearQuery: query.trim().length > 0,
    };
  });

  const cloudKeyword = computed<string>(() => {
    const draft = cloudKeywordOverrideSig();
    if (draft !== null) return draft;
    return rawCloudSig()?.keyword ?? '';
  });

  const cloudOrder = computed<CloudOrderId>(() => {
    const override = cloudOrderOverrideSig();
    if (override !== null) return override;
    const raw = rawCloudSig();
    const active = raw?.orders.find((o) => o.active);
    return normalizeCloudOrderId(active?.id);
  });

  const cloud = computed<FavoritesCloudProjection | null>(() => {
    const raw = rawCloudSig();
    if (raw === null) return null;
    const kOverride = cloudKeywordOverrideSig();
    const oOverride = cloudOrderOverrideSig();
    if (kOverride === null && oOverride === null) {
      return raw;
    }
    const keyword = kOverride ?? raw.keyword;
    const orderId = oOverride ?? cloudOrder();
    return {
      ...raw,
      keyword,
      orders: buildCloudOrderChoices(orderId, raw.orders),
    };
  });

  const cloudCreatedFolders = computed<readonly FavoritesFolderItemProjection[]>(() => {
    const c = rawCloudSig();
    if (c === null || c.folders.length === 0) return EMPTY_FOLDERS;
    return c.folders.filter((f) => !f.subscribed);
  });

  const cloudSubscribedFolders = computed<readonly FavoritesFolderItemProjection[]>(() => {
    const c = rawCloudSig();
    if (c === null || c.folders.length === 0) return EMPTY_FOLDERS;
    return c.folders.filter((f) => f.subscribed);
  });

  const pickerRows = computed<readonly FavoritesPickerRowProjection[]>(() => {
    const raw = rawPickerSig();
    if (raw === null || raw.rows.length === 0) return EMPTY_PICKER_ROWS;
    return applyOptimisticPickerRows(raw.rows, optimisticPickerChecksSig());
  });

  const picker = computed<FavoritesPickerProjection | null>(() => {
    const raw = rawPickerSig();
    if (raw === null) return null;
    const overrides = optimisticPickerChecksSig();
    if (overrides.size === 0) return raw;
    return {
      ...raw,
      rows: pickerRows(),
    };
  });

  const pgc = computed<FavoritesPgcProjection | null>(() => rawPgcSig());
  const timeline = computed<FavoritesTimelineProjection | null>(() => rawTimelineSig());

  const hasPlayableVideos = computed<boolean>(() => {
    const m = modeSig();
    if (m === 'local') {
      const l = rawLocalSig();
      return l !== null && l.videos.some((v) => !v.unavailable && v.canOpen);
    }
    if (m === 'cloud') {
      const c = rawCloudSig();
      return c !== null && c.videos.some((v) => !v.unavailable && v.canOpen);
    }
    return false;
  });

  const hasMore = computed<boolean>(() => {
    const m = modeSig();
    if (m === 'cloud') {
      return rawCloudSig()?.hasMore === true;
    }
    if (m === 'pgc') {
      return rawPgcSig()?.hasMore === true;
    }
    return false;
  });

  const loadFailure = computed<LoadFailure | null>(() => loadFailureSig());

  function sync(input: FavoritesProjection, rawLoadFailure?: LoadFailure | null): void {
    const nextMode = input.mode;
    const nextOrganize = Boolean(input.organize);
    const nextPickerCloud = input.picker?.cloud === true;
    const nextTopTabs = normalizeTopTabs(nextMode, nextOrganize, nextPickerCloud, input.topTabs);
    const nextGate = input.gate ?? null;
    const nextQueueVisible = Boolean(input.queueVisible);
    const nextLoading = Boolean(input.loading);
    const nextPending = Boolean(input.pending);
    const nextCoarse = Boolean(input.coarse);
    const nextInitialScrollY =
      typeof input.initialScrollY === 'number' && Number.isFinite(input.initialScrollY)
        ? Math.max(0, input.initialScrollY)
        : 0;
    const nextLocal = input.local ?? null;
    const nextCloud = input.cloud ?? null;
    const nextPicker = input.picker ?? null;
    const nextPgc = input.pgc ?? null;
    const nextTimeline = input.timeline ?? null;
    const nextLoadFailure = normalizeLoadFailure(rawLoadFailure);

    appendInFlight = false;

    batch(() => {
      if (untrack(localQueryOverrideSig) !== null) localQueryOverrideSig(null);
      if (untrack(localSortOverrideSig) !== null) localSortOverrideSig(null);
      if (untrack(cloudKeywordOverrideSig) !== null) cloudKeywordOverrideSig(null);
      if (untrack(cloudOrderOverrideSig) !== null) cloudOrderOverrideSig(null);
      if (untrack(optimisticPickerChecksSig).size > 0) {
        optimisticPickerChecksSig(EMPTY_PICKER_OVERRIDES);
      }

      if (untrack(modeSig) !== nextMode) modeSig(nextMode);
      if (untrack(organizeSig) !== nextOrganize) organizeSig(nextOrganize);
      if (!sameTopTabs(untrack(topTabsSig), nextTopTabs)) topTabsSig(nextTopTabs);
      if (!sameGate(untrack(gateSig), nextGate)) gateSig(nextGate);
      if (untrack(queueVisibleSig) !== nextQueueVisible) queueVisibleSig(nextQueueVisible);
      if (untrack(loadingSig) !== nextLoading) loadingSig(nextLoading);
      if (untrack(pendingSig) !== nextPending) pendingSig(nextPending);
      if (untrack(coarseSig) !== nextCoarse) coarseSig(nextCoarse);
      if (untrack(initialScrollYSig) !== nextInitialScrollY) initialScrollYSig(nextInitialScrollY);

      if (!sameLocal(untrack(rawLocalSig), nextLocal)) rawLocalSig(nextLocal);
      if (!sameCloud(untrack(rawCloudSig), nextCloud)) rawCloudSig(nextCloud);
      if (!samePicker(untrack(rawPickerSig), nextPicker)) rawPickerSig(nextPicker);
      if (!samePgc(untrack(rawPgcSig), nextPgc)) rawPgcSig(nextPgc);
      if (!sameTimeline(untrack(rawTimelineSig), nextTimeline)) rawTimelineSig(nextTimeline);
      if (!sameLoadFailure(untrack(loadFailureSig), nextLoadFailure)) {
        loadFailureSig(nextLoadFailure);
      }
    });
  }

  function retry(phase?: LoadFailurePhase): void {
    emitIntent({ kind: 'retry', ...(phase ? { phase } : {}) });
  }

  function switchTopTab(tab: FavoritesTopTabId): void {
    const curMode = untrack(modeSig);
    if (curMode === 'picker' && (untrack(pendingSig) || untrack(rawPickerSig)?.pending === true)) {
      return;
    }
    const curActive = untrack(activeTopTab);
    const hasFolderParam =
      (curMode === 'local' && untrack(rawLocalSig)?.hasFolderParam === true) ||
      (curMode === 'cloud' && untrack(rawCloudSig)?.hasFolderParam === true);
    if (tab === curActive && curMode !== 'timeline' && !hasFolderParam) {
      return;
    }
    emitFavorites({ kind: 'favoritesAction', op: 'switchTopTab', tab });
  }

  function selectFolder(scope: FavoritesFolderScope, folderId: string, replace?: boolean): void {
    if (folderId.length === 0) return;
    emitFavorites({
      kind: 'favoritesAction',
      op: 'selectFolder',
      scope,
      folderId,
      ...(replace !== undefined ? { replace } : {}),
    });
  }

  function openFolderMenu(
    scope: FavoritesFolderScope,
    folderId: string,
    anchor?: AnchorBoxTuple,
  ): void {
    if (folderId.length === 0) return;
    emitFavorites({
      kind: 'favoritesAction',
      op: 'openFolderMenu',
      scope,
      folderId,
      ...(anchor !== undefined ? { anchor } : {}),
    });
  }

  function openFolderSelectMenu(anchor?: AnchorBoxTuple): void {
    emitFavorites({
      kind: 'favoritesAction',
      op: 'openFolderSelectMenu',
      ...(anchor !== undefined ? { anchor } : {}),
    });
  }

  function openSortMenu(anchor?: AnchorBoxTuple): void {
    emitFavorites({
      kind: 'favoritesAction',
      op: 'openSortMenu',
      ...(anchor !== undefined ? { anchor } : {}),
    });
  }

  function setLocalQuery(query: string): void {
    const bounded = clampUnicodeChars(query, UI_INTENT_LIMITS.localQuery);
    if (bounded === untrack(localQuery)) {
      return;
    }
    const prevOverride = untrack(localQueryOverrideSig);
    localQueryOverrideSig(bounded);
    const res = emitFavorites({ kind: 'favoritesAction', op: 'setLocalQuery', query: bounded });
    if (isUiIntentEmitResult(res) && !res.ok) {
      localQueryOverrideSig(prevOverride);
    }
  }

  function setLocalSort(sort: LocalSortId): void {
    const normalized = normalizeLocalSortId(sort);
    if (normalized === untrack(localSortId)) {
      return;
    }
    localSortOverrideSig(normalized);
    emitFavorites({ kind: 'favoritesAction', op: 'setLocalSort', sort: normalized });
  }

  function promptLocalQuery(): void {
    emitFavorites({ kind: 'favoritesAction', op: 'promptLocalQuery' });
  }

  function setCloudOrder(order: CloudOrderId): void {
    const normalized = normalizeCloudOrderId(order);
    if (normalized === untrack(cloudOrder)) {
      return;
    }
    cloudOrderOverrideSig(normalized);
    emitFavorites({ kind: 'favoritesAction', op: 'setCloudOrder', order: normalized });
  }

  function setCloudKeyword(keyword: string): void {
    const bounded = clampUnicodeChars(keyword, UI_INTENT_LIMITS.cloudKeyword);
    if (bounded === untrack(cloudKeyword)) {
      return;
    }
    const prevOverride = untrack(cloudKeywordOverrideSig);
    cloudKeywordOverrideSig(bounded);
    const res = emitFavorites({
      kind: 'favoritesAction',
      op: 'setCloudKeyword',
      keyword: bounded,
    });
    if (isUiIntentEmitResult(res) && !res.ok) {
      cloudKeywordOverrideSig(prevOverride);
    }
  }

  function promptCloudKeyword(): void {
    emitFavorites({ kind: 'favoritesAction', op: 'promptCloudKeyword' });
  }

  function createFolder(scope: FavoritesFolderScope, anchor?: AnchorBoxTuple): void {
    emitFavorites({
      kind: 'favoritesAction',
      op: 'createFolder',
      scope,
      ...(anchor !== undefined ? { anchor } : {}),
    });
  }

  function openDetailMenu(scope: FavoritesFolderScope, anchor?: AnchorBoxTuple): void {
    emitFavorites({
      kind: 'favoritesAction',
      op: 'openDetailMenu',
      scope,
      ...(anchor !== undefined ? { anchor } : {}),
    });
  }

  function playAll(): void {
    if (untrack(pendingSig) || !untrack(hasPlayableVideos)) {
      return;
    }
    emitFavorites({ kind: 'favoritesAction', op: 'playAll' });
  }

  function enqueueAll(): void {
    if (untrack(pendingSig) || !untrack(hasPlayableVideos)) {
      return;
    }
    emitFavorites({ kind: 'favoritesAction', op: 'enqueueAll' });
  }

  function findActiveVideo(index: number, id?: string): LibraryVideoItemProjection | undefined {
    const curMode = untrack(modeSig);
    const list =
      curMode === 'cloud'
        ? untrack(rawCloudSig)?.videos
        : curMode === 'local'
          ? untrack(rawLocalSig)?.videos
          : undefined;
    if (list === undefined) return undefined;
    if (id !== undefined && id.length > 0) {
      return list.find((item) => item.id === id);
    }
    return list.find((item) => item.index === index);
  }

  function openVideo(index: number): void {
    const video = findActiveVideo(index);
    if (video === undefined || video.unavailable || !video.canOpen) {
      return;
    }
    emitFavorites({ kind: 'favoritesAction', op: 'openVideo', index: video.index });
  }

  function removeVideo(index: number, id?: string): void {
    if (untrack(pendingSig)) return;
    const video = findActiveVideo(index, id);
    if (video === undefined || !video.canRemove) {
      return;
    }
    const stableId = id !== undefined && id.length > 0 ? id : video.id;
    emitFavorites({
      kind: 'favoritesAction',
      op: 'removeVideo',
      index: video.index,
      ...(stableId.length > 0 ? { id: stableId } : {}),
    });
  }

  function openVideoAuthor(mid: string): void {
    const trimmed = mid.trim();
    if (trimmed.length === 0) return;
    emitFavorites({ kind: 'favoritesAction', op: 'openVideoAuthor', mid: trimmed });
  }

  function openVideoMenu(index: number, anchor?: AnchorBoxTuple): void {
    const video = findActiveVideo(index);
    if (video === undefined || !video.hasMenu) {
      return;
    }
    emitFavorites({
      kind: 'favoritesAction',
      op: 'openVideoMenu',
      index: video.index,
      ...(anchor !== undefined ? { anchor } : {}),
    });
  }

  function pickerToggle(index: number, id?: string): void {
    const curPicker = untrack(picker);
    if (curPicker === null || curPicker.pending || untrack(pendingSig)) {
      return;
    }
    const row =
      id !== undefined && id.length > 0
        ? curPicker.rows.find((r) => r.id === id)
        : curPicker.rows.find((r) => r.index === index);
    if (row === undefined || row.disabled) {
      return;
    }
    if (!curPicker.organize) {
      const next = new Map(untrack(optimisticPickerChecksSig));
      next.set(row.index, !row.checked);
      optimisticPickerChecksSig(next);
    }
    const stableId = id !== undefined && id.length > 0 ? id : row.id;
    emitFavorites({
      kind: 'favoritesAction',
      op: 'pickerToggle',
      index: row.index,
      ...(stableId.length > 0 ? { id: stableId } : {}),
    });
  }

  function pickerSubmit(): void {
    const curPicker = untrack(rawPickerSig);
    if (curPicker === null || curPicker.pending || !curPicker.canSubmit || untrack(pendingSig)) {
      return;
    }
    emitFavorites({ kind: 'favoritesAction', op: 'pickerSubmit' });
  }

  function pickerCancel(): void {
    const curPicker = untrack(rawPickerSig);
    if (curPicker !== null && !curPicker.canCancel) {
      return;
    }
    emitFavorites({ kind: 'favoritesAction', op: 'pickerCancel' });
  }

  function pickerRetry(): void {
    const curPicker = untrack(rawPickerSig);
    if (curPicker?.pending === true || untrack(pendingSig)) {
      return;
    }
    emitFavorites({ kind: 'favoritesAction', op: 'pickerRetry' });
  }

  function selectPgcTarget(target: PgcTargetInput): void {
    emitFavorites({
      kind: 'favoritesAction',
      op: 'selectPgcTarget',
      tab: target.tab,
      ...(target.followType !== undefined ? { followType: target.followType } : {}),
      ...(target.followStatus !== undefined ? { followStatus: target.followStatus } : {}),
      ...(target.timelineType !== undefined ? { timelineType: target.timelineType } : {}),
      ...(target.date !== undefined ? { date: target.date } : {}),
    });
  }

  function openSeason(index: number): void {
    const curPgc = untrack(rawPgcSig);
    const item = curPgc?.items.find((entry) => entry.index === index);
    if (item === undefined) return;
    emitFavorites({ kind: 'favoritesAction', op: 'openSeason', index: item.index });
  }

  function openSeasonMenu(index: number, anchor?: AnchorBoxTuple): void {
    const curPgc = untrack(rawPgcSig);
    const item = curPgc?.items.find((entry) => entry.index === index);
    if (item === undefined) return;
    emitFavorites({
      kind: 'favoritesAction',
      op: 'openSeasonMenu',
      index: item.index,
      ...(anchor !== undefined ? { anchor } : {}),
    });
  }

  function openEpisode(index: number): void {
    const curTimeline = untrack(rawTimelineSig);
    const item = curTimeline?.items.find((entry) => entry.index === index);
    if (item === undefined) return;
    emitFavorites({ kind: 'favoritesAction', op: 'openEpisode', index: item.index });
  }

  function triggerPgcNoticeAction(): void {
    const notice = untrack(rawPgcSig)?.notice;
    if (notice === null || notice === undefined) return;
    if (notice.actionKind === 'login') {
      goLogin();
      return;
    }
    if (notice.actionKind === 'search') {
      goSearch();
      return;
    }
    selectPgcTarget({
      tab: 'pgc',
      followType: notice.followType ?? 1,
      followStatus: 0,
    });
  }

  function loadMore(): void {
    if (
      appendInFlight ||
      untrack(loadingSig) ||
      untrack(pendingSig) ||
      untrack(loadFailureSig)?.phase === 'append'
    ) {
      return;
    }
    const curMode = untrack(modeSig);
    if (curMode === 'cloud') {
      const c = untrack(rawCloudSig);
      if (c === null || !c.hasMore || c.loading || c.videos.length === 0) return;
    } else if (curMode === 'pgc') {
      const p = untrack(rawPgcSig);
      if (p === null || !p.hasMore || p.loading || p.items.length === 0) return;
    } else {
      return;
    }
    appendInFlight = true;
    emitFavorites({ kind: 'favoritesAction', op: 'loadMore' });
  }

  function refresh(): void {
    if (untrack(pendingSig)) return;
    emitFavorites({ kind: 'favoritesAction', op: 'refresh' });
  }

  function back(): void {
    emitFavorites({ kind: 'favoritesAction', op: 'back' });
  }

  function goLogin(): void {
    emitFavorites({ kind: 'favoritesAction', op: 'goLogin' });
  }

  function goSearch(): void {
    emitFavorites({ kind: 'favoritesAction', op: 'goSearch' });
  }

  if (initial !== undefined && initial !== null) {
    sync(initial, initialLoadFailure);
  }

  return {
    mode,
    organize,
    topTabs,
    activeTopTab,
    gate,
    queueVisible,
    loading,
    pending,
    coarse,
    initialScrollY,
    local,
    localQuery,
    localSortId,
    localSortLabel,
    localSortChoices,
    cloud,
    cloudKeyword,
    cloudOrder,
    cloudCreatedFolders,
    cloudSubscribedFolders,
    picker,
    pickerRows,
    pgc,
    timeline,
    hasPlayableVideos,
    hasMore,
    loadFailure,
    sync,
    retry,
    switchTopTab,
    selectFolder,
    openFolderMenu,
    openFolderSelectMenu,
    openSortMenu,
    setLocalQuery,
    setLocalSort,
    promptLocalQuery,
    setCloudOrder,
    setCloudKeyword,
    promptCloudKeyword,
    createFolder,
    openDetailMenu,
    playAll,
    enqueueAll,
    openVideo,
    removeVideo,
    openVideoAuthor,
    openVideoMenu,
    pickerToggle,
    pickerSubmit,
    pickerCancel,
    pickerRetry,
    selectPgcTarget,
    openSeason,
    openSeasonMenu,
    openEpisode,
    triggerPgcNoticeAction,
    loadMore,
    refresh,
    back,
    goLogin,
    goSearch,
  };
}
