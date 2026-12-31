import type { NodeHandle } from '@lim/ui-core';
import type { Scope, Accessor, LimChild } from '@lim/signals-runtime';
import type { sheetKind } from '../router/routes';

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

export interface WidgetTree {
  dark: Accessor<boolean>;
  handle: (key: string) => { onMountNode: (n: NodeHandle) => void; onUnmountNode: () => void };

  scope: Scope;
  state: Accessor<PageInput>;
  plan: Accessor<Plan>;
  items: Accessor<readonly { key: string; kind: string; row: Row }[]>;
  widget: (key: string) => LimChild;
  named: (kind: string) => LimChild;
  group: (...children: LimChild[]) => LimChild;
  outlet: (key: string) => LimChild;
  lane: (key: string, geometry: Accessor<Box>, children: LimChild) => LimChild;
}
export type PageTemplate = (tree: WidgetTree) => LimChild;
export const template = Symbol('pageTemplate');
export type LoginForm = {
  signed: boolean;
  poll: boolean;
  requesting: boolean;
  busy: boolean;
  label: string;
  later: string;
  dest: string;
  links: { dest: string; label: string; tab?: string }[];
};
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
export type ReadingPart = {
  name: 'information' | 'comments' | 'episodes' | 'subtitles' | 'related' | 'tabs';
  gap: number;
};
export type PlayerPart =
  | { kind: 'videoAnchor'; box: Box; safe: boolean; back: boolean }
  | { kind: 'videoError' }
  | {
      kind: 'reading';
      box: Box;
      viewport: Box;
      side: boolean;
      pad: number;
      inset: number;
      parts: ReadingPart[];
      surface: boolean;
    }
  | { kind: 'videoReply'; box: Box; pad: number; skeleton: boolean }
  | { kind: 'videoThread'; box: Box; pad: number; bottom: number }
  | {
      kind: 'roomStage';
      box: Box;
      online: boolean;
      back: boolean;
      safe: boolean;
      offline: string;
      refresh: string;
      author: string;
    }
  | { kind: 'roomChat'; box: Box; panel: import('./chat').ChatPanel };
export type Group =
  | { type: 'controls'; keys: string[] }
  | { type: 'appearance' | 'shortcuts' | 'diagnostics' | 'blocklist' | 'hub' };
export interface PageInput {
  room?: import('./chat').RoomView;
  queueVisible?: Accessor<boolean>;
  folderFilter?: FolderFilter | undefined;
  forceDark?: boolean;
  w: number;
  h: number;
  dpr: number;
  top: number;
  bottom: number;
  mini: number;
  safeLeft?: number;
  safeRight?: number;
  preferenceValues?: Readonly<Record<string, unknown>> | undefined;
  reading?:
    | {
        active: string;
        loaded: boolean;
        failed: boolean;
        tabs: boolean;
        thread: boolean;
        compose: boolean;
      }
    | undefined;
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
export type CatalogPart =
  | { kind: 'import'; label: string; hint: string; disabled: boolean }
  | {
      kind: 'preview';
      label: string;
      cancel: string;
      deferred: string | null;
      defer: string | null;
    }
  | { kind: 'heading'; label: string }
  | { kind: 'failure' | 'skeleton' | 'installed' }
  | { kind: 'empty'; label: string };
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
  pluginId?: boolean;
  attached?: boolean;
  bar?: boolean;
  frame?: { x: number; y: number; width: number; height: number; top: number; bottom: number };
  stage?: { bottom?: number };
  community?: {
    areas?: AreaInput | null;
    upStrip: boolean;
    known: boolean;
    prompt: boolean;
    hasRoom: boolean;
    chat?: import('./chat').ChatFacts;
    online: boolean;
    controls: boolean;
    title: boolean;
    thread: boolean;
    closed: boolean;
    mid: boolean;
    tag: boolean;
  };
  empty: boolean;
  hasGrid: boolean;
  next: boolean;
  pending: boolean;
  authenticated: boolean;
  userId: string;
}
export type Row =
  | { kind: 'gap'; height: number }
  | PlayerPart
  | { kind: 'liveAreas'; strip: AreaStrip }
  | {
      kind: 'liveTabs' | 'liveRooms' | 'liveGate';
    };
export type Plan = {
  [template]: PageTemplate;
  title?: string;
  surface: 'scroll' | 'stage' | 'stream' | 'discussion';
  keyboard?: boolean;
  spacing?: number;
  headerHeight?: number;
  rows: Row[];
};
export const scroll = (...rows: Row[]): Pick<Plan, 'rows' | 'surface'> => ({
  surface: 'scroll',
  rows,
});

export type AreaInput = {
  parent: string;
  area: string;
  parents: readonly string[];
  children: readonly string[];
};
export type AreaStrip = {
  label: string;
  parent: number;
  child: number;
  allParents: boolean;
  children: boolean;
  allChildren: boolean;
};

export type BoundPage = {
  receive?: (snapshot: Snapshot | undefined) => void;
  project: () => Pick<PageInput, 'folderFilter' | 'room'>;
};
