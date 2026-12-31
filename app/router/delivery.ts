import { text, type Route } from './routes';

export type PageResult = {
  op: 'result';
  generation: number;
  append: boolean;
  success: boolean;
  delay: string | null;
  sameVideo: boolean;
  samePart: boolean;
  supplemented: boolean;
  oldRelation: boolean;
  newRelation: boolean;
  missingFolders: boolean;
  waiting: boolean;
  completed: boolean;
  jump: boolean;
  seek: boolean;
  room: boolean;
};
export type Feed = {
  name: string;
  stale: boolean;
  category: unknown;
  categories: unknown;
  grid: boolean;
};
export type Destination = {
  op: 'destination';
  to: Route;
  replace: boolean;
  repeated: boolean;
  root: boolean;
  categories: boolean;
  active: Feed;
  retained: Array<Feed & { id: number }>;
};
export function destination(e: Destination) {
  const { name, params: p } = e.to;
  const fresh = p.freshIdx == null && p.page == null;
  const feed = (v: Feed) =>
    name === 'home' &&
    v.name === 'home' &&
    !v.stale &&
    v.grid &&
    v.category === (text(p.category) || 'rcmd') &&
    v.categories === e.categories;
  if (
    !e.replace &&
    (e.repeated || e.root || (fresh && feed(e.active))) &&
    ['home', 'following', 'search'].includes(name)
  )
    return { repeat: name === 'search' ? 'focus' : name === 'following' ? 'refresh' : 'scroll' };
  if (e.replace) return {};
  if (name === 'following' || name === 'me') return { reuse: name };
  if (fresh && name === 'home') return { id: e.retained.find(feed)?.id };
  return {};
}

// A result describes resource availability only. The page controller chooses
// data to carry forward and follow-up work before the renderer sees a row.
export function delivery(route: Route, initial: boolean, switched: boolean, e: PageResult) {
  const { name, params: p } = route;
  const watch = name === 'detail' || name === 'player';
  const carry = watch && e.sameVideo && e.supplemented;
  const changed = switched || (carry && !e.samePart);
  const copy = carry
    ? [
        'comments',
        'commentsError',
        'commentsMoreError',
        'commentSort',
        'related',
        'relatedError',
        'tags',
        'tagsError',
        'supplemented',
        'relationLoaded',
        '_relationDirty',
      ]
    : [];
  if (carry && !changed) copy.push('chapters', 'chaptersError');
  if (name === 'favorites' && e.missingFolders) copy.push('folders');
  const refresh = e.delay === null ? null : BigInt(e.delay) < 250n ? '250' : e.delay;
  return {
    initial,
    refresh,
    copy,
    carryRelation: carry && e.oldRelation && !e.newRelation,
    retry: e.success ? null : e.append ? 'append' : 'reload',
    login: name === 'login' && (e.waiting || e.completed),
    jump: name === 'search' && p.literal !== true && e.jump,
    cache: name !== 'downloads' && name !== 'messages',
    inbox: name === 'messages',
    watch,
    play: watch && (initial || changed),
    seek: watch && e.seek,
    supplement: name === 'dynamic' || name === 'article' || (watch && !carry),
    chapters: carry && changed,
    focus: watch || name === 'dynamic' || name === 'article' || name === 'comments',
    live: name === 'live' && initial && e.room,
  };
}
