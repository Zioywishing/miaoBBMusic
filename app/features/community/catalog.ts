const feeds = [
  ['video', '视频'],
  ['all', '全部动态'],
  ['draw', '图文'],
] as const;
const spaceTabs = [
  ['videos', '投稿'],
  ['dynamics', '动态'],
  ['collections', '合集'],
  ['favorites', '收藏'],
  ['coins', '投币'],
  ['likes', '点赞'],
  ['followings', '关注'],
  ['followers', '粉丝'],
] as const;
export function spaceTab(value: unknown) {
  return spaceTabs.find(([id]) => id === value)?.[0] ?? 'videos';
}
const orders = [
  ['pubdate', '最新发布'],
  ['click', '最多播放'],
  ['stow', '最多收藏'],
] as const;
type Feed = { host: string; mode: string; cursor: boolean };
type From = Feed & { loaded: boolean; stale: boolean };
type Creator = { mid: string; live: boolean; blocked: boolean };
type Post = {
  kind: string;
  video: boolean;
  blocked: boolean;
  origin: boolean;
  deleted: boolean;
  typed: boolean;
  aid: boolean;
  article: boolean;
  liked: boolean;
  hasId: boolean;
  dynamic: boolean;
  videoId: boolean;
  videoComments: boolean;
};
type Group = { id: string; active: boolean; toggle: string[]; editable: boolean };
export type CatalogEvent =
  | { type: 'feed'; mode: string }
  | { type: 'bucket'; from: From; loading: boolean; failed: boolean }
  | { type: 'restore'; to: Feed }
  | { type: 'switch'; from: From; to: Feed }
  | { type: 'portal'; signedIn: boolean; loading: boolean; loaded: boolean; refresh: boolean }
  | { type: 'creators'; live: Creator[]; items: Creator[] }
  | {
      type: 'posts';
      mode: string;
      attempt: number;
      more: boolean;
      fresh: boolean;
      rich: boolean;
      rows: Post[];
    }
  | { type: 'space'; tab: string; mid: string; profile: string; skip: boolean; collection: boolean }
  | {
      type: 'profile';
      mid: string;
      profile: string;
      source: string;
      target: string;
      sourceMid: string;
    }
  | {
      type: 'spaceResult';
      tab: string;
      hidden: boolean;
      limited: boolean;
      self: boolean;
      account: boolean;
      following: boolean;
      blocked: boolean;
      empty: boolean;
      more: boolean;
      fresh: boolean;
    }
  | { type: 'groups'; mid: string; tag: string }
  | { type: 'groupRows'; tags: string[]; stored: string[]; selected: string[] | null; tag: string }
  | { type: 'article'; typed: boolean; aid: boolean; blocks: string[] };

function feedMode(mode: string) {
  return mode || 'video';
}
function key(feed: Feed) {
  return feed.host + ':' + feedMode(feed.mode);
}
function saved(from: From) {
  return !from.cursor && !from.stale && from.loaded ? key(from) : null;
}
function reusable(mid: string, profile: string) {
  return !!mid && mid === profile;
}
function comments(row: Pick<Post, 'typed' | 'aid'>) {
  return row.typed ? 'typed' : row.aid ? 'video' : 'none';
}
// Choose an action while the response is still scoped to its read. Only
// capabilities cross the boundary. The native row retains identities and images.
function bindings(row: Post) {
  // Opening a post accepts an opaque id. Direct comment lookup has its own numeric contract.
  const card = row.kind === 'av' && row.video ? 'video' : row.hasId ? 'dynamic' : 'none';
  const discussion =
    row.kind === 'av' && row.videoId && row.videoComments
      ? 'videoComments'
      : row.dynamic
        ? 'dynamic'
        : row.typed
          ? 'typedComments'
          : row.aid
            ? 'aidComments'
            : 'none';
  return { card, discussion };
}
function groupIds(ids: string[]) {
  return [...new Set(ids.filter((id) => id && id !== '0'))].sort((a, b) => {
    const sign = a.startsWith('-') ? -1 : 1;
    if (a.startsWith('-') !== b.startsWith('-')) return sign;
    return sign * (a.length - b.length || (a < b ? -1 : a > b ? 1 : 0));
  });
}
export function catalogEvent(e: CatalogEvent) {
  switch (e.type) {
    case 'feed': {
      const mode = feedMode(e.mode);
      return { tabs: feeds, mode, source: mode === 'video' ? 'video' : 'all' };
    }
    case 'bucket':
      return e.loading || e.failed ? null : saved(e.from);
    case 'restore':
      return e.to.cursor ? null : key(e.to);
    case 'switch': {
      const from = feedMode(e.from.mode),
        to = feedMode(e.to.mode);
      if (
        e.to.cursor ||
        !feeds.some(([id]) => id === to) ||
        (!e.from.cursor && key(e.from) === key(e.to))
      )
        return null;
      return { save: saved(e.from), restore: key(e.to), from, to, animate: from !== to };
    }
    case 'portal':
      return e.signedIn && !e.loading && (e.refresh || !e.loaded);
    case 'creators': {
      const seen = new Set<string>();
      const pick = (users: Creator[], live: boolean) =>
        users.flatMap((u, i) => {
          if (!u.mid || u.blocked || (live && !u.live) || seen.has(u.mid)) return [];
          seen.add(u.mid);
          return [i];
        });
      return { live: pick(e.live, true), items: pick(e.items, false) };
    }
    case 'posts': {
      const selected = e.rows.flatMap((row, index) => {
        if (e.mode === 'draw' && row.kind !== 'draw' && row.kind !== 'word') return [];
        if (e.mode === 'video' && (row.kind !== 'av' || !row.video)) return [];
        return [
          {
            index,
            binding: bindings(row),
            visible: !row.blocked,
            origin: row.deleted ? 'deleted' : row.origin ? 'show' : 'hide',
            comments: comments(row),
            article: row.article,
            like: !row.liked,
          },
        ];
      });
      const next = e.more && e.fresh;
      // The beta adapter stops at the first matching page, before local exclusions.
      const refill = e.rich && e.mode === 'draw' && !selected.length && next && e.attempt < 5;
      return { selected, refill, next };
    }
    case 'profile':
      return {
        header:
          e.source === 'space' &&
          (e.target === 'space' || e.target === 'collection') &&
          reusable(e.mid, e.profile),
        folder: e.source === 'space' && e.target === 'collection' && reusable(e.mid, e.sourceMid),
      };
    case 'space': {
      const tab = spaceTab(e.tab);
      return {
        tab: e.collection ? 'collection' : tab,
        tabs: spaceTabs,
        profile: reusable(e.mid, e.profile) ? 'reuse' : e.skip || e.collection ? 'skip' : 'fetch',
        orders: tab === 'videos' ? orders : [],
        search: tab === 'videos' ? '搜索投稿' : tab === 'followings' ? '搜索关注' : null,
      };
    }
    case 'spaceResult': {
      const actions = e.account && !e.self;
      const content = e.hidden
        ? 'hidden'
        : e.empty
          ? 'empty'
          : e.tab === 'dynamics'
            ? 'posts'
            : e.tab === 'followings' || e.tab === 'followers'
              ? 'users'
              : e.tab === 'collections'
                ? 'collections'
                : e.tab === 'favorites'
                  ? 'favorites'
                  : 'videos';
      return {
        actions,
        assign: actions && e.following,
        unblock: e.blocked,
        manage: e.self && e.account && e.tab === 'followings',
        content,
        limited: !e.hidden && e.limited,
        pager: !e.hidden && e.tab !== 'dynamics',
        next: !e.hidden && e.tab === 'dynamics' && e.more && e.fresh,
      };
    }
    case 'groups':
      return e.mid ? 'assignment' : e.tag ? 'members' : 'list';
    case 'groupRows':
      return groupRows(e);
    case 'article':
      return {
        comments: comments(e),
        blocks: e.blocks.map((b) =>
          ['heading', 'quote', 'code', 'list', 'image', 'divider'].includes(b) ? b : 'text',
        ),
      };
  }
}

export function groupRows(e: Extract<CatalogEvent, { type: 'groupRows' }>) {
  const stored = groupIds(e.stored),
    current = groupIds(e.selected ?? stored);
  const rows: Group[] = e.tags.map((id) => {
    const active = id === '0' ? !current.length : current.includes(id);
    const toggle =
      id === '0' ? [] : active ? current.filter((t) => t !== id) : groupIds([...current, id]);
    return { id, active, toggle, editable: !!id && id !== '0' && !id.startsWith('-') };
  });
  const changed = stored.join(',') !== current.join(',');
  return {
    rows,
    memberGroup: e.tags.indexOf(e.tag),
    save: changed ? (current.length ? current : ['0']) : null,
  };
}
