import { numberKey, routes, text, type Dest, type Route } from './routes';

type Shared = {
  profile: boolean;
  folder?: boolean;
  areas: boolean;
  issues: boolean;
  folders: boolean;
  collected: boolean | null;
  unread: boolean;
  supplemented: boolean;
};

export type Load = {
  op: 'load';
  to: Route;
  media: Route | null;
  reuse: boolean;
  stale: boolean;
  categories: boolean;
  snapshot: boolean;
  counts: boolean;
  shared: Shared;
};

type Patch = {
  _keepFolders?: true;
  _keepSupplement?: true;
  _skipHistory?: true;
  readOnly?: boolean;
  subscribed?: boolean;
};

export function load(e: Load) {
  const player = e.to.name === 'player';
  const route: Route = player ? (e.media ?? { name: 'home', params: {} }) : e.to;
  const { name, params: p } = route;
  const a = e.shared;
  const patch: Patch = {};
  const reuse: ('profile' | 'folder' | 'areas' | 'issues' | 'unread')[] = [];
  if (name === 'space' && (e.reuse || e.stale) && a.profile) reuse.push('profile');
  if (name === 'collection') {
    if (a.profile) reuse.push('profile');
    if (a.folder) reuse.push('folder');
  }
  if (e.reuse) {
    if (name === 'live' && p.roomId == null && p.tab !== 'followed' && a.areas) reuse.push('areas');
    if (name === 'ranking' && p.board === 'weekly' && a.issues) reuse.push('issues');
    if (
      name === 'favorites' &&
      p.tab === 'cloud' &&
      numberKey(p.folderId) !== '0' &&
      !text(p.pick) &&
      numberKey(p.srcFolderId) === '0' &&
      a.folders
    ) {
      patch._keepFolders = true;
      if (a.collected !== null) {
        if (p.readOnly == null) patch.readOnly = a.collected;
        if (p.subscribed == null) patch.subscribed = a.collected;
      }
    }
    if (name === 'messages' && p.cursorId == null && a.unread) reuse.push('unread');
    if (name === 'detail' && a.supplemented) patch._keepSupplement = true;
    if (name === 'search' && p._skipHistory == null) patch._skipHistory = true;
  }
  return {
    target: !player ? 'current' : e.media ? 'media' : 'home',
    source:
      name === 'plugin' || name === 'plugins'
        ? 'extension'
        : name === 'detail'
          ? 'detail'
          : routes[name] === 'library'
            ? 'library'
            : 'catalog',
    snapshot: e.snapshot || (name === 'home' && e.categories && text(p.category) !== ''),
    portal: name === 'following',
    inbox: name !== 'messages' ? 'none' : e.stale && e.counts ? 'restore' : 'track',
    reuse,
    patch,
  };
}

export type Refresh = { op: 'refresh'; name: Dest; stale: boolean; index: string | null };
export function refresh(e: Refresh) {
  // Feed counters are native u64 values. Keep them as decimal strings on the wire.
  return {
    portal: e.name === 'following',
    retain: !e.stale,
    index: e.name === 'home' ? String(BigInt(e.index ?? '1') + 1n) : null,
    scroll: e.name === 'home' || e.name === 'ranking' || e.name === 'search',
  };
}

export type Reconnect = {
  op: 'reconnect';
  name: Dest;
  fetching: boolean;
  loading: boolean;
  appending: boolean;
  retry: 'append' | 'refresh' | null;
  stale: boolean;
  extra: boolean;
  portalPending: boolean;
  portalMissing: boolean;
};
export function reconnect(e: Reconnect) {
  let request: 'none' | 'replace' | 'retain' | 'append' | 'retry' = 'none';
  if (e.fetching) request = e.loading ? 'replace' : 'retain';
  else if (e.appending) request = 'append';
  else if (e.retry === 'append') request = 'retry';
  else if (e.retry === 'refresh') request = e.stale ? 'replace' : 'retain';
  return {
    request,
    supplement: e.extra && request !== 'replace' && request !== 'retain',
    portal: e.portalPending
      ? 'refresh'
      : e.name === 'following' && e.portalMissing
        ? 'ensure'
        : 'none',
  };
}
