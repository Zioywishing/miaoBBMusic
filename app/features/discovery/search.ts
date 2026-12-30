type Params = Record<string, unknown>;
type Choice = readonly [string, string];
type Filter = {
  rail: string;
  key: string;
  label: string;
  options: readonly [Choice, ...Choice[]];
  selectedOnly?: string;
};

const videos: Filter[] = [
  {
    rail: 'search.sort',
    key: 'order',
    label: '排序',
    options: [
      ['totalrank', '综合'],
      ['click', '最多播放'],
      ['pubdate', '最新发布'],
      ['dm', '最多弹幕'],
      ['stow', '最多收藏'],
    ],
  },
  {
    rail: 'search.duration',
    key: 'duration',
    label: '时长',
    options: [
      ['0', '全部'],
      ['1', '10分钟内'],
      ['2', '10-30分钟'],
      ['3', '30-60分钟'],
      ['4', '60分钟以上'],
    ],
  },
  {
    rail: 'search.pubtime',
    key: 'pubtimeRange',
    label: '时间',
    options: [
      ['all', '全部时间'],
      ['1d', '一天内'],
      ['7d', '一周内'],
      ['180d', '半年内'],
    ],
  },
  {
    rail: 'search.tid',
    key: 'tid',
    label: '分区',
    options: [
      ['0', '全部'],
      ['1', '动画'],
      ['4', '游戏'],
      ['36', '知识'],
      ['188', '科技'],
      ['3', '音乐'],
      ['160', '生活'],
      ['211', '美食'],
      ['181', '影视'],
      ['177', '纪录片'],
      ['119', '鬼畜'],
      ['129', '舞蹈'],
      ['234', '运动'],
      ['223', '汽车'],
    ],
  },
];
const users: Filter[] = [
  {
    rail: 'search.userOrder',
    key: 'order',
    label: '排序',
    options: [
      ['default', '默认排序'],
      ['fans', '粉丝数最多'],
      ['level', '等级最高'],
    ],
  },
  {
    rail: 'search.userType',
    key: 'userType',
    label: '身份',
    selectedOnly: '2',
    options: [
      ['0', '全部'],
      ['1', 'UP 主'],
      ['2', '普通用户'],
      ['3', '认证用户'],
    ],
  },
];

const tabs = [
  {
    id: 'video',
    label: '视频',
    method: 'videos',
    busy: '搜索中…',
    unit: '个结果',
    empty: '没有找到相关视频',
    filters: videos,
  },
  {
    id: 'bangumi',
    label: '番剧',
    method: 'pgc',
    busy: '搜索番剧中…',
    unit: '部番剧',
    empty: '没有找到相关番剧',
    filters: [],
  },
  {
    id: 'ft',
    label: '影视',
    method: 'pgc',
    busy: '搜索影视中…',
    unit: '部影视',
    empty: '没有找到相关影视',
    filters: [],
  },
  {
    id: 'live',
    label: '直播',
    method: 'live',
    busy: '搜索直播间中…',
    unit: '个直播间',
    empty: '没有找到相关直播间',
    filters: [],
  },
  {
    id: 'user',
    label: 'UP 主',
    method: 'users',
    busy: '搜索 UP 主中…',
    unit: '位 UP 主',
    empty: '没有找到相关 UP 主',
    filters: users,
  },
] as const;
type Tab = (typeof tabs)[number]['id'];

export function searchTab(params: Params | null): Tab {
  const value = typeof params?.tab === 'string' ? params.tab.trim() : '';
  if (value === 'users') return 'user';
  return tabs.find((tab) => tab.id === value)?.id ?? 'video';
}

function activeTab(params: Params) {
  const id = searchTab(params);
  return tabs.find((tab) => tab.id === id) ?? tabs[0];
}

function selected(row: Filter, params: Params) {
  const value = String(params[row.key] ?? '').trim();
  return row.options.find(([id]) => value === id)?.[0] ?? row.options[0][0];
}

// A new target only carries durable filters. Cursor, suggestion state and the
// original text stay native. The host binds the selected text after dispatch.
function target(p: Params, tab: Tab, same: boolean) {
  const next: Params = { tab, literal: true, _skipHistory: same };
  for (const row of [...videos, ...users]) {
    if (row.key !== 'order' && p[row.key] != null) next[row.key] = p[row.key];
  }
  if (p.filterOpen === true) next.filterOpen = true;
  const current = searchTab(p);
  for (const kind of ['video', 'user'] as const) {
    const saved = kind === 'user' ? '_userOrder' : '_videoOrder';
    const order = current === kind ? p.order : p[saved];
    if (typeof order === 'string') next[tab === kind ? 'order' : saved] = order;
  }
  return next;
}

export function controls(p: Params) {
  const { id, filters, unit, busy, empty } = activeTab(p);
  const current = target(p, id, true);
  const reset = { ...current };
  let filtered = false;
  const rows = filters.map((row) => {
    delete reset[row.key];
    const choice = selected(row, p);
    const first = row.options[0][0];
    if (choice !== first) filtered = true;
    const options = row.options.map(([value, label]) => {
      const params = { ...current };
      if (value === first) delete params[row.key];
      else params[row.key] = /^\d+$/.test(value) ? Number(value) : value;
      return {
        label,
        active: value === choice,
        params,
        visible: value !== row.selectedOnly || choice === value,
      };
    });
    return { rail: row.rail, label: row.label, options };
  });
  return {
    active: id,
    unit,
    busy,
    empty: id === 'user' && filtered ? '当前筛选条件下没有找到相关 UP 主' : empty,
    tabs: tabs.map((tab) => ({
      label: tab.label,
      active: tab.id === id,
      params: target(p, tab.id, true),
    })),
    rows,
    reset: filtered ? reset : null,
    open: filters.length > 0 && p.filterOpen === true,
    keyword: target(p, id, false),
    repeat: current,
  };
}

type Term = 'empty' | 'same' | 'new';
export type Submission = {
  type: 'submit';
  params: Params;
  draft: Term;
  suggestion: Term | null;
  jump: 'direct' | 'bare' | null;
  palette?: boolean;
};

export function submit(input: Submission) {
  if (input.palette) return { source: input.jump ? 'push' : 'none' };
  if (input.jump === 'direct') return { source: 'jump' };
  const suggest = input.jump === null && input.suggestion !== null;
  const term = suggest ? input.suggestion : input.draft;
  if (term === 'empty') return { source: 'none' };
  return {
    source: suggest ? 'suggestion' : 'draft',
    params: target(input.params, searchTab(input.params), term === 'same'),
  };
}

export type SearchInput = {
  type: 'search';
  params: Params;
  hasQuery: boolean;
  hasSuggest: boolean;
  link: boolean;
  showHistory: boolean;
  showDiscovery: boolean;
};

export function searchPlan(input: SearchInput) {
  const { params: p, showDiscovery, showHistory } = input;
  if (!input.hasQuery) {
    return {
      kind: 'idle',
      showDiscovery,
      suggest: input.hasSuggest,
      history: !input.hasSuggest && showHistory,
      hot: !input.hasSuggest && showDiscovery,
      edit: p.edit === true,
      keyword: target(p, searchTab(p), false),
    };
  }
  if (p.literal !== true && input.link)
    return { kind: 'link', showDiscovery, keyword: target(p, searchTab(p), false) };
  const tab = activeTab(p);
  const payload: Params = {};
  if (p.page != null) payload.page = p.page;
  if (tab.method === 'pgc') payload.searchType = tab.id;
  for (const row of tab.filters) {
    if (p[row.key] == null) continue;
    if (row.key === 'order' && !row.options.some(([value]) => value === p.order)) continue;
    payload[row.key] = p[row.key];
  }
  const view = controls(p);
  const filtered =
    view.reset !== null || (tab.id === 'video' && (Number(p.tid) > 0 || Number(p.duration) > 0));
  const record =
    Number(p.page ?? 1) <= 1 &&
    (typeof p._skipHistory === 'boolean' ? !p._skipHistory : tab.id === 'video' && !filtered);
  return {
    kind: 'results',
    showDiscovery,
    method: tab.method,
    payload,
    record,
    cursor: tab.method === 'videos' || tab.method === 'users',
    view,
  };
}
