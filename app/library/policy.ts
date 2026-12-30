// IDs, timestamps and counts arrive as decimal strings. Cursors and media
// metadata stay in the native result and are referenced by field or index.
export type Fields = Readonly<Record<string, unknown>>;
export const text = (v: unknown) => (typeof v === 'string' ? v.trim() : '');
const max = 18446744073709551615n;
export function uint(v: unknown) {
  const s = text(v);
  if (!/^\+?\d+$/.test(s)) return 0n;
  const n = BigInt(s);
  return n <= max ? n : 0n;
}
export function query(p: Fields) {
  return text(p.keyword) || text(p.query);
}
export function request(name: string, p: Fields, status: unknown) {
  const cloud = p.tab === 'cloud';
  const folder = uint(p.folderId) > 0n;
  const external =
    name === 'favorites' && cloud && p.readOnly === true && p.subscribed !== true && folder;
  const kind =
    name === 'favorites'
      ? cloud
        ? 'folders'
        : p.tab === 'timeline'
          ? 'timeline'
          : p.tab === 'pgc'
            ? 'followed'
            : 'local'
      : name === 'history'
        ? cloud
          ? query(p)
            ? 'search'
            : 'cursor'
          : 'history'
        : name;
  const auth =
    ['folders', 'followed', 'search', 'cursor', 'later', 'messages'].includes(kind) && !external;
  const snapshot = auth || kind === 'local' || kind === 'folders';
  if (snapshot && status === null) return { kind: 'snapshot' };
  const access = {
    status: auth ? status : null,
    external,
    gate: auth && status !== 'authenticated',
  };
  if (access.gate) return { kind: 'gate', access };
  const show = !text(p.pick) && !uint(p.srcFolderId);
  const list = !external && uint(p.page) <= 1n && !(p._keepFolders === true && folder && show);
  return {
    kind,
    list,
    access,
    show: external || show,
    external,
    picker: !!text(p.pick),
    signed: status === 'authenticated',
    keyword: query(p),
    business: typeof p.business === 'string' ? p.business : 'all',
    page: String(uint(p.page) || 1n),
    followType: String(uint(p.followType) || 1n),
    followStatus: String(uint(p.followStatus)),
    timelineType: String(uint(p.timelineType) || 1n),
    order: typeof p.order === 'string' ? p.order : 'mtime',
    recentLimit: 12,
  };
}

// The same predicate can be applied to an initial projection or compiled
// against cached native columns. Re-filtering sends no records through JS.
export function predicate(kind: string, p: Fields) {
  if (kind === 'history' && query(p))
    return {
      op: 'contains',
      keys: ['title', 'authorName', 'videoId'],
      term: query(p).toLowerCase(),
    } as const;
  if (kind === 'later' && (p.pending === true || p.filter === 'unwatched'))
    return { op: 'exclude', key: 'watched', value: true } as const;
  if (kind === 'downloads' && (p.tab === 'active' || p.tab === 'completed'))
    return {
      op: p.tab === 'active' ? 'exclude' : 'include',
      key: 'status',
      value: 'completed',
    } as const;
  return { op: 'all' } as const;
}

export function included(rule: ReturnType<typeof predicate>, item: Fields) {
  switch (rule.op) {
    case 'all':
      return true;
    case 'contains':
      return rule.keys.some((k) => text(item[k]).toLowerCase().includes(rule.term));
    case 'exclude':
      return item[rule.key] !== rule.value;
    case 'include':
      return item[rule.key] === rule.value;
  }
}

export function folderOrder(query: string, sort: string) {
  const columns =
    sort === 'author'
      ? ['author', 'title']
      : sort === 'title'
        ? ['title']
        : sort === 'duration'
          ? ['duration']
          : [];
  return { term: query.trim().toLowerCase(), columns, descending: sort === 'duration' };
}

export function local(
  name: string,
  from: Fields,
  to: Fields,
  items: boolean,
  days: boolean,
  tree: boolean,
) {
  if (name === 'favorites') {
    if (to.tab === 'timeline')
      return {
        kind: 'timeline',
        timelineType: String(uint(to.timelineType) || 1n),
        apply: days && (uint(from.timelineType) || 1n) === (uint(to.timelineType) || 1n),
        reset: false,
      };
    const viewing = (p: Fields) =>
      !text(p.pick) && !uint(p.srcFolderId) && (!p.tab || p.tab === 'local');
    return { kind: 'local', apply: tree && viewing(from) && viewing(to), reset: true };
  }
  return {
    kind: name,
    keyword: query(to),
    predicate: predicate(name, to),
    apply:
      items &&
      (name === 'later' ||
        name === 'downloads' ||
        (name === 'history' && from.tab !== 'cloud' && to.tab !== 'cloud')),
    reset: false,
  };
}

export function nextPage(p: Fields, more: boolean, changed: boolean, kind: string) {
  if (!more) return null;
  if (kind === 'cursor' || kind === 'history') return changed ? 'cursor' : null;
  const page = uint(p.page) || 1n;
  return page === max ? null : String(page + 1n);
}

export function daySelection(days: readonly Fields[], date: unknown) {
  const today = days.findIndex((d) => d.isToday === true);
  const selected = days.findIndex((d) => date != null && d.date === date);
  const start = Math.max(0, Math.min(today - 3, days.length - 7));
  return {
    index: selected < 0 ? Math.max(0, today) : selected,
    start,
    end: Math.min(days.length, start + 7),
  };
}

export function episode(i: Fields) {
  const ep = uint(i.epId),
    season = uint(i.seasonId);
  return {
    id: i.published === true && i.delayed !== true && ep ? 'ep' + ep : season ? 'ss' + season : '',
    order: String(uint(i.pubTs)),
  };
}

export function folderPolicy(p: Fields, f: Fields) {
  const id = uint(f.id),
    source = uint(p.srcFolderId);
  const created = f.ownership === 'created',
    subscribed = f.ownership === 'collected';
  const mode =
    !id || id === source
      ? 'skip'
      : source
        ? created
          ? 'transfer'
          : 'skip'
        : text(p.pick)
          ? created && typeof f.favState === 'boolean'
            ? 'pick'
            : 'skip'
          : subscribed
            ? 'unsubscribe'
            : created
              ? 'edit'
              : 'view';
  return {
    mode,
    readOnly: !created,
    subscribed,
    rename: created && f.isDefault !== true,
    checked: f.favState === true,
  };
}
export function resources(p: Fields, signed: boolean, subscribed: boolean, count: number) {
  const writable = signed && p.readOnly !== true && p.subscribed !== true;
  const subscription =
    !signed || writable || p.subscribed === true
      ? 'none'
      : subscribed
        ? 'unsubscribe'
        : 'subscribe';
  return {
    writable,
    subscription,
    importable: count > 0,
    empty: text(p.keyword) ? '没有匹配的视频' : '此收藏夹暂无视频',
  };
}
