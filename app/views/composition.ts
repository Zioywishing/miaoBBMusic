import { title, preferenceRows, type Group } from './preferences';
import type { ShellState } from '../shell';
import type { Dest } from '../router/routes';
import { canonical, numberKey } from '../router/routes';

export interface Snapshot {
  empty: boolean;
  hasGrid: boolean;
  next: boolean;
  pending: boolean;
  authenticated: boolean;
  userId: string;
}
type Link = { dest: Dest; label: string };
type Row =
  | { kind: 'profile'; guest: boolean; title: string; caption: string; height: number; mid: string }
  | { kind: 'shortcuts' | 'links'; items: Link[] }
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
  | { kind: 'preferences'; group: Group }
  | {
      kind:
        | 'searchField'
        | 'inbox'
        | 'library'
        | 'loginQr'
        | 'extensions'
        | 'activity'
        | 'community'
        | 'blocks';
    };

const shortcuts: Link[] = [
  { dest: 'history', label: '历史' },
  { dest: 'favorites', label: '收藏' },
  { dest: 'later', label: '稍后再看' },
  { dest: 'downloads', label: '离线缓存' },
];
const settings: Link[] = [
  { dest: 'plugins', label: '插件管理' },
  { dest: 'settings', label: '设置' },
];

function profile(width: number, state: Snapshot): Row[] {
  const phone = width <= 750;
  const gap: Row = { kind: 'gap', height: width >= 1280 ? 32 : 24 };
  const guest = !state.authenticated;
  const rows: Row[] = [
    { kind: 'gap', height: phone ? 12 : 16 },
    {
      kind: 'profile',
      guest,
      title: guest ? '登录' : '我的账号',
      caption: guest ? '登录后同步观看记录和收藏' : '查看个人主页',
      height: phone ? 64 : 72,
      mid: guest ? '0' : numberKey(state.userId),
    },
    gap,
    { kind: 'shortcuts', items: shortcuts },
    gap,
  ];
  if (!state.empty || state.pending)
    rows.push({ kind: 'recent', pending: state.empty, columns: width < 1280 ? 4 : 5 }, gap);
  rows.push({ kind: 'links', items: settings });
  return rows;
}

type Plan = {
  surface: 'scroll' | 'stage' | 'stream' | 'discussion';
  keyboard?: boolean;
  pinned?: 'creators' | 'messages';
  spacing?: number;
  rows: Row[];
};
const scroll = (...rows: Row[]): Plan => ({ surface: 'scroll', rows });
const plans: Record<Exclude<Dest, 'article'>, (shell: ShellState, s: Snapshot) => Plan> = {
  home: ({ w }, s) => feed(false, w, s),
  ranking: ({ w }, s) => feed(true, w, s),
  search: () => ({ ...scroll({ kind: 'searchField' }), keyboard: true }),
  me: ({ w }, s) => scroll(...profile(w, s)),
  messages: () => ({ ...scroll({ kind: 'inbox' }), pinned: 'messages', spacing: 8 }),
  following: ({ w }) => ({
    ...scroll({ kind: 'activity' }),
    pinned: 'creators',
    spacing: w <= 750 ? 16 : 18.390625,
  }),
  favorites: () => scroll({ kind: 'library' }),
  later: () => scroll({ kind: 'library' }),
  downloads: () => scroll({ kind: 'library' }),
  history: () => scroll({ kind: 'library' }),
  settings: ({ w, params }) =>
    scroll(
      { kind: 'gap', height: w <= 600 ? 4 : 12 },
      { kind: 'preferences', group: preferenceRows(params) },
      { kind: 'gap', height: 24 },
    ),
  login: () => scroll({ kind: 'loginQr' }),
  plugins: () => scroll({ kind: 'extensions' }),
  plugin: ({ params }) => (params?.extension === true ? scroll({ kind: 'extensions' }) : scroll()),
  live: ({ params }) =>
    Number(params?.roomId) > 0 ? { surface: 'stream', rows: [] } : scroll({ kind: 'community' }),
  space: () => scroll({ kind: 'community' }),
  groups: () => scroll({ kind: 'community' }),
  collection: () => scroll({ kind: 'community' }),
  detail: () => ({ surface: 'stage', rows: [] }),
  player: () => ({ surface: 'stage', rows: [] }),
  dynamic: () => ({ surface: 'discussion', rows: [] }),
  comments: () => ({ surface: 'discussion', rows: [] }),
  image: () => scroll({ kind: 'blocks' }),
};
function feed(ranked: boolean, w: number, s: Snapshot) {
  const content = s.hasGrid ? 'grid' : s.pending || s.empty ? 'pending' : s.next ? 'next' : 'empty';
  return scroll({
    kind: 'tiles',
    ranked,
    gap: w <= 750 ? 16 : ranked ? 18 : 20,
    content,
    sentinel: ranked || s.next,
    end: !s.next,
    emptyHeight: ranked ? 224 : 256,
  });
}
export function compose(state: ShellState) {
  const route = canonical(state.route as Dest) as keyof typeof plans;
  if (!Object.hasOwnProperty.call(plans, route)) throw new Error('Unknown view');
  const plan = plans[route](
    state,
    state.snapshot ?? {
      empty: true,
      hasGrid: false,
      next: false,
      pending: state.loading,
      authenticated: false,
      userId: '0',
    },
  );
  return {
    ...plan,
    title: title(state),
    fade: plan.surface === 'scroll' && (!plan.keyboard || state.params?.searchResults === true),
  };
}
