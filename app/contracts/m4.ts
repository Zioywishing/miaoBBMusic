/**
 * Shared read-only projection contracts for M4 pure TS Signals pages:
 * `Favorites` (local/cloud/picker/pgc-follow/pgc-timeline), `History` (local/cloud),
 * and `WatchLater`.
 *
 * Security invariant (`tests/test_vm_contract.py`):
 * - Never expose raw proxy URLs, filesystem paths, cookies, tokens, headers,
 *   or arbitrary host action payloads.
 * - All covers/posters pass through `MediaImageStore` as opaque `"m:N"` keys.
 * - All 64-bit entity IDs are serialized as strings or resolved on the Rust host by index.
 */

export interface M4PageFrame {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly top: number;
  readonly bottom: number;
}

export interface LibraryTopTabProjection {
  readonly id: 'local' | 'cloud' | 'later' | 'pgc';
  readonly label: string;
  readonly active: boolean;
}

export interface LibraryVideoItemProjection {
  readonly index: number;
  readonly id: string;
  readonly mediaKey: string;
  readonly coverAsset: string;
  readonly title: string;
  readonly author: string;
  readonly authorId: string;
  readonly canOpenAuthor: boolean;
  readonly durationText: string;
  readonly playCountText: string;
  readonly statusText: string;
  readonly timeText: string;
  readonly progress: number | null;
  readonly watched: boolean;
  readonly unavailable: boolean;
  readonly isLive: boolean;
  readonly liveOnline: boolean;
  readonly isArticle: boolean;
  readonly canOpen: boolean;
  readonly hasMenu: boolean;
  readonly canRemove: boolean;
  readonly dateBucket: 0 | 1 | 2 | 3;
}

export interface LibraryGateProjection {
  readonly icon: 'cloud' | 'film' | 'favorites' | 'history' | 'later';
  readonly title: string;
  readonly hint: string;
  readonly buttonLabel: string;
}

export interface LibraryOptionProjection {
  readonly id: string;
  readonly label: string;
  readonly active: boolean;
}

// ---------------------------------------------------------------------------
// 1. Favorites (local / cloud / picker / pgc / timeline)
// ---------------------------------------------------------------------------

export type FavoritesMode = 'local' | 'cloud' | 'picker' | 'pgc' | 'timeline';
export type FavoritesPickerKind = 'pick' | 'move' | 'copy' | 'transfer';

export interface FavoritesFolderItemProjection {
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

export interface FavoritesChildFolderChip {
  readonly id: string;
  readonly name: string;
}

export interface FavoritesLocalProjection {
  readonly folders: readonly FavoritesFolderItemProjection[];
  readonly activeFolderId: string;
  readonly hasFolderParam: boolean;
  readonly selectedPath: string;
  readonly canCreate: boolean;
  readonly canCreateChild: boolean;
  readonly hasDetailMenu: boolean;
  readonly query: string;
  readonly sortId: 'added' | 'title' | 'author' | 'duration';
  readonly sortLabel: string;
  readonly sortChoices: readonly LibraryOptionProjection[];
  readonly childFolders: readonly FavoritesChildFolderChip[];
  readonly videos: readonly LibraryVideoItemProjection[];
  readonly loading: boolean;
  readonly folderLoading: boolean;
  readonly emptyText: string;
  readonly canClearQuery: boolean;
}

export interface FavoritesCloudProjection {
  readonly external: boolean;
  readonly folders: readonly FavoritesFolderItemProjection[];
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
  readonly orders: readonly LibraryOptionProjection[];
  readonly videos: readonly LibraryVideoItemProjection[];
  readonly resourcesError: boolean;
  readonly loading: boolean;
  readonly hasMore: boolean;
  readonly emptyText: string;
  readonly footerText: string;
}

export interface FavoritesPickerRowProjection {
  readonly index: number;
  readonly id: string;
  readonly title: string;
  readonly countText: string;
  readonly checked: boolean;
  readonly isPrivate: boolean;
  readonly disabled: boolean;
}

export interface FavoritesPickerProjection {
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
  readonly rows: readonly FavoritesPickerRowProjection[];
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

export interface FavoritesPgcSeasonItem {
  readonly index: number;
  readonly seasonId: string;
  readonly mediaKey: string;
  readonly title: string;
  readonly coverAsset: string;
  readonly metaText: string;
  readonly progressText: string;
  readonly watched: boolean;
  readonly followStatus: number;
}

export interface FavoritesPgcNotice {
  readonly title: string;
  readonly hint: string;
  readonly buttonLabel: string;
  readonly actionKind: 'login' | 'search' | 'resetStatus';
  readonly followType?: number | undefined;
}

export interface FavoritesPgcProjection {
  readonly kindTabs: readonly FavoritesPgcTabOption[];
  readonly statusTabs: readonly FavoritesPgcTabOption[];
  readonly countText: string;
  readonly loading: boolean;
  readonly hasMore: boolean;
  readonly notice: FavoritesPgcNotice | null;
  readonly items: readonly FavoritesPgcSeasonItem[];
  readonly footerText: string;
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
  readonly kindTabs: readonly FavoritesPgcTabOption[];
  readonly typeTabs: readonly FavoritesPgcTabOption[];
  readonly dayTabs: readonly FavoritesPgcTabOption[];
  readonly countText: string;
  readonly loading: boolean;
  readonly emptyText: string;
  readonly items: readonly FavoritesTimelineEpisodeItem[];
}

export interface FavoritesProjection {
  readonly mode: FavoritesMode;
  readonly organize: boolean;
  readonly topTabs: readonly LibraryTopTabProjection[];
  readonly gate: LibraryGateProjection | null;
  readonly queueVisible: boolean;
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
  readonly gate: LibraryGateProjection | null;
  readonly topTabs: readonly {
    readonly id: 'local' | 'cloud';
    readonly label: string;
    readonly active: boolean;
  }[];
  readonly loading: boolean;
  readonly pending: boolean;
  readonly hasMore: boolean;
  readonly query: string;
  readonly searching: boolean;
  readonly showSearch: boolean;
  readonly placeholder: string;
  readonly countText: string;
  readonly canClearLocal: boolean;
  readonly activeBusiness: HistoryBusinessId;
  readonly businessFilters: readonly {
    readonly id: HistoryBusinessId;
    readonly label: string;
    readonly active: boolean;
  }[];
  readonly hasCloudMenu: boolean;
  readonly paused: boolean;
  readonly pausedLabel: string;
  readonly resumeLabel: string;
  readonly searchBannerText: string;
  readonly resetLabel: string | null;
  readonly emptyText: string;
  readonly footerText: string;
  readonly groupLabels: readonly [string, string, string, string];
  readonly items: readonly LibraryVideoItemProjection[];
  readonly coarse: boolean;
  readonly initialScrollY: number;
}

// ---------------------------------------------------------------------------
// 3. WatchLater
// ---------------------------------------------------------------------------

export interface WatchLaterProjection {
  readonly gate: LibraryGateProjection | null;
  readonly topTabs: readonly LibraryTopTabProjection[];
  readonly loading: boolean;
  readonly pending: boolean;
  readonly filterPending: boolean;
  readonly allLabel: string;
  readonly unfinishedLabel: string;
  readonly totalCount: number;
  readonly watchedCount: number;
  readonly queueVisible: boolean;
  readonly showQueue: boolean;
  readonly hasCleanMenu: boolean;
  readonly emptyText: string;
  readonly hintText: string;
  readonly resetLabel: string | null;
  readonly items: readonly LibraryVideoItemProjection[];
  readonly coarse: boolean;
  readonly initialScrollY: number;
}
