import { resultTemplate } from '../components/SearchResults';
import { searchTab, type Tab } from '../../../contracts/search';
export { searchTab };
import type { Filter } from '../../../contracts/filters';
import { videos, users, filters } from '../components/SearchFilters';
type Params = Record<string, unknown>;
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
  for (const row of filters) {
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
    card: resultTemplate(id),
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
    resetLabel: '重置筛选',
    resetEmptyLabel: '重置筛选条件',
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
    if (row.request) {
      const choice = selected(row, p);
      if (choice !== row.options[0][0]) Object.assign(payload, row.request(choice));
    } else payload[row.key] = p[row.key];
  }
  const filtered =
    tab.filters.some((row) => selected(row, p) !== row.options[0][0]) ||
    (tab.id === 'video' && (Number(p.tid) > 0 || Number(p.duration) > 0));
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
    active: tab.id,
  };
}
