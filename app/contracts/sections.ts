import type { NodeHandle } from '@lim/ui-core';
import type { Scope, Accessor, LimChild } from '@lim/signals-runtime';
export interface WidgetTree {
  dark: Accessor<boolean>;
  handle: (key: string) => { onMountNode: (n: NodeHandle) => void; onUnmountNode: () => void };
  position: (scope: Scope, key: string, handle: unknown) => void;

  scope: Scope;
  state: Accessor<PageInput>;
  plan: Accessor<Plan>;
  items: Accessor<readonly { key: string; kind: string; row: Row }[]>;
  widget: (key: string) => LimChild;
  named: (kind: string) => LimChild;
  transition: (...children: LimChild[]) => LimChild;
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
export type QrPart =
  | { kind: 'title'; label: string; height: number }
  | { kind: 'hint'; label: string; before: number; height: number }
  | {
      kind: 'code';
      size: number;
      before: number;
      after: number;
      image: 'loading' | 'resource' | 'placeholder';
    }
  | { kind: 'error'; after: number }
  | {
      kind: 'refresh';
      before: number;
      label: string;
      action: 'poll' | 'request';
      busy: boolean;
      width: number;
      height: number;
    }
  | { kind: 'later'; before: number; label: string; dest: string; width: number; height: number };
export type LoginInput = {
  type: 'login';
  status: string;
  sessionExpired: boolean;
  authenticated: boolean;
  hasQr: boolean;
  pending: boolean;
  loading: boolean;
};
export type ShelfKey = 'history.top' | 'favorites.pick' | 'favorites.top';
export type Tab = {
  id: string;
  label: string;
  source: string;
  active: boolean;
  target: 'history' | 'favorites' | 'later';
  tab?: string | undefined;
};
export type List =
  | { kind: 'libraryTabs'; key: ShelfKey; entries: Tab[]; font: number }
  | { kind: 'folderPicker'; cloud: boolean }
  | { kind: 'cloudFolders'; external: boolean }
  | { kind: 'subscriptions'; timeline: boolean }
  | { kind: 'localFolders' | 'watchLater' | 'history' }
  | {
      kind: 'storageSummary';
      loading: boolean;
      clear: string;
      prompt: string | null;
      presets: number[];
      limit: string;
      warning: string | null;
    }
  | {
      kind: 'taskTabs';
      loading: boolean;
      tabs: { id: string; label: string; active: boolean }[];
      play: string | null;
    }
  | {
      kind: 'taskList';
      loading: boolean;
      empty: string;
      hint: string;
      retry: string;
      cancel: string;
      remove: string;
    };
export type ShelfRow = {
  kind: 'shelf';
  widget: List;
  maxWidth?: number;
  motion?: ShelfKey | undefined;
  gate: boolean;
  draft: boolean;
};
export type DiscussionPart =
  | { kind: 'discussionBar'; box: Box; title: string; menu: boolean }
  | { kind: 'articleBody'; box: Box; offset: number; edge: number; maxWidth: number }
  | { kind: 'discussionRail'; box: Box; pad: number; side: boolean }
  | { kind: 'mobileThread'; box: Box; pad: number }
  | { kind: 'mobileFlow'; box: Box; pad: number; footer: number }
  | { kind: 'replyBar'; box: Box; pad: number };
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
  | { kind: 'roomChat'; box: Box; online: boolean };
export type SearchFacts = {
  filters?: Readonly<Record<string, string | number | boolean>>;
  results: boolean;
  literal: boolean;
  link: boolean;
  preview: boolean;
  short: boolean;
  editing: boolean;
  draft: boolean;
  matches: boolean;
  history: boolean;
  historyEnabled?: boolean;
  hot: boolean;
  suggest: boolean;
  pending: boolean;
};
export type Group =
  | { type: 'controls'; keys: string[] }
  | { type: 'appearance' | 'shortcuts' | 'diagnostics' | 'blocklist' | 'hub' };
import type { Dest } from '../router/routes';
export interface PageInput {
  editor?: GroupEditor | undefined;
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
    | { active: string; loaded: boolean; tabs: boolean; thread: boolean; compose: boolean }
    | undefined;
  inbox?:
    | { counts: Readonly<import('../services/reads').Counts> | null; unsupported: boolean }
    | undefined;
  searchOpen?: boolean | undefined;
  route: string;
  snapshot?: Snapshot;
  params: Record<string, unknown> | null;
  settings: { themeMode?: string; followSystem?: boolean } | null;
  systemDark: boolean;
  fullscreen: boolean;
  reduced: boolean;
  loading: boolean;
  coarse?: boolean;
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
export interface Snapshot {
  feed?: import('./feed').FeedInput;
  catalog?: CatalogFacts;
  account?: {
    status: string;
    name: string;
    uid: string;
    rules: number | null;
    cache: string | null;
  };

  pluginId?: boolean;
  extension?: import('./package').PackageFacts;
  login?: Pick<LoginInput, 'status' | 'sessionExpired' | 'pending' | 'hasQr'> & { error?: boolean };
  attached?: boolean;
  bar?: boolean;
  frame?: { x: number; y: number; width: number; height: number; top: number; bottom: number };
  stage?: { bottom?: number; hero: boolean; detail: boolean; blocks: number };
  community?: {
    membership?: GroupFacts | null;
    areas?: AreaInput | null;
    profile?: {
      blocked?: boolean | null;
      owner: boolean;
      keyword: boolean;
      denied: boolean;
      profileError: boolean;
      feedError: boolean;
      videos: number;
      folders: number;
      total: string;
    };
    upStrip: boolean;
    known: boolean;
    prompt: boolean;
    hasRoom: boolean;
    online: boolean;
    controls: boolean;
    title: boolean;
    thread: boolean;
    closed: boolean;
    mid: boolean;
    tag: boolean;
  };
  library?: {
    downloads?: { count: number; done: number; known: boolean; usage: number };
    folderId: string;
    organize: boolean;
    records: number;
    missing: boolean;
    login: boolean;
  };
  search?: SearchFacts;
  empty: boolean;
  hasGrid: boolean;
  next: boolean;
  pending: boolean;
  authenticated: boolean;
  userId: string;
}
export type Link = { dest: Dest; label: string };
export type Row =
  | { kind: 'profile'; guest: boolean; title: string; caption: string; height: number; mid: string }
  | { kind: 'shortcuts' | 'links'; items: Link[]; height: number; rowHeight: number }
  | { kind: 'recent'; pending: boolean; columns: number }
  | { kind: 'gap'; height: number }
  | {
      kind: 'tiles';
      ranked: boolean;
      gap: number;
      content: 'grid' | 'pending' | 'empty' | 'next';
      sentinel: boolean;
      end: boolean;
      emptyHeight: number;
    }
  | { kind: 'search'; widget: SearchWidget }
  | {
      kind: 'settingsAccount' | 'appearanceChooser' | 'keyboardHelp' | 'diagnostics' | 'blocklist';
    }
  | {
      kind: 'settingsLinks';
      group: string;
      height: number;
      items: {
        id: string;
        label: string;
        dest: string;
        value: string;
        pending: boolean;
        section?: string;
      }[];
    }
  | {
      kind: 'settingControls';
      keys: string[];
      controls: readonly {
        title: string;
        hint: string;
        control: { kind: 'backup' | 'cache' | 'select' | 'toggle' };
      }[];
    }
  | ShelfRow
  | PlayerPart
  | DiscussionPart
  | { kind: 'groupList'; mode: 'members' | 'assign' | 'groups'; width: number; editor: GroupEditor }
  | {
      kind: 'accountBadge';
      width: number;
      height: number;
      fallback: string;
      caption: string;
      dest: 'space';
    }
  | {
      kind: 'accountLinks';
      width: number;
      rowHeight: number;
      links: (LoginForm['links'][number] & { id: string })[];
    }
  | {
      kind: 'accountLogout';
      prompt: string;
      width: number;
      height: number;
      label: string;
      disabled: boolean;
    }
  | { kind: 'qrCard'; width: number; inset: number; top: number; bottom: number; parts: QrPart[] }
  | { kind: 'packageSection'; part: import('./package').PackagePart; width: number }
  | { kind: 'extensions'; width: number }
  | { kind: 'messageGate'; title: string | null; hint: string; label: string; dest: 'login' }
  | { kind: 'messageNotice'; text: string }
  | {
      kind: 'inbox';
      tabs: { id: string; label: string; dot: boolean; active: boolean }[];
      empty: string;
      system: boolean;
      mode: 'items' | 'skeleton' | 'empty';
      footer: string;
    }
  | { kind: 'profileNotice'; field: 'profile' | 'feed'; title: string; retry: string }
  | { kind: 'profileLogin' }
  | { kind: 'profileOrder'; placeholder: string; label: string }
  | {
      kind: 'profileHeader';
      moderation?:
        | { kind: 'block'; label: string; confirm: string }
        | { kind: 'unblock'; label: string; message: string };
    }
  | { kind: 'profilePrivacy'; title: string; hint: string }
  | { kind: 'profilePosts'; empty: string }
  | { kind: 'profileFolders'; favorites: boolean; empty: string; pending: boolean; footer: string }
  | {
      kind: 'profileClips';
      order: boolean;
      placeholders: number;
      empty: string;
      footer: string;
      gap: number;
    }
  | { kind: 'liveAreas'; strip: AreaStrip }
  | { kind: 'rankingSummary' }
  | { kind: 'tileGrid' }
  | { kind: 'feedEnd'; label: string }
  | {
      kind:
        | 'activity'
        | 'profileTabs'
        | 'collectionVideos'
        | 'relations'
        | 'feedGate'
        | 'liveTabs'
        | 'liveRooms'
        | 'liveGate'
        | 'errors'
        | 'lightbox';
    };
export type SearchWidget =
  | {
      kind: 'searchBar';
      idle: boolean;
      height: number;
      maxWidth: number;
      leading: number;
      trailing: number;
      spacing: number;
      icon: string;
    }
  | { kind: 'searchTabs'; before: number; after: number }
  | { kind: 'searchSuggestions'; offset: number; minimum: number; maximum: number; margin: number }
  | {
      kind: 'searchHistory';
      heading: string;
      clear: string;
      spacing: number;
      limit: number;
      clearAction: string;
      removeAction: string;
    }
  | { kind: 'trending'; heading: string; spacing: number; columns: number }
  | { kind: 'direct'; link: boolean; spacing: number }
  | { kind: 'searchFailures' | 'searchFilters' | 'searchResults' | 'linkRows' };
export type Plan = {
  [template]: PageTemplate;
  title?: string;
  catalog?: CatalogPart[];
  surface: 'scroll' | 'stage' | 'stream' | 'discussion';
  keyboard?: boolean;
  pinned?: 'creators' | 'messages';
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

export type GroupFacts = { tags: string[]; stored: string[]; mid: string; tag: string };
export type GroupEditor = {
  rows: { id: string; active: boolean; editable: boolean }[];
  save: string[] | null;
};
export type BoundPage = {
  receive: (snapshot: Snapshot | undefined) => void;
  project: () => Pick<PageInput, 'editor'>;
};
