export const routes = {
  home: 'catalog',
  ranking: 'catalog',
  search: 'catalog',
  live: 'catalog',
  following: 'catalog',
  groups: 'catalog',
  dynamic: 'catalog',
  article: 'dynamic',
  space: 'catalog',
  collection: 'catalog',
  detail: 'catalog',
  comments: 'catalog',
  image: 'catalog',
  player: 'catalog',
  favorites: 'library',
  history: 'library',
  later: 'library',
  messages: 'library',
  me: 'library',
  downloads: 'library',
  settings: 'library',
  plugins: 'library',
  plugin: 'library',
  login: 'library',
} as const;

export type Dest = keyof typeof routes;
export type Params = Record<string, unknown>;
export type Route = { name: Dest; params: Params };
export function canonical(name: Dest) {
  const target = routes[name];
  return target === 'library' || target === 'catalog' ? name : target;
}

export const text = (value: unknown) => (typeof value === 'string' ? value : '');
export function numberKey(v: unknown) {
  if (typeof v === 'number' && Number.isSafeInteger(v) && v >= 0) return String(v);
  if (typeof v !== 'string' || !/^\+?\d+$/.test(v.trim())) return '0';
  const digits = v.trim().replace(/^\+?0*/, '') || '0';
  return digits.length < 20 || (digits.length === 20 && digits <= '18446744073709551615')
    ? digits
    : '0';
}
// The native transition sampler needs the same bounded classification before
// an owner turn. The build emits these rules once, with no editable route map.
export const sheetRoutes: readonly {
  name: Dest;
  widget: 'lightbox' | 'relations';
  embeddedTabs?: readonly string[];
}[] = [
  { name: 'image', widget: 'lightbox' },
  { name: 'space', widget: 'relations', embeddedTabs: ['followers', 'followings'] },
];
export function sheetKind({ name, params: p }: Route) {
  return sheetRoutes.find(
    (rule) =>
      rule.name === name &&
      (!rule.embeddedTabs || (p.standalone !== true && rule.embeddedTabs.includes(text(p.tab)))),
  )?.widget;
}
export const drawer = (route: Route) => sheetKind(route) !== undefined;

const same = (a: Params, b: Params, ...keys: string[]) =>
  keys.every((k) => (a[k] ?? null) === (b[k] ?? null));
export function changesPage(old: Route, next: Route) {
  if (drawer(old) !== drawer(next)) return true;
  const library = (v: Route) => v.name === 'favorites' || v.name === 'later';
  if (old.name !== next.name) return !(library(old) && library(next));
  const a = old.params,
    b = next.params;
  const plugin = (p: Params) => (typeof p.id === 'string' ? p.id : text(p.pluginId));
  switch (next.name) {
    case 'favorites':
      return (a.folderId == null) !== (b.folderId == null);
    case 'settings':
      return !same(a, b, 'section');
    case 'search':
      return Boolean(text(a.query)) !== Boolean(text(b.query));
    case 'detail':
      return !same(a, b, 'videoId');
    case 'live':
      return !same(a, b, 'roomId');
    case 'space':
      return !same(a, b, 'mid', 'standalone');
    case 'comments':
      return !same(a, b, 'root', 'oidStr', 'videoId');
    case 'plugin':
      return plugin(a) !== plugin(b);
    case 'collection':
      return !same(a, b, 'mid', 'id');
    case 'dynamic':
      return !same(a, b, 'dynamicId');
    default:
      return false;
  }
}

export function discussion({ name, params: p }: Route) {
  switch (name) {
    case 'player':
    case 'detail':
      return 'video:' + text(p.videoId);
    case 'dynamic':
      return 'dynamic:' + text(p.dynamicId);
    case 'comments':
      return JSON.stringify([text(p.oidStr), text(p.videoId), numberKey(p.replyType)]);
    default:
      return null;
  }
}

function cached(old: Route, next: Route) {
  const a = old.params,
    b = next.params;
  const selectable = (p: Params) => !text(p.pick) && numberKey(p.srcFolderId) === '0';
  switch (next.name) {
    case 'space':
      return !changesPage(old, next);
    case 'live':
      return a.roomId == null && b.roomId == null;
    case 'favorites':
      return selectable(a) && selectable(b);
    case 'history':
    case 'messages':
    case 'home':
    case 'ranking':
      return true;
    case 'search':
      return !!text(a.query) && a.query === b.query;
    case 'comments':
      return !changesPage(old, next);
    default:
      return false;
  }
}

export function replace(old: Route, next: Route, ready: boolean, detail: boolean) {
  if (old.name !== next.name) return { local: null, mode: 'navigate' };
  const a = old.params,
    b = next.params;
  const local = (!text(a.tab) || a.tab === 'local') && (!text(b.tab) || b.tab === 'local');
  let filter: string | null = null;
  if (ready)
    switch (next.name) {
      case 'later':
      case 'downloads':
        filter = next.name;
        break;
      case 'favorites':
        if (local) filter = 'folder';
        else if (a.tab === 'timeline' && b.tab === 'timeline') filter = 'timeline';
        break;
      case 'history':
        if (local) filter = 'history';
        break;
    }
  if (detail && next.name === 'detail' && same(a, b, 'videoId'))
    return { local: filter, mode: 'retain', part: !same(a, b, 'partId') };
  return { local: filter, mode: cached(old, next) ? 'cache' : 'navigate' };
}
