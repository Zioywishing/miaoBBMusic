import { batch, computed, signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { IconName } from '../../components/icons/lucide';
import type { MenuItemSpec } from '../../components/Menu';
import {
  normalizeLoadFailure,
  sameLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  FavoritesChildFolderChip,
  FavoritesCloudFolderCapabilities,
  FavoritesCloudFolderItemProjection,
  FavoritesCloudOrderId,
  FavoritesCloudProjection,
  FavoritesLocalFolderItemProjection,
  FavoritesLocalProjection,
  FavoritesMode,
  FavoritesPgcProjection,
  FavoritesPgcSeasonItem,
  FavoritesPickerKind,
  FavoritesPickerProjection,
  FavoritesPickerRowProjection,
  FavoritesProjection,
  FavoritesTimelineDayProjection,
  FavoritesTimelineEpisodeItem,
  FavoritesTimelineProjection,
} from '../../contracts/favorites';
import type { LibraryVideoItemProjection } from '../../contracts/library';
import {
  UI_INTENT_LIMITS,
  clampUnicodeChars,
  emitUiIntent,
  isUiIntentEmitResult,
  type AnchorBoxTuple,
  type FavoritesActionIntent,
  type UiIntentEmitter,
} from '../../native/uiIntents';
import {
  canOpenLibraryAuthor,
  confirmLibraryVideoRemove,
  hasLibraryCardMenu,
  openLibraryCardMenu,
} from '../../features/videoCard/libraryMenu';
import { clamp01, sanitizeCount, sanitizeNonNegative } from '../../utils/collections';
import {
  formatDurationMs,
  formatPlayCount,
  formatPublishDate,
  formatWeekdayLabel,
} from '../../utils/format';
import type { TsOverlayStore } from '../overlay';

export type {
  FavoritesChildFolderChip,
  FavoritesCloudFolderCapabilities,
  FavoritesCloudFolderItemProjection,
  FavoritesCloudOrderId,
  FavoritesCloudProjection,
  FavoritesLocalFolderItemProjection,
  FavoritesLocalProjection,
  FavoritesMode,
  FavoritesPgcProjection,
  FavoritesPgcSeasonItem,
  FavoritesPickerKind,
  FavoritesPickerProjection,
  FavoritesPickerRowProjection,
  FavoritesProjection,
  FavoritesTimelineDayProjection,
  FavoritesTimelineEpisodeItem,
  FavoritesTimelineProjection,
  LibraryVideoItemProjection,
  LoadFailure,
  LoadFailurePhase,
};

export type FavoritesTopTabId = 'local' | 'cloud' | 'later' | 'pgc';
export type FavoritesFolderScope = 'local' | 'cloud';
export type LocalSortId = 'added' | 'title' | 'author' | 'duration';
export type CloudOrderId = FavoritesCloudOrderId;

export interface FavoritesTopTabItem {
  readonly id: FavoritesTopTabId;
  readonly label: string;
  readonly active: boolean;
}

export interface FavoritesGateView {
  readonly icon: IconName;
  readonly title: string;
  readonly hint: string;
  readonly buttonLabel: string;
}

export interface FavoritesOptionItem {
  readonly id: string;
  readonly label: string;
  readonly active: boolean;
}

export interface FavoritesFolderCardItem {
  readonly id: string;
  readonly title: string;
  readonly meta: string;
  readonly countText: string;
  readonly coverAsset: string;
  readonly active: boolean;
  readonly isPrivate: boolean;
  readonly subscribed: boolean;
  readonly hasMenu: boolean;
}

export interface FavoritesVideoItem extends LibraryVideoItemProjection {
  readonly canOpenAuthor: boolean;
  readonly hasMenu: boolean;
  readonly durationText: string;
  readonly playCountText: string;
  readonly statusText: string;
  readonly publishDateText: string;
  readonly progress: number | null;
  readonly displayAuthor: string;
}

export interface FavoritesLocalView {
  readonly folders: readonly FavoritesFolderCardItem[];
  readonly activeFolderId: string;
  readonly hasFolderParam: boolean;
  readonly selectedPath: string;
  readonly canCreate: boolean;
  readonly canCreateChild: boolean;
  readonly hasDetailMenu: boolean;
  readonly query: string;
  readonly sortId: LocalSortId;
  readonly sortLabel: string;
  readonly sortChoices: readonly FavoritesOptionItem[];
  readonly childFolders: readonly FavoritesChildFolderChip[];
  readonly videos: readonly FavoritesVideoItem[];
  readonly loading: boolean;
  readonly folderLoading: boolean;
  readonly emptyText: string;
  readonly canClearQuery: boolean;
}

export interface FavoritesCloudView {
  readonly external: boolean;
  readonly folders: readonly FavoritesFolderCardItem[];
  readonly createdCount: number;
  readonly subscribedCount: number;
  readonly activeFolderId: string;
  readonly hasFolderParam: boolean;
  readonly detailTitle: string;
  readonly detailSubtitle: string;
  readonly detailIntro: string;
  readonly detailPrivate: boolean;
  readonly mediaCount: number;
  readonly canCreate: boolean;
  readonly hasDetailMenu: boolean;
  readonly showSearch: boolean;
  readonly keyword: string;
  readonly orders: readonly FavoritesOptionItem[];
  readonly videos: readonly FavoritesVideoItem[];
  readonly resourcesError: boolean;
  readonly loading: boolean;
  readonly hasMore: boolean;
  readonly emptyText: string;
  readonly footerText: string;
}

export interface FavoritesPickerRowView extends FavoritesPickerRowProjection {
  readonly countText: string;
}

export interface FavoritesPickerView {
  readonly cloud: boolean;
  readonly kind: FavoritesPickerKind;
  readonly organize: boolean;
  readonly title: string;
  readonly sourceTitle: string;
  readonly submitLabel: string;
  readonly canSubmit: boolean;
  readonly canCancel: boolean;
  readonly canCreate: boolean;
  readonly emptyText: string;
  readonly error: boolean;
  readonly loading: boolean;
  readonly pending: boolean;
  readonly rows: readonly FavoritesPickerRowView[];
}

export interface FavoritesPgcTabOption {
  readonly label: string;
  readonly active: boolean;
  readonly tab: 'pgc' | 'timeline';
  readonly followType?: number | undefined;
  readonly followStatus?: number | undefined;
  readonly timelineType?: number | undefined;
  readonly date?: string | undefined;
}

export interface FavoritesPgcNotice {
  readonly title: string;
  readonly hint: string;
  readonly buttonLabel: string;
  readonly actionKind: 'login' | 'search' | 'resetStatus';
  readonly followType?: number | undefined;
}

export interface FavoritesPgcSeasonView extends FavoritesPgcSeasonItem {
  readonly metaText: string;
  readonly progressText: string;
  readonly watched: boolean;
}

export interface FavoritesPgcView {
  readonly kindTabs: readonly FavoritesPgcTabOption[];
  readonly statusTabs: readonly FavoritesPgcTabOption[];
  readonly countText: string;
  readonly loading: boolean;
  readonly hasMore: boolean;
  readonly notice: FavoritesPgcNotice | null;
  readonly items: readonly FavoritesPgcSeasonView[];
  readonly footerText: string;
}

export interface FavoritesTimelineView {
  readonly kindTabs: readonly FavoritesPgcTabOption[];
  readonly typeTabs: readonly FavoritesPgcTabOption[];
  readonly dayTabs: readonly FavoritesPgcTabOption[];
  readonly countText: string;
  readonly loading: boolean;
  readonly emptyText: string;
  readonly items: readonly FavoritesTimelineEpisodeItem[];
}

export interface PgcTargetInput {
  readonly tab: 'pgc' | 'timeline';
  readonly followType?: number | undefined;
  readonly followStatus?: number | undefined;
  readonly timelineType?: number | undefined;
  readonly date?: string | undefined;
}

export interface FavoritesStoreDeps {
  readonly emitIntent?: UiIntentEmitter | undefined;
  readonly queueVisible?: (() => boolean) | undefined;
  readonly overlay?: TsOverlayStore | undefined;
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

export const DEFAULT_FAVORITES_TOP_TABS: readonly FavoritesTopTabItem[] = Object.freeze([
  { id: 'local', label: '本地收藏', active: true },
  { id: 'cloud', label: 'B 站收藏', active: false },
  { id: 'later', label: '稍后再看', active: false },
  { id: 'pgc', label: '追番追剧', active: false },
]);

export const FAVORITES_CLOUD_AUTH_GATE: FavoritesGateView = Object.freeze({
  icon: 'cloud',
  title: '未登录 B 站账号',
  hint: '登录后可同步浏览 B 站云端收藏夹、一键播放或导入本地',
  buttonLabel: '去登录',
});

export const DEFAULT_FAVORITES_PROJECTION: FavoritesProjection = Object.freeze({
  mode: 'local',
  organize: false,
  authRequired: false,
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

const PGC_STATUS_LABELS = ['全部', '想看', '在看', '看过'] as const;
const PGC_FOLLOW_MARKS = ['', '想看', '在看', '看过'] as const;
const EMPTY_FOLDER_CARDS: readonly FavoritesFolderCardItem[] = Object.freeze([]);
const EMPTY_PICKER_ROWS: readonly FavoritesPickerRowView[] = Object.freeze([]);
const EMPTY_PICKER_OVERRIDES: ReadonlyMap<string, boolean> = new Map();

export interface FavoritesStore {
  readonly mode: Accessor<FavoritesMode>;
  readonly organize: Accessor<boolean>;
  readonly authRequired: Accessor<boolean>;
  readonly topTabs: Accessor<readonly FavoritesTopTabItem[]>;
  readonly activeTopTab: Accessor<FavoritesTopTabId>;
  readonly gate: Accessor<FavoritesGateView | null>;
  readonly queueVisible: Accessor<boolean>;
  readonly loading: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly coarse: Accessor<boolean>;
  readonly initialScrollY: Accessor<number>;
  readonly local: Accessor<FavoritesLocalView | null>;
  readonly localQuery: Accessor<string>;
  readonly localSortId: Accessor<LocalSortId>;
  readonly localSortLabel: Accessor<string>;
  readonly localSortChoices: Accessor<readonly FavoritesOptionItem[]>;
  readonly cloud: Accessor<FavoritesCloudView | null>;
  readonly cloudKeyword: Accessor<string>;
  readonly cloudOrder: Accessor<CloudOrderId>;
  readonly cloudCreatedFolders: Accessor<readonly FavoritesFolderCardItem[]>;
  readonly cloudSubscribedFolders: Accessor<readonly FavoritesFolderCardItem[]>;
  readonly picker: Accessor<FavoritesPickerView | null>;
  readonly pickerRows: Accessor<readonly FavoritesPickerRowView[]>;
  readonly pgc: Accessor<FavoritesPgcView | null>;
  readonly timeline: Accessor<FavoritesTimelineView | null>;
  readonly hasPlayableVideos: Accessor<boolean>;
  readonly hasMore: Accessor<boolean>;
  readonly loadFailure: Accessor<LoadFailure | null>;
  sync(input: FavoritesProjection, loadFailure?: LoadFailure | null): void;
  reset(): void;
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
  createFolder(
    scope: FavoritesFolderScope,
    parentIdOrAnchor?: string | AnchorBoxTuple,
    anchor?: AnchorBoxTuple,
  ): void;
  openDetailMenu(
    scopeOrAnchor?: FavoritesFolderScope | AnchorBoxTuple,
    anchor?: AnchorBoxTuple,
  ): void;
  organizeTransfer(copy: boolean, targetFolderId: string, ids?: readonly string[]): void;
  playAll(): void;
  enqueueAll(): void;
  openVideo(id: string): void;
  removeVideo(id: string): void;
  openVideoAuthor(mid: string): void;
  openVideoMenu(id: string, anchor?: AnchorBoxTuple): void;
  pickerToggle(id: string, anchor?: AnchorBoxTuple): void;
  pickerSubmit(): void;
  pickerCancel(): void;
  pickerRetry(): void;
  selectPgcTarget(target: PgcTargetInput): void;
  openSeason(index: number): void;
  openSeasonMenu(
    seasonId: string,
    currentStatus: number,
    title: string,
    anchor?: AnchorBoxTuple,
  ): void;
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

function buildLocalSortChoices(sortId: LocalSortId): readonly FavoritesOptionItem[] {
  return LOCAL_SORT_OPTIONS.map((opt) => ({
    id: opt.id,
    label: opt.label,
    active: opt.id === sortId,
  }));
}

function buildCloudOrderChoices(orderId: CloudOrderId): readonly FavoritesOptionItem[] {
  return CLOUD_ORDER_OPTIONS.map((opt) => ({
    id: opt.id,
    label: opt.label,
    active: opt.id === orderId,
  }));
}

/**
 * Pure TS local favorites filter & sort over projected library video entries.
 */
export function filterAndSortLocalVideos(
  videos: readonly LibraryVideoItemProjection[],
  query: string,
  sortId: LocalSortId,
): readonly LibraryVideoItemProjection[] {
  const term = query.trim().toLowerCase();
  const filtered =
    term.length === 0
      ? videos
      : videos.filter(
          (v) => v.title.toLowerCase().includes(term) || v.author.toLowerCase().includes(term),
        );

  if (sortId === 'added' || filtered.length <= 1) {
    return filtered;
  }

  return filtered
    .map((item, pos) => ({ item, pos }))
    .sort((a, b) => {
      if (sortId === 'title') {
        if (a.item.title !== b.item.title) {
          return a.item.title < b.item.title ? -1 : 1;
        }
        return a.pos - b.pos;
      }
      if (sortId === 'author') {
        if (a.item.author !== b.item.author) {
          return a.item.author < b.item.author ? -1 : 1;
        }
        if (a.item.title !== b.item.title) {
          return a.item.title < b.item.title ? -1 : 1;
        }
        return a.pos - b.pos;
      }
      // duration descending
      const diff = b.item.durationMs - a.item.durationMs;
      return diff !== 0 ? diff : a.pos - b.pos;
    })
    .map((entry) => entry.item);
}

/**
 * Pure TS 7-day rolling timeline window centered on the selected date (or today).
 */
export function sliceTimelineDayWindow(
  days: readonly FavoritesTimelineDayProjection[],
  selectedDate: string,
): {
  readonly selectedIndex: number;
  readonly selectedDate: string;
  readonly windowDays: readonly FavoritesTimelineDayProjection[];
} {
  if (days.length === 0) {
    return { selectedIndex: 0, selectedDate: '', windowDays: [] };
  }
  const todayIdx = days.findIndex((day) => day.isToday);
  const trimmed = selectedDate.trim();
  const matchedIdx = trimmed.length > 0 ? days.findIndex((day) => day.date === trimmed) : -1;
  const centerIdx = matchedIdx >= 0 ? matchedIdx : todayIdx >= 0 ? todayIdx : 0;
  const maxStart = Math.max(0, days.length - 7);
  const start = Math.max(0, Math.min(centerIdx - 3, maxStart));
  const end = Math.min(days.length, start + 7);
  return {
    selectedIndex: centerIdx,
    selectedDate: days[centerIdx]?.date ?? '',
    windowDays: days.slice(start, end),
  };
}

/**
 * Formats a raw `LibraryVideoItemProjection` for Local or Cloud Favorites display.
 */
export function formatFavoritesVideoItem(
  item: LibraryVideoItemProjection,
  scope: FavoritesFolderScope,
  now?: Date,
): FavoritesVideoItem {
  const invalid = item.unavailable;
  const isLive = item.business === 'live';
  const isArticle = item.business === 'article';

  let progress: number | null = null;
  if (!invalid && !isLive && !isArticle && item.durationMs > 0) {
    if (item.watched || item.positionMs + 1500 >= item.durationMs) {
      progress = 1;
    } else if (item.positionMs > 0) {
      progress = clamp01(item.positionMs / item.durationMs);
    }
  }

  const durationText =
    !invalid && !isLive && !isArticle && item.durationMs > 0
      ? formatDurationMs(item.durationMs)
      : '';

  let displayAuthor = item.author.trim();
  if (item.business === 'pgc') {
    const subtitle = [item.badge.trim(), item.showTitle.trim()].filter(Boolean).join(' · ');
    if (subtitle.length > 0) {
      displayAuthor = subtitle;
    }
  }
  if (scope === 'cloud' && displayAuthor.length === 0) {
    displayAuthor = '未知 UP 主';
  }

  const playCountText =
    !invalid && scope === 'cloud'
      ? formatPlayCount(item.playCount, { withUnit: true, trimZero: false, emptyOnZero: false })
      : '';

  const publishDateText =
    !invalid && item.watchedAtMs > 0 ? formatPublishDate(item.watchedAtMs, now) : '';

  return {
    ...item,
    canOpenAuthor: canOpenLibraryAuthor(item, scope),
    hasMenu: hasLibraryCardMenu(item),
    durationText,
    playCountText,
    statusText: '',
    publishDateText,
    progress,
    displayAuthor,
  };
}

function hasLocalFolderMenu(folder: FavoritesLocalFolderItemProjection): boolean {
  return folder.canRename || folder.canDelete || folder.canCreateChild || folder.canExportM3u8;
}

function hasCloudCapabilities(caps: FavoritesCloudFolderCapabilities): boolean {
  return (
    caps.canEditTitle ||
    caps.canEditIntro ||
    caps.canTogglePrivacy ||
    caps.canDelete ||
    caps.canUnsubscribe ||
    caps.canImportLocal ||
    caps.canExportM3u8 ||
    caps.canRefresh
  );
}

function formatLocalFolderCard(
  folder: FavoritesLocalFolderItemProjection,
): FavoritesFolderCardItem {
  const countText = `${sanitizeCount(folder.mediaCount)} 个视频`;
  return {
    id: folder.id,
    title: folder.title,
    meta: countText,
    countText,
    coverAsset: folder.coverAsset,
    active: folder.active,
    isPrivate: folder.isPrivate,
    subscribed: false,
    hasMenu: hasLocalFolderMenu(folder),
  };
}

function isCloudFolderSubscribed(
  folder: Pick<FavoritesCloudFolderItemProjection, 'ownership'>,
): boolean {
  return folder.ownership === 'collected';
}

function formatCloudFolderCard(
  folder: FavoritesCloudFolderItemProjection,
): FavoritesFolderCardItem {
  const subscribed = isCloudFolderSubscribed(folder);
  const countText = `${sanitizeCount(folder.mediaCount)} 个视频`;
  const scopeTag = subscribed ? '已订阅' : folder.isPrivate ? '私密' : '公开';
  return {
    id: folder.id,
    title: folder.title,
    meta: `${scopeTag} · ${countText}`,
    countText,
    coverAsset: folder.coverAsset,
    active: folder.active,
    isPrivate: folder.isPrivate,
    subscribed,
    hasMenu: hasCloudCapabilities(folder.capabilities),
  };
}

function requireNonEmpty(errorMessage: string): (value: string) => string | null {
  return (value: string) => (value.trim().length === 0 ? errorMessage : null);
}

function sameLocalFolder(
  a: FavoritesLocalFolderItemProjection,
  b: FavoritesLocalFolderItemProjection,
): boolean {
  return (
    a.id === b.id &&
    a.title === b.title &&
    a.mediaCount === b.mediaCount &&
    a.coverAsset === b.coverAsset &&
    a.active === b.active &&
    a.isPrivate === b.isPrivate &&
    a.canRename === b.canRename &&
    a.canDelete === b.canDelete &&
    a.canCreateChild === b.canCreateChild &&
    a.canExportM3u8 === b.canExportM3u8 &&
    a.canExportJson === b.canExportJson
  );
}

function sameCloudCaps(
  a: FavoritesCloudFolderCapabilities,
  b: FavoritesCloudFolderCapabilities,
): boolean {
  return (
    a.canEditTitle === b.canEditTitle &&
    a.canEditIntro === b.canEditIntro &&
    a.canTogglePrivacy === b.canTogglePrivacy &&
    a.canDelete === b.canDelete &&
    a.canUnsubscribe === b.canUnsubscribe &&
    a.canImportLocal === b.canImportLocal &&
    a.canExportM3u8 === b.canExportM3u8 &&
    a.canRefresh === b.canRefresh
  );
}

function sameCloudFolder(
  a: FavoritesCloudFolderItemProjection,
  b: FavoritesCloudFolderItemProjection,
): boolean {
  return (
    a.id === b.id &&
    a.title === b.title &&
    a.intro === b.intro &&
    a.ownerName === b.ownerName &&
    a.mediaCount === b.mediaCount &&
    a.coverAsset === b.coverAsset &&
    a.active === b.active &&
    a.isPrivate === b.isPrivate &&
    a.ownership === b.ownership &&
    sameCloudCaps(a.capabilities, b.capabilities)
  );
}

function folderPath(local: FavoritesLocalProjection): string {
  return local.ancestry
    .map((node) => node.name)
    .filter(Boolean)
    .join(' / ');
}

function sameChildFolderList(
  a: readonly FavoritesChildFolderChip[],
  b: readonly FavoritesChildFolderChip[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i]!.id !== b[i]!.id || a[i]!.name !== b[i]!.name) return false;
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
    a.durationMs === b.durationMs &&
    a.positionMs === b.positionMs &&
    a.playCount === b.playCount &&
    a.watchedAtMs === b.watchedAtMs &&
    a.order === b.order &&
    a.business === b.business &&
    a.badge === b.badge &&
    a.showTitle === b.showTitle &&
    a.watched === b.watched &&
    a.unavailable === b.unavailable &&
    a.liveOnline === b.liveOnline &&
    a.canOpen === b.canOpen &&
    a.canPlay === b.canPlay &&
    a.canOrganize === b.canOrganize &&
    a.canRemove === b.canRemove
  );
}

function sameVideoList(
  a: readonly LibraryVideoItemProjection[],
  b: readonly LibraryVideoItemProjection[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (!sameVideo(a[i]!, b[i]!)) return false;
  }
  return true;
}

function sameLocal(
  a: FavoritesLocalProjection | null,
  b: FavoritesLocalProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  if (
    a.activeFolderId !== b.activeFolderId ||
    a.hasFolderParam !== b.hasFolderParam ||
    !sameChildFolderList(a.ancestry, b.ancestry) ||
    a.canCreate !== b.canCreate ||
    a.canCreateChild !== b.canCreateChild ||
    a.canExportJson !== b.canExportJson ||
    a.canExportM3u8 !== b.canExportM3u8 ||
    a.loading !== b.loading ||
    a.folderLoading !== b.folderLoading ||
    a.folders.length !== b.folders.length ||
    !sameChildFolderList(a.childFolders, b.childFolders) ||
    !sameVideoList(a.videos, b.videos)
  ) {
    return false;
  }
  for (let i = 0; i < a.folders.length; i++) {
    if (!sameLocalFolder(a.folders[i]!, b.folders[i]!)) return false;
  }
  return true;
}

function sameCloud(
  a: FavoritesCloudProjection | null,
  b: FavoritesCloudProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  if (
    a.external !== b.external ||
    a.activeFolderId !== b.activeFolderId ||
    a.hasFolderParam !== b.hasFolderParam ||
    a.detailTitle !== b.detailTitle ||
    a.detailOwnerName !== b.detailOwnerName ||
    a.detailSubscribed !== b.detailSubscribed ||
    a.detailIntro !== b.detailIntro ||
    a.detailPrivate !== b.detailPrivate ||
    a.mediaCount !== b.mediaCount ||
    a.canCreate !== b.canCreate ||
    a.keyword !== b.keyword ||
    a.activeOrder !== b.activeOrder ||
    a.resourcesError !== b.resourcesError ||
    a.loading !== b.loading ||
    a.hasMore !== b.hasMore ||
    a.folders.length !== b.folders.length ||
    !sameCloudCaps(a.detailCapabilities, b.detailCapabilities) ||
    !sameVideoList(a.videos, b.videos)
  ) {
    return false;
  }
  for (let i = 0; i < a.folders.length; i++) {
    if (!sameCloudFolder(a.folders[i]!, b.folders[i]!)) return false;
  }
  return true;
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
    a.sourceTitle !== b.sourceTitle ||
    a.canSubmit !== b.canSubmit ||
    a.canCancel !== b.canCancel ||
    a.canCreate !== b.canCreate ||
    a.error !== b.error ||
    a.loading !== b.loading ||
    a.pending !== b.pending ||
    a.rows.length !== b.rows.length
  ) {
    return false;
  }
  for (let i = 0; i < a.rows.length; i++) {
    const l = a.rows[i]!;
    const r = b.rows[i]!;
    if (
      l.index !== r.index ||
      l.id !== r.id ||
      l.title !== r.title ||
      l.mediaCount !== r.mediaCount ||
      l.checked !== r.checked ||
      l.isPrivate !== r.isPrivate ||
      l.disabled !== r.disabled
    ) {
      return false;
    }
  }
  return true;
}

function samePgc(a: FavoritesPgcProjection | null, b: FavoritesPgcProjection | null): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  if (
    a.authRequired !== b.authRequired ||
    a.followType !== b.followType ||
    a.followStatus !== b.followStatus ||
    a.total !== b.total ||
    a.loading !== b.loading ||
    a.hasMore !== b.hasMore ||
    a.items.length !== b.items.length
  ) {
    return false;
  }
  for (let i = 0; i < a.items.length; i++) {
    const l = a.items[i]!;
    const r = b.items[i]!;
    if (
      l.index !== r.index ||
      l.seasonId !== r.seasonId ||
      l.mediaKey !== r.mediaKey ||
      l.title !== r.title ||
      l.coverAsset !== r.coverAsset ||
      l.seasonTypeName !== r.seasonTypeName ||
      l.indexShow !== r.indexShow ||
      l.rawProgress !== r.rawProgress ||
      l.followStatus !== r.followStatus
    ) {
      return false;
    }
  }
  return true;
}

function sameTimeline(
  a: FavoritesTimelineProjection | null,
  b: FavoritesTimelineProjection | null,
): boolean {
  if (a === b) return true;
  if (a === null || b === null) return false;
  if (
    a.timelineType !== b.timelineType ||
    a.selectedDate !== b.selectedDate ||
    a.loading !== b.loading ||
    a.days.length !== b.days.length ||
    a.items.length !== b.items.length
  ) {
    return false;
  }
  for (let i = 0; i < a.days.length; i++) {
    const l = a.days[i]!;
    const r = b.days[i]!;
    if (
      l.date !== r.date ||
      l.dayOfWeek !== r.dayOfWeek ||
      l.isToday !== r.isToday ||
      l.episodeCount !== r.episodeCount
    ) {
      return false;
    }
  }
  for (let i = 0; i < a.items.length; i++) {
    const l = a.items[i]!;
    const r = b.items[i]!;
    if (
      l.index !== r.index ||
      l.mediaKey !== r.mediaKey ||
      l.title !== r.title ||
      l.coverAsset !== r.coverAsset ||
      l.pubTime !== r.pubTime ||
      l.stateText !== r.stateText ||
      l.published !== r.published ||
      l.followsText !== r.followsText
    ) {
      return false;
    }
  }
  return true;
}

export function createFavoritesStore(
  deps?: FavoritesStoreDeps | UiIntentEmitter,
  initial?: FavoritesProjection | null,
  initialFailure?: LoadFailure | null,
): FavoritesStore {
  const resolvedDeps: FavoritesStoreDeps =
    typeof deps === 'function' ? { emitIntent: deps } : (deps ?? {});
  const emitIntent = resolvedDeps.emitIntent ?? emitUiIntent;
  const readQueueVisible = resolvedDeps.queueVisible;
  const overlay = resolvedDeps.overlay;

  const modeSig = signal<FavoritesMode>('local');
  const organizeSig = signal(false);
  const authRequiredSig = signal(false);
  const loadingSig = signal(false);
  const pendingSig = signal(false);
  const coarseSig = signal(false);
  const initialScrollYSig = signal(0);

  const rawLocalSig = signal<FavoritesLocalProjection | null>(null);
  const rawCloudSig = signal<FavoritesCloudProjection | null>(null);
  const rawPickerSig = signal<FavoritesPickerProjection | null>(null);
  const rawPgcSig = signal<FavoritesPgcProjection | null>(null);
  const rawTimelineSig = signal<FavoritesTimelineProjection | null>(null);
  const loadFailureSig = signal<LoadFailure | null>(normalizeLoadFailure(initialFailure));

  // Pure TS local filter & sort state (zero Rust round-trips!).
  const localQuerySig = signal<string>('');
  const localSortIdSig = signal<LocalSortId>('added');

  // Optimistic cloud & picker overrides (reconciled on next host sync).
  const cloudKeywordOverrideSig = signal<string | null>(null);
  const cloudOrderOverrideSig = signal<CloudOrderId | null>(null);
  const optimisticPickerChecksSig = signal<ReadonlyMap<string, boolean>>(EMPTY_PICKER_OVERRIDES);

  let appendInFlight = false;

  function emitFavorites(intent: FavoritesActionIntent): unknown {
    return emitIntent(intent);
  }

  const mode = computed<FavoritesMode>(() => modeSig());
  const organize = computed<boolean>(() => organizeSig());
  const authRequired = computed<boolean>(() => authRequiredSig());
  const queueVisible = computed<boolean>(() => Boolean(readQueueVisible?.() ?? false));
  const loading = computed<boolean>(() => loadingSig());
  const pending = computed<boolean>(() => pendingSig());
  const coarse = computed<boolean>(() => coarseSig());
  const initialScrollY = computed<number>(() => initialScrollYSig());

  const activeTopTab = computed<FavoritesTopTabId>(() => {
    const m = modeSig();
    if (m === 'cloud') return 'cloud';
    if (m === 'pgc' || m === 'timeline') return 'pgc';
    if (m === 'picker') return rawPickerSig()?.cloud === true ? 'cloud' : 'local';
    return 'local';
  });

  const topTabs = computed<readonly FavoritesTopTabItem[]>(() => {
    const m = modeSig();
    const org = organizeSig();
    const active = activeTopTab();
    const base =
      m === 'picker' && !org ? DEFAULT_FAVORITES_TOP_TABS.slice(0, 2) : DEFAULT_FAVORITES_TOP_TABS;
    return base.map((tab) => ({ ...tab, active: tab.id === active }));
  });

  const gate = computed<FavoritesGateView | null>(() => {
    if (!authRequiredSig()) return null;
    const m = modeSig();
    if (m === 'pgc' || m === 'timeline' || m === 'local') return null;
    return FAVORITES_CLOUD_AUTH_GATE;
  });

  const localQuery = computed<string>(() => localQuerySig());
  const localSortId = computed<LocalSortId>(() => localSortIdSig());
  const localSortLabel = computed<string>(() => localSortLabelFor(localSortIdSig()));
  const localSortChoices = computed<readonly FavoritesOptionItem[]>(() =>
    buildLocalSortChoices(localSortIdSig()),
  );

  const local = computed<FavoritesLocalView | null>(() => {
    const raw = rawLocalSig();
    if (raw === null) return null;
    const q = localQuerySig();
    const trimmedQ = q.trim();
    const sortId = localSortIdSig();
    const visibleVideos = filterAndSortLocalVideos(raw.videos, q, sortId).map((v) =>
      formatFavoritesVideoItem(v, 'local'),
    );
    const activeFolder = raw.folders.find((f) => f.id === raw.activeFolderId);
    const hasDetailMenu =
      (activeFolder !== undefined && hasLocalFolderMenu(activeFolder)) ||
      raw.canCreateChild ||
      raw.canExportM3u8;
    return {
      folders: raw.folders.map(formatLocalFolderCard),
      activeFolderId: raw.activeFolderId,
      hasFolderParam: raw.hasFolderParam,
      selectedPath: folderPath(raw),
      canCreate: raw.canCreate,
      canCreateChild: raw.canCreateChild,
      hasDetailMenu,
      query: q,
      sortId,
      sortLabel: localSortLabelFor(sortId),
      sortChoices: buildLocalSortChoices(sortId),
      childFolders: raw.childFolders,
      videos: visibleVideos,
      loading: raw.loading,
      folderLoading: raw.folderLoading,
      emptyText:
        trimmedQ.length > 0 ? `当前收藏夹中没有匹配「${trimmedQ}」的视频` : '这个收藏夹还是空的',
      canClearQuery: trimmedQ.length > 0,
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
    return normalizeCloudOrderId(rawCloudSig()?.activeOrder);
  });

  const cloudCreatedFolders = computed<readonly FavoritesFolderCardItem[]>(() => {
    const raw = rawCloudSig();
    if (raw === null || raw.folders.length === 0) return EMPTY_FOLDER_CARDS;
    const out = raw.folders.filter((f) => !isCloudFolderSubscribed(f)).map(formatCloudFolderCard);
    return out.length === 0 ? EMPTY_FOLDER_CARDS : out;
  });

  const cloudSubscribedFolders = computed<readonly FavoritesFolderCardItem[]>(() => {
    const raw = rawCloudSig();
    if (raw === null || raw.folders.length === 0) return EMPTY_FOLDER_CARDS;
    const out = raw.folders.filter((f) => isCloudFolderSubscribed(f)).map(formatCloudFolderCard);
    return out.length === 0 ? EMPTY_FOLDER_CARDS : out;
  });

  const cloudFolderCards = computed<readonly FavoritesFolderCardItem[]>(() => {
    const created = cloudCreatedFolders();
    const subscribed = cloudSubscribedFolders();
    if (created.length === 0 && subscribed.length === 0) return EMPTY_FOLDER_CARDS;
    if (subscribed.length === 0) return created;
    if (created.length === 0) return subscribed;
    return [...created, ...subscribed];
  });

  const cloud = computed<FavoritesCloudView | null>(() => {
    const raw = rawCloudSig();
    if (raw === null) return null;
    const kw = cloudKeyword();
    const trimmedKw = kw.trim();
    const order = cloudOrder();
    const created = cloudCreatedFolders();
    const subscribed = cloudSubscribedFolders();
    const subtitleParts = [`共 ${sanitizeCount(raw.mediaCount)} 个视频`];
    if (raw.detailSubscribed) {
      subtitleParts.push('订阅');
      if (raw.detailOwnerName.trim().length > 0) {
        subtitleParts.push(raw.detailOwnerName.trim());
      }
    }
    const formattedVideos = raw.videos.map((v) => formatFavoritesVideoItem(v, 'cloud'));
    return {
      external: raw.external,
      folders: cloudFolderCards(),
      createdCount: created.length,
      subscribedCount: subscribed.length,
      activeFolderId: raw.activeFolderId,
      hasFolderParam: raw.hasFolderParam,
      detailTitle: raw.detailTitle,
      detailSubtitle: subtitleParts.join(' · '),
      detailIntro: raw.detailIntro,
      detailPrivate: raw.detailPrivate,
      mediaCount: raw.mediaCount,
      canCreate: raw.canCreate,
      hasDetailMenu: hasCloudCapabilities(raw.detailCapabilities),
      showSearch: raw.mediaCount >= 12 || trimmedKw.length > 0,
      keyword: kw,
      orders: buildCloudOrderChoices(order),
      videos: formattedVideos,
      resourcesError: raw.resourcesError,
      loading: raw.loading,
      hasMore: raw.hasMore,
      emptyText:
        trimmedKw.length > 0 ? `未找到包含「${trimmedKw}」的收藏视频` : '这个收藏夹还是空的',
      footerText: `已加载全部 ${formattedVideos.length} 个条目`,
    };
  });

  const pickerRows = computed<readonly FavoritesPickerRowView[]>(() => {
    const raw = rawPickerSig();
    if (raw === null || raw.rows.length === 0) return EMPTY_PICKER_ROWS;
    const overrides = optimisticPickerChecksSig();
    return raw.rows.map((row) => {
      const override = overrides.get(row.id);
      return {
        ...row,
        checked: override !== undefined ? override : row.checked,
        countText: `${sanitizeCount(row.mediaCount)} 个视频`,
      };
    });
  });

  const picker = computed<FavoritesPickerView | null>(() => {
    const raw = rawPickerSig();
    if (raw === null) return null;
    const title =
      raw.kind === 'move'
        ? '移动至收藏夹'
        : raw.kind === 'copy'
          ? '复制至收藏夹'
          : raw.kind === 'transfer'
            ? '选择目标收藏夹'
            : '收藏到';
    return {
      cloud: raw.cloud,
      kind: raw.kind,
      organize: raw.organize,
      title,
      sourceTitle: raw.sourceTitle,
      submitLabel: raw.pending || pendingSig() ? '保存中…' : '完成',
      canSubmit: raw.canSubmit,
      canCancel: raw.canCancel,
      canCreate: raw.canCreate,
      emptyText: raw.organize ? '暂无其他自建收藏夹' : '暂无可用的收藏夹',
      error: raw.error,
      loading: raw.loading,
      pending: raw.pending,
      rows: pickerRows(),
    };
  });

  const pgc = computed<FavoritesPgcView | null>(() => {
    const raw = rawPgcSig();
    if (raw === null) return null;
    const gated = raw.authRequired || authRequiredSig();
    const pgcLoading = !gated && raw.loading && raw.items.length === 0;
    const total = raw.total > 0 ? raw.total : raw.items.length;
    const showStatusParam = !gated && !pgcLoading;

    const kindTabs: FavoritesPgcTabOption[] = [
      {
        label: '追番',
        active: raw.followType === 1,
        tab: 'pgc',
        followType: 1,
        ...(showStatusParam ? { followStatus: raw.followStatus } : {}),
      },
      {
        label: '追剧',
        active: raw.followType === 2,
        tab: 'pgc',
        followType: 2,
        ...(showStatusParam ? { followStatus: raw.followStatus } : {}),
      },
      {
        label: '时间表',
        active: false,
        tab: 'timeline',
      },
    ];

    const statusTabs: FavoritesPgcTabOption[] = gated
      ? []
      : PGC_STATUS_LABELS.map((label, status) => ({
          label,
          active: raw.followStatus === status,
          tab: 'pgc' as const,
          followType: raw.followType,
          followStatus: status,
        }));

    let notice: FavoritesPgcNotice | null = null;
    if (gated) {
      notice = {
        title: '未登录 B 站账号',
        hint: '登录后同步查看你的追番与追剧清单及续看进度，也可切至上方「时间表」免登录浏览本周新番排期',
        buttonLabel: '去登录',
        actionKind: 'login',
      };
    } else if (!pgcLoading && raw.items.length === 0) {
      if (raw.followStatus === 0) {
        notice = {
          title: raw.followType === 2 ? '还没有追剧记录' : '还没有追番记录',
          hint: '可在搜索页「番剧 / 影视」或播放页一键加入',
          buttonLabel: '去搜索发现',
          actionKind: 'search',
        };
      } else {
        notice = {
          title: `暂无「${PGC_STATUS_LABELS[raw.followStatus] ?? ''}」的${raw.followType === 2 ? '影视' : '番剧'}`,
          hint: '可在卡片更多菜单或播放页调整观影状态',
          buttonLabel: '查看全部',
          actionKind: 'resetStatus',
          followType: raw.followType,
        };
      }
    }

    const withStatus = raw.followStatus === 0;
    const items: FavoritesPgcSeasonView[] =
      gated || pgcLoading
        ? []
        : raw.items.map((item) => {
            const mark = withStatus ? (PGC_FOLLOW_MARKS[item.followStatus] ?? '') : '';
            const metaText = [item.seasonTypeName.trim(), item.indexShow.trim(), mark]
              .filter((part) => part.length > 0)
              .join(' · ');
            const trimmedProgress = item.rawProgress.trim();
            const watched = trimmedProgress.length > 0 && trimmedProgress !== '尚未观看';
            return {
              ...item,
              metaText,
              progressText: watched ? trimmedProgress : '尚未观看',
              watched,
            };
          });

    return {
      kindTabs,
      statusTabs,
      countText: gated || pgcLoading ? '' : `共 ${total} 部`,
      loading: pgcLoading,
      hasMore: raw.hasMore,
      notice,
      items,
      footerText: `已显示全部 ${total} 部`,
    };
  });

  const timeline = computed<FavoritesTimelineView | null>(() => {
    const raw = rawTimelineSig();
    if (raw === null) return null;
    const { selectedIndex, selectedDate, windowDays } = sliceTimelineDayWindow(
      raw.days,
      raw.selectedDate,
    );
    const selectedDay = raw.days[selectedIndex];

    const kindTabs: FavoritesPgcTabOption[] = [
      { label: '追番', active: false, tab: 'pgc', followType: 1 },
      { label: '追剧', active: false, tab: 'pgc', followType: 2 },
      { label: '时间表', active: true, tab: 'timeline' },
    ];
    const typeTabs: FavoritesPgcTabOption[] = [
      { label: '番剧', active: raw.timelineType === 1, tab: 'timeline', timelineType: 1 },
      { label: '国创', active: raw.timelineType === 4, tab: 'timeline', timelineType: 4 },
    ];
    const dayTabs: FavoritesPgcTabOption[] = windowDays.map((day) => {
      const week = formatWeekdayLabel(day.dayOfWeek, day.isToday);
      const label = day.date.length > 0 ? `${week} ${day.date}` : week;
      return {
        label,
        active: day.date === selectedDate,
        tab: 'timeline',
        timelineType: raw.timelineType,
        date: day.date,
      };
    });

    const countText =
      selectedDay !== undefined ? `当日 ${sanitizeCount(selectedDay.episodeCount)} 部` : '';

    return {
      kindTabs,
      typeTabs,
      dayTabs,
      countText,
      loading: raw.loading,
      emptyText: '当天暂无排期更新',
      items: raw.items,
    };
  });

  const hasPlayableVideos = computed<boolean>(() => {
    const m = modeSig();
    if (m === 'local') {
      const l = local();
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
    const nextAuthRequired = Boolean(input.authRequired);
    const nextLoading = Boolean(input.loading);
    const nextPending = Boolean(input.pending);
    const nextCoarse = Boolean(input.coarse);
    const nextInitialScrollY = sanitizeNonNegative(input.initialScrollY);
    const nextLocal = input.local ?? null;
    const nextCloud = input.cloud ?? null;
    const nextPicker = input.picker ?? null;
    const nextPgc = input.pgc ?? null;
    const nextTimeline = input.timeline ?? null;
    const nextLoadFailure = normalizeLoadFailure(rawLoadFailure);

    const prevLocalFolderId = untrack(rawLocalSig)?.activeFolderId ?? '';
    const nextLocalFolderId = nextLocal?.activeFolderId ?? '';
    const localFolderChanged =
      prevLocalFolderId.length > 0 &&
      nextLocalFolderId.length > 0 &&
      prevLocalFolderId !== nextLocalFolderId;

    appendInFlight = false;

    batch(() => {
      if (localFolderChanged && untrack(localQuerySig).length > 0) {
        localQuerySig('');
      }
      if (untrack(cloudKeywordOverrideSig) !== null) cloudKeywordOverrideSig(null);
      if (untrack(cloudOrderOverrideSig) !== null) cloudOrderOverrideSig(null);
      if (untrack(optimisticPickerChecksSig).size > 0) {
        optimisticPickerChecksSig(EMPTY_PICKER_OVERRIDES);
      }

      if (untrack(modeSig) !== nextMode) modeSig(nextMode);
      if (untrack(organizeSig) !== nextOrganize) organizeSig(nextOrganize);
      if (untrack(authRequiredSig) !== nextAuthRequired) authRequiredSig(nextAuthRequired);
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

  function reset(): void {
    appendInFlight = false;
    batch(() => {
      localQuerySig('');
      localSortIdSig('added');
      cloudKeywordOverrideSig(null);
      cloudOrderOverrideSig(null);
      optimisticPickerChecksSig(EMPTY_PICKER_OVERRIDES);
      modeSig('local');
      organizeSig(false);
      authRequiredSig(false);
      loadingSig(false);
      pendingSig(false);
      coarseSig(false);
      initialScrollYSig(0);
      rawLocalSig(null);
      rawCloudSig(null);
      rawPickerSig(null);
      rawPgcSig(null);
      rawTimelineSig(null);
      loadFailureSig(null);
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
    const trimmed = folderId.trim();
    if (trimmed.length === 0) return;
    emitFavorites({
      kind: 'favoritesAction',
      op: 'selectFolder',
      scope,
      folderId: trimmed,
      ...(replace !== undefined ? { replace } : {}),
    });
  }

  function openLocalFolderActionMenu(
    folder: {
      readonly id: string;
      readonly title: string;
      readonly canRename: boolean;
      readonly canDelete: boolean;
      readonly canCreateChild: boolean;
      readonly canExportM3u8: boolean;
    },
    anchor?: AnchorBoxTuple,
  ): void {
    if (overlay === undefined || folder.id.trim().length === 0) return;
    const actions: Array<{ readonly spec: MenuItemSpec; readonly run: () => void }> = [];

    if (folder.canRename) {
      actions.push({
        spec: { key: 'rename', label: '重命名', icon: 'edit' },
        run: () => {
          overlay.openInput({
            title: '重命名收藏夹',
            label: '收藏夹新名称',
            placeholder: '请输入新名称',
            initialValue: folder.title,
            maxLength: UI_INTENT_LIMITS.folderName,
            validate: requireNonEmpty('收藏夹名称不能为空'),
            onSubmit: (value) => {
              const name = clampUnicodeChars(value.trim(), UI_INTENT_LIMITS.folderName);
              if (name.length > 0) {
                emitFavorites({
                  kind: 'favoritesAction',
                  op: 'renameLocalFolder',
                  folderId: folder.id,
                  name,
                });
              }
            },
          });
        },
      });
    }

    if (folder.canCreateChild) {
      actions.push({
        spec: { key: 'createChild', label: '新建子收藏夹', icon: 'folder-plus' },
        run: () => {
          createFolder('local', folder.id);
        },
      });
    }

    if (folder.canExportM3u8) {
      actions.push({
        spec: { key: 'exportM3u8', label: '导出播放列表 (.m3u8)', icon: 'downloads' },
        run: () => {
          emitFavorites({
            kind: 'favoritesAction',
            op: 'exportFolderM3u8',
            scope: 'local',
            folderId: folder.id,
          });
        },
      });
    }

    if (folder.canDelete) {
      actions.push({
        spec: {
          key: 'delete',
          label: '删除收藏夹',
          icon: 'trash',
          danger: true,
          ...(actions.length > 0 ? { group: 1 } : {}),
        },
        run: () => {
          overlay.openConfirm({
            title: '删除收藏夹',
            message: `删除“${folder.title}”和其中的所有收藏及子收藏夹？`,
            confirmLabel: '删除',
            danger: true,
            onConfirm: () => {
              emitFavorites({
                kind: 'favoritesAction',
                op: 'deleteLocalFolder',
                folderId: folder.id,
              });
            },
          });
        },
      });
    }

    if (actions.length === 0) return;
    overlay.openMenu({
      kind: 'popover',
      items: actions.map((a) => a.spec),
      anchor: anchor ?? [0, 0, 44, 44],
      onSelect: (index) => {
        actions[index]?.run();
      },
    });
  }

  function openCloudFolderActionMenu(
    folder: {
      readonly id: string;
      readonly title: string;
      readonly intro: string;
      readonly isPrivate: boolean;
      readonly capabilities: FavoritesCloudFolderCapabilities;
    },
    anchor?: AnchorBoxTuple,
  ): void {
    if (overlay === undefined || folder.id.trim().length === 0) return;
    const caps = folder.capabilities;
    const actions: Array<{ readonly spec: MenuItemSpec; readonly run: () => void }> = [];

    if (caps.canEditTitle) {
      actions.push({
        spec: { key: 'editTitle', label: '重命名', icon: 'edit' },
        run: () => {
          overlay.openInput({
            title: '重命名云端收藏夹',
            label: '收藏夹新名称',
            placeholder: '请输入新名称',
            initialValue: folder.title,
            maxLength: UI_INTENT_LIMITS.folderName,
            validate: requireNonEmpty('收藏夹名称不能为空'),
            onSubmit: (value) => {
              const title = clampUnicodeChars(value.trim(), UI_INTENT_LIMITS.folderName);
              if (title.length > 0) {
                emitFavorites({
                  kind: 'favoritesAction',
                  op: 'editCloudFolder',
                  folderId: folder.id,
                  title,
                });
              }
            },
          });
        },
      });
    }

    if (caps.canEditIntro) {
      actions.push({
        spec: { key: 'editIntro', label: '编辑简介', icon: 'edit' },
        run: () => {
          overlay.openInput({
            title: '编辑收藏夹简介',
            label: '收藏夹简介',
            placeholder: '请输入简介',
            initialValue: folder.intro,
            maxLength: UI_INTENT_LIMITS.folderIntro,
            onSubmit: (value) => {
              const intro = clampUnicodeChars(value.trim(), UI_INTENT_LIMITS.folderIntro);
              emitFavorites({
                kind: 'favoritesAction',
                op: 'editCloudFolder',
                folderId: folder.id,
                intro,
              });
            },
          });
        },
      });
    }

    if (caps.canTogglePrivacy) {
      const nextPrivate = !folder.isPrivate;
      const visLabel = nextPrivate ? '设为私密' : '设为公开';
      actions.push({
        spec: {
          key: 'togglePrivacy',
          label: visLabel,
          icon: nextPrivate ? 'lock' : 'unlock',
        },
        run: () => {
          overlay.openConfirm({
            title: visLabel,
            message: `将“${folder.title}”设为${nextPrivate ? '私密' : '公开'}收藏夹？`,
            confirmLabel: '确定',
            onConfirm: () => {
              emitFavorites({
                kind: 'favoritesAction',
                op: 'editCloudFolder',
                folderId: folder.id,
                isPrivate: nextPrivate,
              });
            },
          });
        },
      });
    }

    if (caps.canImportLocal) {
      actions.push({
        spec: { key: 'importLocal', label: '导入到本地', icon: 'folder-plus' },
        run: () => {
          overlay.openInput({
            title: '导入到本地收藏夹',
            label: '本地收藏夹名称',
            placeholder: '留空使用原收藏夹名称',
            initialValue: folder.title,
            maxLength: UI_INTENT_LIMITS.folderName,
            onSubmit: (value) => {
              const name = clampUnicodeChars(value.trim(), UI_INTENT_LIMITS.folderName);
              emitFavorites({
                kind: 'favoritesAction',
                op: 'importCloudFolder',
                folderId: folder.id,
                ...(name.length > 0 ? { name } : {}),
              });
            },
          });
        },
      });
    }

    if (caps.canExportM3u8) {
      actions.push({
        spec: { key: 'exportM3u8', label: '导出播放列表 (.m3u8)', icon: 'downloads' },
        run: () => {
          emitFavorites({
            kind: 'favoritesAction',
            op: 'exportFolderM3u8',
            scope: 'cloud',
            folderId: folder.id,
          });
        },
      });
    }

    if (caps.canRefresh) {
      actions.push({
        spec: { key: 'refresh', label: '刷新收藏夹', icon: 'refresh' },
        run: () => {
          refresh();
        },
      });
    }

    if (caps.canUnsubscribe) {
      actions.push({
        spec: {
          key: 'unsubscribe',
          label: '取消订阅',
          icon: 'unsubscribe',
          danger: true,
          ...(actions.length > 0 ? { group: 1 } : {}),
        },
        run: () => {
          overlay.openConfirm({
            title: '取消订阅',
            message: `取消订阅“${folder.title}”？`,
            confirmLabel: '取消订阅',
            danger: true,
            onConfirm: () => {
              emitFavorites({
                kind: 'favoritesAction',
                op: 'unsubscribeCloudFolder',
                folderId: folder.id,
              });
            },
          });
        },
      });
    }

    if (caps.canDelete) {
      actions.push({
        spec: {
          key: 'delete',
          label: '删除收藏夹',
          icon: 'trash',
          danger: true,
          ...(actions.length > 0 && !caps.canUnsubscribe ? { group: 1 } : {}),
        },
        run: () => {
          overlay.openConfirm({
            title: '删除云端收藏夹',
            message: `删除 B 站收藏夹“${folder.title}”和其中的所有收藏？`,
            confirmLabel: '删除',
            danger: true,
            onConfirm: () => {
              emitFavorites({
                kind: 'favoritesAction',
                op: 'deleteCloudFolder',
                folderId: folder.id,
              });
            },
          });
        },
      });
    }

    if (actions.length === 0) return;
    overlay.openMenu({
      kind: 'cloud',
      items: actions.map((a) => a.spec),
      anchor: anchor ?? [0, 0, 44, 44],
      onSelect: (index) => {
        actions[index]?.run();
      },
    });
  }

  function openFolderMenu(
    scope: FavoritesFolderScope,
    folderId: string,
    anchor?: AnchorBoxTuple,
  ): void {
    const trimmed = folderId.trim();
    if (trimmed.length === 0 || overlay === undefined) return;
    if (scope === 'local') {
      const folder = untrack(rawLocalSig)?.folders.find((f) => f.id === trimmed);
      if (folder !== undefined) {
        openLocalFolderActionMenu(folder, anchor);
      }
      return;
    }
    const folder = untrack(rawCloudSig)?.folders.find((f) => f.id === trimmed);
    if (folder !== undefined) {
      openCloudFolderActionMenu(folder, anchor);
    }
  }

  function openDetailMenu(
    scopeOrAnchor?: FavoritesFolderScope | AnchorBoxTuple,
    maybeAnchor?: AnchorBoxTuple,
  ): void {
    if (overlay === undefined) return;
    const explicitScope: FavoritesFolderScope | undefined =
      typeof scopeOrAnchor === 'string' ? scopeOrAnchor : undefined;
    const resolvedAnchor: AnchorBoxTuple | undefined =
      typeof scopeOrAnchor === 'string' ? maybeAnchor : scopeOrAnchor;
    const scope: FavoritesFolderScope =
      explicitScope ?? (untrack(modeSig) === 'cloud' ? 'cloud' : 'local');

    if (scope === 'local') {
      const raw = untrack(rawLocalSig);
      if (raw === null) return;
      const active = raw.folders.find((f) => f.id === raw.activeFolderId);
      const folderId = active?.id ?? raw.activeFolderId;
      if (folderId.trim().length === 0) return;
      openLocalFolderActionMenu(
        {
          id: folderId,
          title: active?.title ?? (folderPath(raw) || '默认收藏夹'),
          canRename: active?.canRename === true,
          canDelete: active?.canDelete === true,
          canCreateChild: active?.canCreateChild === true || raw.canCreateChild,
          canExportM3u8: active?.canExportM3u8 === true || raw.canExportM3u8,
        },
        resolvedAnchor,
      );
      return;
    }

    const raw = untrack(rawCloudSig);
    if (raw === null) return;
    const active = raw.folders.find((f) => f.id === raw.activeFolderId);
    const folderId = active?.id ?? raw.activeFolderId;
    if (folderId.trim().length === 0) return;
    openCloudFolderActionMenu(
      {
        id: folderId,
        title: raw.detailTitle || active?.title || '',
        intro: raw.detailIntro || active?.intro || '',
        isPrivate: raw.detailPrivate,
        capabilities: raw.detailCapabilities,
      },
      resolvedAnchor,
    );
  }

  function openFolderSelectMenu(anchor?: AnchorBoxTuple): void {
    if (overlay === undefined) return;
    const isCloud = untrack(modeSig) === 'cloud';
    if (isCloud) {
      const raw = untrack(rawCloudSig);
      const grouped = untrack(cloudFolderCards);
      if (raw === null || grouped.length === 0) return;
      const activeIdx = grouped.findIndex((f) => f.active || f.id === raw.activeFolderId);
      overlay.openMenu({
        kind: 'select',
        items: grouped.map((f) => ({
          key: f.id,
          label: f.title,
          selected: f.active || f.id === raw.activeFolderId,
        })),
        anchor: anchor ?? [0, 0, 144, 36],
        initialFocusIndex: activeIdx >= 0 ? activeIdx : null,
        onSelect: (idx) => {
          const target = grouped[idx];
          if (target !== undefined) {
            selectFolder('cloud', target.id, true);
          }
        },
      });
      return;
    }

    const raw = untrack(rawLocalSig);
    if (raw === null || raw.folders.length === 0) return;
    const activeIdx = raw.folders.findIndex((f) => f.active || f.id === raw.activeFolderId);
    overlay.openMenu({
      kind: 'select',
      items: raw.folders.map((f) => ({
        key: f.id,
        label: f.title,
        selected: f.active || f.id === raw.activeFolderId,
      })),
      anchor: anchor ?? [0, 0, 144, 36],
      initialFocusIndex: activeIdx >= 0 ? activeIdx : null,
      onSelect: (idx) => {
        const target = raw.folders[idx];
        if (target !== undefined) {
          selectFolder('local', target.id, true);
        }
      },
    });
  }

  function openSortMenu(anchor?: AnchorBoxTuple): void {
    if (overlay === undefined) return;
    if (untrack(modeSig) === 'cloud') {
      const current = untrack(cloudOrder);
      const activeIdx = CLOUD_ORDER_OPTIONS.findIndex((o) => o.id === current);
      overlay.openMenu({
        kind: 'select',
        items: CLOUD_ORDER_OPTIONS.map((o) => ({
          key: o.id,
          label: o.label,
          selected: o.id === current,
        })),
        anchor: anchor ?? [0, 0, 120, 36],
        initialFocusIndex: activeIdx >= 0 ? activeIdx : null,
        onSelect: (idx) => {
          const chosen = CLOUD_ORDER_OPTIONS[idx];
          if (chosen !== undefined) {
            setCloudOrder(chosen.id);
          }
        },
      });
      return;
    }

    const current = untrack(localSortIdSig);
    const activeIdx = LOCAL_SORT_OPTIONS.findIndex((o) => o.id === current);
    overlay.openMenu({
      kind: 'select',
      items: LOCAL_SORT_OPTIONS.map((o) => ({
        key: o.id,
        label: o.label,
        selected: o.id === current,
      })),
      anchor: anchor ?? [0, 0, 120, 36],
      initialFocusIndex: activeIdx >= 0 ? activeIdx : null,
      onSelect: (idx) => {
        const chosen = LOCAL_SORT_OPTIONS[idx];
        if (chosen !== undefined) {
          setLocalSort(chosen.id);
        }
      },
    });
  }

  function setLocalQuery(query: string): void {
    const bounded = clampUnicodeChars(query, UI_INTENT_LIMITS.localQuery);
    if (bounded === untrack(localQuerySig)) {
      return;
    }
    localQuerySig(bounded);
  }

  function setLocalSort(sort: LocalSortId): void {
    const normalized = normalizeLocalSortId(sort);
    if (normalized === untrack(localSortIdSig)) {
      return;
    }
    localSortIdSig(normalized);
  }

  function promptLocalQuery(): void {
    if (overlay === undefined) return;
    overlay.openInput({
      title: '筛选当前收藏夹',
      label: '输入标题或 UP 主关键词',
      placeholder: '搜收藏夹…',
      initialValue: untrack(localQuerySig),
      confirmLabel: '筛选',
      maxLength: UI_INTENT_LIMITS.localQuery,
      onSubmit: (value) => {
        setLocalQuery(value);
      },
    });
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
    if (overlay === undefined) return;
    overlay.openInput({
      title: '搜索收藏夹内视频',
      label: '输入搜索关键词',
      placeholder: '搜收藏夹…',
      initialValue: untrack(cloudKeyword),
      confirmLabel: '搜索',
      maxLength: UI_INTENT_LIMITS.cloudKeyword,
      onSubmit: (value) => {
        setCloudKeyword(value);
      },
    });
  }

  function createFolder(
    scope: FavoritesFolderScope,
    parentIdOrAnchor?: string | AnchorBoxTuple,
    maybeAnchor?: AnchorBoxTuple,
  ): void {
    if (overlay === undefined) return;
    const parentId = typeof parentIdOrAnchor === 'string' ? parentIdOrAnchor.trim() : undefined;
    const anchor: AnchorBoxTuple | undefined =
      parentIdOrAnchor !== undefined && typeof parentIdOrAnchor !== 'string'
        ? parentIdOrAnchor
        : maybeAnchor;

    if (scope === 'local') {
      const hasParent = parentId !== undefined && parentId.length > 0;
      overlay.openInput({
        title: hasParent ? '新建子收藏夹' : '新建收藏夹',
        label: hasParent ? '子收藏夹名称' : '收藏夹名称',
        placeholder: '请输入收藏夹名称',
        confirmLabel: '创建',
        maxLength: UI_INTENT_LIMITS.folderName,
        validate: requireNonEmpty('收藏夹名称不能为空'),
        onSubmit: (value) => {
          const name = clampUnicodeChars(value.trim(), UI_INTENT_LIMITS.folderName);
          if (name.length > 0) {
            emitFavorites({
              kind: 'favoritesAction',
              op: 'createLocalFolder',
              ...(hasParent ? { parentId } : {}),
              name,
            });
          }
        },
      });
      return;
    }

    const promptCloudCreate = (isPrivate: boolean): void => {
      overlay.openInput({
        title: isPrivate ? '新建私密收藏夹' : '新建公开收藏夹',
        label: isPrivate ? '私密收藏夹名称' : '公开收藏夹名称',
        placeholder: '请输入收藏夹名称',
        confirmLabel: '创建',
        maxLength: UI_INTENT_LIMITS.folderName,
        validate: requireNonEmpty('收藏夹名称不能为空'),
        onSubmit: (value) => {
          const title = clampUnicodeChars(value.trim(), UI_INTENT_LIMITS.folderName);
          if (title.length > 0) {
            emitFavorites({
              kind: 'favoritesAction',
              op: 'createCloudFolder',
              title,
              isPrivate,
            });
          }
        },
      });
    };

    if (anchor !== undefined) {
      overlay.openMenu({
        kind: 'cloud',
        items: [
          { key: 'public', label: '新建公开收藏夹', icon: 'unlock' },
          { key: 'private', label: '新建私密收藏夹', icon: 'lock' },
        ],
        anchor,
        onSelect: (index) => {
          promptCloudCreate(index === 1);
        },
      });
    } else {
      promptCloudCreate(false);
    }
  }

  function organizeTransfer(copy: boolean, targetFolderId: string, _ids?: readonly string[]): void {
    const trimmed = targetFolderId.trim();
    if (trimmed.length === 0 || untrack(pendingSig)) return;
    emitFavorites({
      kind: 'favoritesAction',
      op: 'organizeTransfer',
      targetFolderId: trimmed,
      mode: copy ? 'copy' : 'move',
    });
  }

  function activeLocalQueueIds(): readonly string[] | undefined {
    if (untrack(modeSig) !== 'local') return undefined;
    const isFilteredOrSorted =
      untrack(localQuerySig).trim().length > 0 || untrack(localSortIdSig) !== 'added';
    if (!isFilteredOrSorted) return undefined;
    const l = untrack(local);
    if (l === null) return undefined;
    return l.videos
      .filter((v) => !v.unavailable && v.canOpen && v.id.trim().length > 0)
      .map((v) => v.id);
  }

  function playAll(): void {
    if (untrack(pendingSig) || !untrack(hasPlayableVideos)) {
      return;
    }
    const ids = activeLocalQueueIds();
    emitFavorites({
      kind: 'favoritesAction',
      op: 'playAll',
      ...(ids !== undefined && ids.length > 0 ? { ids } : {}),
    });
  }

  function enqueueAll(): void {
    if (untrack(pendingSig) || !untrack(hasPlayableVideos)) {
      return;
    }
    const ids = activeLocalQueueIds();
    emitFavorites({
      kind: 'favoritesAction',
      op: 'enqueueAll',
      ...(ids !== undefined && ids.length > 0 ? { ids } : {}),
    });
  }

  function findActiveVideoById(id: string): FavoritesVideoItem | undefined {
    const trimmed = id.trim();
    if (trimmed.length === 0) return undefined;
    const curMode = untrack(modeSig);
    const list =
      curMode === 'cloud'
        ? untrack(cloud)?.videos
        : curMode === 'local'
          ? untrack(local)?.videos
          : undefined;
    return list?.find((item) => item.id === trimmed);
  }

  function openVideo(id: string): void {
    const video = findActiveVideoById(id);
    if (video === undefined || video.unavailable || !video.canOpen) {
      return;
    }
    emitFavorites({ kind: 'favoritesAction', op: 'openVideo', id: video.id });
  }

  function emitRemoveVideo(id: string): void {
    emitFavorites({
      kind: 'favoritesAction',
      op: 'removeVideo',
      id,
    });
  }

  function removeVideo(id: string): void {
    if (untrack(pendingSig)) return;
    const video = findActiveVideoById(id);
    if (video === undefined || !video.canRemove) {
      return;
    }
    const source = untrack(modeSig) === 'cloud' ? 'cloud' : 'local';
    confirmLibraryVideoRemove(overlay, source, 'folder', () => {
      emitRemoveVideo(video.id);
    });
  }

  function openVideoAuthor(mid: string): void {
    const trimmed = mid.trim();
    if (trimmed.length === 0) return;
    emitFavorites({ kind: 'favoritesAction', op: 'openVideoAuthor', mid: trimmed });
  }

  function openVideoMenu(id: string, anchor?: AnchorBoxTuple): void {
    const video = findActiveVideoById(id);
    if (video === undefined || !video.hasMenu) {
      return;
    }
    const source = untrack(modeSig) === 'cloud' ? 'cloud' : 'local';
    openLibraryCardMenu({
      overlay,
      item: video,
      source,
      remove: 'folder',
      queueVisible: untrack(queueVisible),
      anchor,
      onQueueNext: () => {
        emitFavorites({ kind: 'favoritesAction', op: 'queueNext', id: video.id });
      },
      onEnqueue: () => {
        emitFavorites({ kind: 'favoritesAction', op: 'enqueue', id: video.id });
      },
      onAddWatchLater: () => {
        emitFavorites({ kind: 'favoritesAction', op: 'addWatchLater', id: video.id });
      },
      onOpenAuthor: () => {
        openVideoAuthor(video.authorId);
      },
      onBlockAuthor: () => {
        emitFavorites({ kind: 'favoritesAction', op: 'blockAuthor', id: video.id });
      },
      onOrganize: (mode) => {
        emitFavorites({ kind: 'favoritesAction', op: 'organizeVideo', id: video.id, mode });
      },
      onRemove: () => {
        emitRemoveVideo(video.id);
      },
    });
  }

  function pickerToggle(id: string, anchor?: AnchorBoxTuple): void {
    const curPicker = untrack(picker);
    if (curPicker === null || curPicker.pending || untrack(pendingSig)) {
      return;
    }
    const trimmed = id.trim();
    if (trimmed.length === 0) return;
    const row = curPicker.rows.find((r) => r.id === trimmed);
    if (row === undefined || row.disabled) {
      return;
    }

    if (curPicker.organize) {
      if (curPicker.kind === 'copy') {
        organizeTransfer(true, row.id);
        return;
      }
      if (curPicker.kind === 'move') {
        if (overlay !== undefined) {
          overlay.openConfirm({
            title: '移动至收藏夹',
            message: `将视频移动到“${row.title}”？`,
            confirmLabel: '移动',
            onConfirm: () => organizeTransfer(false, row.id),
          });
        } else {
          organizeTransfer(false, row.id);
        }
        return;
      }
      // kind === 'transfer'
      if (overlay !== undefined) {
        overlay.openMenu({
          kind: 'popover',
          items: [
            { key: 'copy', label: '复制到此', icon: 'copy' },
            { key: 'move', label: '移到此处', icon: 'move' },
          ],
          anchor: anchor ?? [0, 0, 144, 44],
          onSelect: (idx) => {
            if (idx === 0) {
              organizeTransfer(true, row.id);
            } else if (idx === 1) {
              overlay.openConfirm({
                title: '移动至收藏夹',
                message: `将视频移动到“${row.title}”？`,
                confirmLabel: '移动',
                onConfirm: () => organizeTransfer(false, row.id),
              });
            }
          },
        });
      }
      return;
    }

    const next = new Map(untrack(optimisticPickerChecksSig));
    next.set(row.id, !row.checked);
    optimisticPickerChecksSig(next);
    emitFavorites({
      kind: 'favoritesAction',
      op: 'pickerToggle',
      id: row.id,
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

  function openSeasonMenu(
    seasonId: string,
    currentStatus: number,
    title: string,
    anchor?: AnchorBoxTuple,
  ): void {
    const trimmedId = seasonId.trim();
    if (trimmedId.length === 0 || overlay === undefined) return;
    const followType = untrack(rawPgcSig)?.followType ?? 1;
    const unfollowLabel = followType === 2 ? '取消追剧' : '取消追番';
    const marks: readonly { readonly status: 1 | 2 | 3; readonly label: string }[] = [
      { status: 1, label: '标记为想看' },
      { status: 2, label: '标记为在看' },
      { status: 3, label: '标记为看过' },
    ];
    const items: MenuItemSpec[] = [
      ...marks.map((mark) => ({
        key: `status-${mark.status}`,
        label: mark.label,
        selected: currentStatus === mark.status,
        icon: (currentStatus === mark.status ? 'check' : 'space') as MenuItemSpec['icon'],
      })),
      {
        key: 'unfollow',
        label: unfollowLabel,
        icon: 'unfollow',
        danger: true,
        group: 1,
      },
    ];
    overlay.openMenu({
      kind: 'follow',
      items,
      anchor: anchor ?? [0, 0, 40, 40],
      onSelect: (index) => {
        if (index >= 0 && index < marks.length) {
          emitFavorites({
            kind: 'favoritesAction',
            op: 'setPgcFollowStatus',
            seasonId: trimmedId,
            status: marks[index]!.status,
          });
          return;
        }
        if (index === marks.length) {
          overlay.openConfirm({
            title: unfollowLabel,
            message: `不再追看“${title}”？`,
            confirmLabel: unfollowLabel,
            danger: true,
            onConfirm: () => {
              emitFavorites({
                kind: 'favoritesAction',
                op: 'unfollowSeason',
                seasonId: trimmedId,
              });
            },
          });
        }
      },
    });
  }

  function openEpisode(index: number): void {
    const curTimeline = untrack(rawTimelineSig);
    const item = curTimeline?.items.find((entry) => entry.index === index);
    if (item === undefined) return;
    emitFavorites({ kind: 'favoritesAction', op: 'openEpisode', index: item.index });
  }

  function triggerPgcNoticeAction(): void {
    const notice = untrack(pgc)?.notice;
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
    sync(initial, initialFailure);
  }

  return {
    mode,
    organize,
    authRequired,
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
    reset,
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
    organizeTransfer,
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
