import { destination, type Destination, type PageResult } from './delivery';
import { CurrentRoute, ScreenFields, type ViewInput, type LoadEvent } from './current';
import { changesPage, discussion, replace, routes, text, type Dest, type Route } from './routes';
import { affected, tabKey, TabCache, type Entry } from './cache';

import { load, reconnect, refresh, type Load, type Reconnect, type Refresh } from './loading';

type Request =
  | PageResult
  | Destination
  | LoadEvent
  | ViewInput
  | Load
  | Refresh
  | Reconnect
  | { op: 'boot'; categories: boolean; last: unknown }
  | {
      op: 'target';
      to: Route;
      authenticated: boolean;
      categories: boolean;
      last: unknown;
      session: boolean;
      dormant: boolean;
    }
  | { op: 'source'; name: Dest }
  | { op: 'key'; to: Route }
  | { op: 'get' | 'put'; key: string }
  | { op: 'expire'; prefix: string }
  | { op: 'change'; from: Route; to: Route }
  | { op: 'replace'; from: Route; to: Route; ready: boolean; detail: boolean }
  | { op: 'push'; from: Route }
  | { op: 'clear' }
  | {
      op: 'back';
      extension: boolean;
      modal: boolean;
      editing: boolean;
      pip: boolean;
      fullscreen: boolean;
      locked: boolean;
      thread: boolean;
      image: boolean;
    }
  | { op: 'invalidate'; method: string; video: string; following: boolean };

export function createRouter(onRoute?: (route: Route) => void) {
  const current = new CurrentRoute(onRoute);
  const fields = new ScreenFields();
  const stack: Entry[] = [];
  const cache = new TabCache();
  let next = 0;
  return (e: Request) => {
    switch (e.op) {
      case 'patchView':
      case 'readView':
      case 'resetView':
      case 'resetViews':
        return fields.event(e, current.version);
      case 'destination':
        return destination(e);
      case 'result':
        return current.result(e);
      case 'lifecycle':
        return current.apply(e);
      case 'load':
        return load(e);
      case 'refresh':
        return refresh(e);
      case 'reconnect':
        return reconnect(e);
      case 'boot':
        return e.categories && typeof e.last === 'string' ? { category: e.last } : null;
      case 'source':
        return routes[e.name] === 'library';
      case 'target': {
        const { name, params: p } = e.to;
        if (name === 'player') {
          if (e.session) return { resume: 'session' };
          if (e.dormant) return { resume: 'queue' };
        }
        if (name === 'following' && p.feedType == null) return { patch: { feedType: 'video' } };
        if (name === 'live' && p.roomId == null && p.tab == null && e.authenticated)
          return { patch: { tab: 'followed' } };
        if (name === 'home' && p.category == null && e.categories)
          return { patch: { category: e.last } };
        return {};
      }
      case 'key':
        return tabKey(e.to);
      case 'put':
        return cache.put(e.key);
      case 'get':
        return cache.get(e.key);
      case 'expire':
        return cache.expire([e.prefix]);
      case 'replace': {
        const plan = replace(e.from, e.to, e.ready, e.detail);
        current.replacePart(plan.mode === 'retain' && !!plan.part);
        return plan;
      }
      case 'change': {
        current.replacePart(false);
        current.commit(e.to);
        const gallery = e.from.name === 'image' || e.to.name === 'image';
        return {
          changed: changesPage(e.from, e.to),
          gallery,
          leave: !gallery && discussion(e.from) !== discussion(e.to),
        };
      }
      case 'push': {
        const id = ++next;
        stack.push({
          id,
          name: e.from.name,
          tab: text(e.from.params.tab),
          video: text(e.from.params.videoId),
        });
        const evict = stack.length > 32 ? stack.shift()?.id : null;
        fields.save(id, evict ?? undefined);
        return { id, evict };
      }
      case 'clear':
        fields.clear();
        cache.expire(['*']);
        stack.length = 0;
        return null;
      case 'back':
        if (e.extension) return { action: 'plugins' };
        if (e.modal) return { action: 'dismiss' };
        if (e.editing) return { action: 'blur' };
        if (e.pip) return { action: 'dock' };
        if (e.fullscreen) return { action: e.locked ? 'lock' : 'window' };
        if (e.thread && !e.image) return { action: 'thread' };
        if (!stack.length) return { action: 'host' };
        const target = stack.pop()!;
        fields.restore(target.id);
        return { action: 'pop', id: target.id };
      case 'invalidate': {
        const rule = affected(e.method, e.video, e.following);
        return {
          expire: cache.expire(rule.tabs),
          stale: stack.filter(rule.stale).map((v) => v.id),
        };
      }
    }
  };
}
