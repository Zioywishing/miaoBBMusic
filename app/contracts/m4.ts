/**
 * Shared read-only projection contracts for M4 pure TS Signals pages:
 * `Favorites` (local/cloud/picker/pgc-follow/pgc-timeline), `History` (local/cloud),
 * and `WatchLater`.
 *
 * Security & architecture invariants:
 * - Zero raw proxy URLs, filesystem paths, cookies, tokens, headers, or credentials.
 * - Zero Rust-formatted Chinese UI copy, sorting, date bucketing, window slicing, or menu assembly.
 * - All covers/posters pass through `MediaImageStore` as opaque `"m:N"` keys.
 * - All 64-bit entity IDs are serialized as strings and required for mutating intents.
 */

export interface M4PageFrame {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly top: number;
  readonly bottom: number;
}

export type LibraryBusinessKind = 'archive' | 'pgc' | 'live' | 'article';

export interface LibraryVideoItemProjection {
  readonly index: number;
  readonly id: string;
  readonly mediaKey: string;
  readonly coverAsset: string;
  readonly title: string;
  readonly author: string;
  readonly authorId: string;
  readonly canOpenAuthor: boolean;
  readonly durationMs: number;
  readonly positionMs: number;
  readonly playCount: number;
  readonly watchedAtMs: number;
  readonly order: number;
  readonly business: LibraryBusinessKind;
  readonly badge: string;
  readonly showTitle: string;
  readonly watched: boolean;
  readonly unavailable: boolean;
  readonly liveOnline: boolean;
  readonly canOpen: boolean;
  readonly hasMenu: boolean;
  readonly canRemove: boolean;
}

// ---------------------------------------------------------------------------
// 1. Favorites (local / cloud / picker / pgc / timeline)
// ---------------------------------------------------------------------------

export type FavoritesMode = 'local' | 'cloud' | 'picker' | 'pgc' | 'timeline';
export type FavoritesPickerKind = 'pick' | 'move' | 'copy' | 'transfer';
export type FavoritesCloudOrderId = 'mtime' | 'view' | 'pubtime';

export interface FavoritesLocalFolderItemProjection {
  readonly id: string;
  readonly title: string;
  readonly mediaCount: number;
  readonly coverAsset: string;
  readonly active: boolean;
  readonly isPrivate: boolean;
  readonly canRename: boolean;
  readonly canDelete: boolean;
  readonly canCreateChild: boolean;
  readonly canExportM3u8: boolean;
  readonly canExportJson: boolean;
}

export interface FavoritesCloudFolderCapabilities {
  readonly canEditTitle: boolean;
  readonly canEditIntro: boolean;
  readonly canTogglePrivacy: boolean;
  readonly canDelete: boolean;
  readonly canUnsubscribe: boolean;
  readonly canImportLocal: boolean;
  readonly canExportM3u8: boolean;
  readonly canRefresh: boolean;
}

export interface FavoritesCloudFolderItemProjection {
  readonly id: string;
  readonly title: string;
  readonly intro: string;
  readonly ownerName: string;
  readonly mediaCount: number;
  readonly coverAsset: string;
  readonly active: boolean;
  readonly isPrivate: boolean;
  readonly subscribed: boolean;
  readonly capabilities: FavoritesCloudFolderCapabilities;
}

export interface FavoritesChildFolderChip {
  readonly id: string;
  readonly name: string;
}

export interface FavoritesLocalProjection {
  readonly folders: readonly FavoritesLocalFolderItemProjection[];
  readonly activeFolderId: string;
  readonly hasFolderParam: boolean;
  readonly selectedPath: string;
  readonly canCreate: boolean;
  readonly canCreateChild: boolean;
  readonly canExportJson: boolean;
  readonly canExportM3u8: boolean;
  readonly childFolders: readonly FavoritesChildFolderChip[];
  readonly videos: readonly LibraryVideoItemProjection[];
  readonly loading: boolean;
  readonly folderLoading: boolean;
}

export interface FavoritesCloudProjection {
  readonly external: boolean;
  readonly folders: readonly FavoritesCloudFolderItemProjection[];
  readonly createdCount: number;
  readonly subscribedCount: number;
  readonly activeFolderId: string;
  readonly hasFolderParam: boolean;
  readonly detailTitle: string;
  readonly detailOwnerName: string;
  readonly detailSubscribed: boolean;
  readonly detailIntro: string;
  readonly detailPrivate: boolean;
  readonly mediaCount: number;
  readonly canCreate: boolean;
  readonly detailCapabilities: FavoritesCloudFolderCapabilities;
  readonly keyword: string;
  readonly activeOrder: FavoritesCloudOrderId;
  readonly videos: readonly LibraryVideoItemProjection[];
  readonly resourcesError: boolean;
  readonly loading: boolean;
  readonly hasMore: boolean;
}

export interface FavoritesPickerRowProjection {
  readonly index: number;
  readonly id: string;
  readonly title: string;
  readonly mediaCount: number;
  readonly checked: boolean;
  readonly isPrivate: boolean;
  readonly disabled: boolean;
}

export interface FavoritesPickerProjection {
  readonly cloud: boolean;
  readonly kind: FavoritesPickerKind;
  readonly organize: boolean;
  readonly sourceTitle: string;
  readonly canSubmit: boolean;
  readonly canCancel: boolean;
  readonly canCreate: boolean;
  readonly error: boolean;
  readonly loading: boolean;
  readonly pending: boolean;
  readonly rows: readonly FavoritesPickerRowProjection[];
}

export interface FavoritesPgcSeasonItem {
  readonly index: number;
  readonly seasonId: string;
  readonly mediaKey: string;
  readonly title: string;
  readonly coverAsset: string;
  readonly seasonTypeName: string;
  readonly indexShow: string;
  readonly rawProgress: string;
  readonly followStatus: number;
}

export interface FavoritesPgcProjection {
  readonly authRequired: boolean;
  readonly followType: 1 | 2;
  readonly followStatus: 0 | 1 | 2 | 3;
  readonly total: number;
  readonly loading: boolean;
  readonly hasMore: boolean;
  readonly items: readonly FavoritesPgcSeasonItem[];
}

export interface FavoritesTimelineDayProjection {
  readonly date: string;
  readonly dayOfWeek: number;
  readonly isToday: boolean;
  readonly episodeCount: number;
}

export interface FavoritesTimelineEpisodeItem {
  readonly index: number;
  readonly mediaKey: string;
  readonly title: string;
  readonly coverAsset: string;
  readonly pubTime: string;
  readonly stateText: string;
  readonly published: boolean;
  readonly followsText: string;
}

export interface FavoritesTimelineProjection {
  readonly timelineType: 1 | 4;
  readonly selectedDate: string;
  readonly days: readonly FavoritesTimelineDayProjection[];
  readonly loading: boolean;
  readonly items: readonly FavoritesTimelineEpisodeItem[];
}

export interface FavoritesProjection {
  readonly mode: FavoritesMode;
  readonly organize: boolean;
  readonly authRequired: boolean;
  readonly loading: boolean;
  readonly pending: boolean;
  readonly coarse: boolean;
  readonly initialScrollY: number;
  readonly local: FavoritesLocalProjection | null;
  readonly cloud: FavoritesCloudProjection | null;
  readonly picker: FavoritesPickerProjection | null;
  readonly pgc: FavoritesPgcProjection | null;
  readonly timeline: FavoritesTimelineProjection | null;
}

// ---------------------------------------------------------------------------
// 2. History (local / cloud)
// ---------------------------------------------------------------------------

export type HistoryBusinessId = 'all' | 'archive' | 'pgc' | 'live';

export interface HistoryProjection {
  readonly cloud: boolean;
  readonly authRequired: boolean;
  readonly loading: boolean;
  readonly pending: boolean;
  readonly hasMore: boolean;
  readonly query: string;
  readonly activeBusiness: HistoryBusinessId;
  readonly totalRecords: number;
  readonly paused: boolean;
  readonly shadowError: boolean;
  readonly hasPausedState: boolean;
  readonly items: readonly LibraryVideoItemProjection[];
  readonly coarse: boolean;
  readonly initialScrollY: number;
}

// ---------------------------------------------------------------------------
// 3. WatchLater
// ---------------------------------------------------------------------------

export interface WatchLaterProjection {
  readonly authRequired: boolean;
  readonly loading: boolean;
  readonly pending: boolean;
  readonly filterPending: boolean;
  readonly totalCount: number;
  readonly watchedCount: number;
  readonly items: readonly LibraryVideoItemProjection[];
  readonly coarse: boolean;
  readonly initialScrollY: number;
}
