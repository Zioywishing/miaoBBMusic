import type { sheetKind } from '../router/routes';
import type { WindowChromeConfig, WindowSafeInsets } from './window';

// A retained page grants one native resource lease. The owner selects the
// stacking order, one backdrop and the only interactive layer.
export interface SheetResource {
  id: string;
  widget: NonNullable<ReturnType<typeof sheetKind>>;
  own: boolean;
  phase: 'parent' | 'current' | 'enter' | 'leave';
  spaceData?: import('./space').SpaceProjection | null | undefined;
  imageViewerData?: import('./imageViewer').ImageViewerProjection | null | undefined;
}

export type LoginInput = {
  type: 'login';
  status: string;
  sessionExpired: boolean;
  authenticated: boolean;
  hasQr: boolean;
  pending: boolean;
  loading: boolean;
};

export type FolderFilter = {
  query: string;
  sort: string;
  term: string;
  columns: string[];
  descending: boolean;
  choices: { id: string; label: string; active: boolean }[];
};

export type Box = readonly [x: number, y: number, width: number, height: number];

export type Group =
  | { type: 'controls'; keys: string[] }
  | { type: 'appearance' | 'shortcuts' | 'diagnostics' | 'blocklist' | 'hub' };

export interface PageInput {
  room?: import('./chat').RoomView;
  folderFilter?: FolderFilter | undefined;
  forceDark?: boolean;
  w: number;
  h: number;
  dpr: number;
  top: number;
  /**
   * Composite bottom clearance (chrome + safe inset). Distinct from raw `safeInsets.bottom`,
   * which holds only the system safe-area bottom inset.
   */
  bottom: number;
  mini: number;
  safeLeft?: number;
  safeRight?: number;
  /** Raw window system safe-area insets (unfolded from navigation bar / mini-player chrome). */
  safeInsets?: WindowSafeInsets | undefined;
  /** Unified window chrome material configuration (`glassMode`, `gpu`). */
  chrome?: WindowChromeConfig | null | undefined;
  /** Whether the host window is currently in Picture-in-Picture mode. */
  pip?: boolean | undefined;
  preferenceValues?: Readonly<Record<string, unknown>> | undefined;
  inbox?:
    | { counts: Readonly<import('../services/reads').Counts> | null; unsupported: boolean }
    | undefined;
  searchOpen?: boolean | undefined;
  route: string;
  snapshot?: Snapshot;
  params: Record<string, unknown> | null;
  settings: {
    themeMode?: string;
    followSystem?: boolean;
    imeHeight?: number;
    lastImeHeight?: number;
  } | null;
  systemDark: boolean;
  fullscreen: boolean;
  fullscreenTransitioning?: boolean | undefined;
  reduced: boolean;
  loading: boolean;
  coarse?: boolean;
  loadFailure?: import('./loadFailure').LoadFailure | null | undefined;
}

export type CatalogFacts = {
  mbx: boolean;
  preview: boolean;
  replacing: boolean;
  deferred: boolean;
  attached: boolean;
  busy: boolean;
  scanning: boolean;
  empty: boolean;
  failed: boolean;
};

export interface TileMenuFactsProjection {
  readonly videoId: string;
  readonly aid?: number | null | undefined;
  readonly inWatchLater?: boolean | null | undefined;
  readonly isAuthorBlocked?: boolean | null | undefined;
  readonly cachedPresent?: boolean | null | undefined;
  readonly cachedBlocked?: boolean | null | undefined;
  readonly laterFailed?: boolean | undefined;
  readonly blockFailed?: boolean | undefined;
}

export interface Snapshot {
  tileMenuFacts?: TileMenuFactsProjection | null | undefined;
  me?: import('./me').MeProjection | null | undefined;
  settingsData?: import('./settings').SettingsProjection | null | undefined;
  loginData?: import('./account').LoginProjection | null | undefined;
  messagesData?: import('./messages').MessagesProjection | null | undefined;
  downloadsData?: import('./downloads').DownloadsProjection | null | undefined;
  pluginsData?: import('./plugins').PluginsCatalogProjection | null | undefined;
  pluginDetailData?: import('./plugins').PluginDetailProjection | null | undefined;
  homeData?: import('./feed').HomeProjection | null | undefined;
  rankingData?: import('./feed').RankingProjection | null | undefined;
  searchData?: import('./search').SearchProjection | null | undefined;
  favoritesData?: import('./favorites').FavoritesProjection | null | undefined;
  historyData?: import('./history').HistoryProjection | null | undefined;
  watchLaterData?: import('./watchLater').WatchLaterProjection | null | undefined;
  followingData?: import('./following').FollowingProjection | null | undefined;
  spaceData?: import('./space').SpaceProjection | null | undefined;
  collectionData?: import('./collection').CollectionProjection | null | undefined;
  groupsData?: import('./groups').GroupsProjection | null | undefined;
  dynamicData?: import('./dynamic').DynamicDetailProjection | null | undefined;
  commentsData?: import('./discussion').DiscussionProjection | null | undefined;
  imageViewerData?: import('./imageViewer').ImageViewerProjection | null | undefined;
  watchData?: import('./watch').WatchProjection | null | undefined;
  liveData?: import('./live').LiveProjection | null | undefined;
  pluginId?: boolean;
  attached?: boolean;
  bar?: boolean;
  frame?: { x: number; y: number; width: number; height: number; top: number; bottom: number };
  stage?: { bottom?: number };
  empty: boolean;
  hasGrid: boolean;
  next: boolean;
  pending: boolean;
  authenticated: boolean;
  userId: string;
}

export type BoundPage = {
  receive?: (snapshot: Snapshot | undefined) => void;
  project: () => Pick<PageInput, 'folderFilter' | 'room'>;
};
