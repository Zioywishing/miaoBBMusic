import { searchIdentity } from '../contracts/search';
import type { Filter } from '../contracts/filters';
import { type Route, numberKey as n, text as s } from './routes';

export function tabKey({ name, params: p }: Route, filters: readonly Filter[] = []): string | null {
  const first = Number(n(p.page)) <= 1;
  const positive = (v: unknown) => (n(v) === '0' ? '1' : n(v));
  const tab = s(p.tab);
  // Variable-length filters are escaped to keep colons inside a query or a
  // keyword from changing the identity of another field.
  const key = (...parts: (string | boolean)[]) =>
    name + ':' + parts.map((v) => String(v).replace(/%/g, '%25').replace(/:/g, '%3A')).join(':');
  switch (name) {
    case 'me':
      return name;
    case 'home':
      return first ? key(s(p.category) || 'rcmd') : null;
    case 'ranking':
      return first ? key(s(p.board) || 'popular', n(p.weeklyNumber)) : null;
    case 'live':
      return first && p.roomId == null
        ? key(tab || 'popular', n(p.parentAreaId), n(p.areaId))
        : null;
    case 'space':
      return first && p.offset == null
        ? key(
            n(p.mid),
            p.standalone === true,
            tab || 'videos',
            s(p.order) || 'pubdate',
            s(p.keyword),
          )
        : null;
    case 'favorites':
      if (!first || s(p.pick) || n(p.srcFolderId) !== '0') return null;
      if (!tab || tab === 'local') return key('local');
      if (tab === 'timeline') return key(tab, positive(p.timelineType));
      if (tab === 'cloud')
        return key(tab, n(p.folderId), s(p.order), s(p.keyword), p.readOnly === true);
      if (tab === 'pgc') return key(tab, positive(p.followType), n(p.followStatus));
      return null;
    case 'later':
      return p.pending === true || p.filter === 'unwatched' ? null : key('full');
    case 'downloads':
      return !tab || tab === 'all' ? key('full') : null;
    case 'history':
      if (!first || p.max != null) return null;
      if (!tab || tab === 'local') return !s(p.keyword) && !s(p.query) ? key('local') : null;
      return tab === 'cloud' ? key(tab, s(p.business) || 'all', s(p.keyword)) : null;
    case 'messages':
      return p.cursorId == null ? key(tab || 'reply') : null;
    case 'search':
      return s(p.query) && first && p.cursor == null
        ? key(s(p.query), ...searchIdentity(p, filters))
        : null;
    case 'comments':
      return first && p.next == null && p.offset == null
        ? key(s(p.oidStr), s(p.videoId), n(p.replyType), n(p.root), s(p.sort) || 'hot')
        : null;
    default:
      return null;
  }
}

export class TabCache {
  private slots = new Map<string, number>();
  private next = 0;
  get(key: string) {
    const token = this.slots.get(key);
    if (token === undefined) return null;
    this.slots.delete(key);
    this.slots.set(key, token);
    return token;
  }
  put(key: string) {
    let token = this.get(key);
    if (token === null) {
      const oldest = this.slots.keys().next();
      if (this.slots.size >= 24 && !oldest.done) {
        token = this.slots.get(oldest.value) ?? null;
        this.slots.delete(oldest.value);
      }
      token ??= ++this.next;
      this.slots.set(key, token);
    }
    return token;
  }
  expire(prefixes: string[]) {
    const removed: number[] = [];
    for (const [key, token] of this.slots) {
      if (prefixes.some((p) => p === '*' || p === key || key.startsWith(p + ':'))) {
        this.slots.delete(key);
        removed.push(token);
      }
    }
    return removed;
  }
}

export type Entry = { id: number; name: string; tab: string; video: string };
export function affected(method: string, video: string, following: boolean) {
  const domains = (tabs: string[], history = tabs) => ({
    tabs,
    stale: (v: Entry) => history.includes(v.name),
  });
  if (method.startsWith('auth.')) return { tabs: ['*'], stale: () => true };
  if (method.startsWith('settings.') || method === 'cache.clear' || method === 'library.importJson')
    return domains(['*'], ['settings', 'home', 'search', 'detail', 'favorites', 'history', 'me']);
  if (method.startsWith('blocklist.')) {
    const list = ['home', 'ranking', 'search', 'space', 'live', 'comments'];
    return domains(list, [...list, 'following', 'collection', 'settings']);
  }
  if (method === 'dynamic.like') return domains([]);
  if (following || method.startsWith('relation.'))
    return domains(['space'], ['following', 'space', 'groups', 'live']);
  if (method === 'video.interact')
    return {
      tabs: ['space'],
      stale: (v: Entry) =>
        v.name === 'space' || (v.name === 'detail' && !!video && video === v.video),
    };
  if (method.startsWith('favorite.') || method.startsWith('cloudFavorites.'))
    return domains(['favorites'], ['favorites', 'detail']);
  if (method.startsWith('watchLater.')) return domains(['later']);
  if (method.startsWith('history.')) return domains(['history', 'me']);
  if (method.startsWith('downloads.') || method === 'player.downloadBatch')
    return domains(['downloads']);
  if (method.startsWith('pgc.'))
    return {
      tabs: ['favorites:pgc'],
      stale: (v: Entry) => v.name === 'favorites' && v.tab === 'pgc',
    };
  if (method.startsWith('comments.') && method !== 'comments.like')
    return domains(['comments'], ['comments', 'messages']);
  if (method.startsWith('search.history.')) return domains([], ['search']);
  return domains([]);
}

// These resources outlive a tab change. Their contents never cross the VM.
// cli.ts emits a fixed table for the host, together with the filter rails.
export const sharedResources = {
  rails: [
    'home.categories',
    'ranking.boards',
    'space.tabs',
    'space.order',
    'live.tabs',
    'live.areas',
    'live.subAreas',
    'favorites.folders',
    'local-folders',
    'favorites.timeline',
    'following.ups',
  ],
  headers: [
    'profile',
    'areas',
    'folders',
    'weeklyIssues',
    'unread',
    'inboxUser',
    'favorites',
    'favoriteVideos',
    'showHomeCategories',
    'category',
    'showSearchDiscovery',
    'query',
    'tab',
  ],
} as const;
