import type { Tab, List } from '../../contracts/sections';
import { scroll, type Row, type PageInput, type Snapshot } from '../../contracts/sections';
import { request } from './policy';
export function access(p: PageInput, s: Snapshot) {
  const source = s.library;
  const policy = request(
    p.route,
    { ...p.params, folderId: source?.folderId ?? '0' },
    s.authenticated ? 'authenticated' : 'guest',
  ).access;
  return {
    fallback: source?.grid || (!p.loading && source?.missing && !source.login),
    gate: source?.login === true || policy?.gate === true,
    external: policy?.external === true,
  };
}
export function shelf(p: PageInput, s: Snapshot, body: List, width: number) {
  const { fallback, gate } = access(p, s);
  if (fallback) return scroll({ kind: 'blocks' });
  const history = p.route === 'history';
  const draft = !!p.params?.pick;
  const organize = s.library?.organize === true;
  const key = history ? 'history.top' : draft ? 'favorites.pick' : 'favorites.top';
  const current =
    p.route === 'later' ? 'later' : p.params?.tab === 'timeline' ? 'pgc' : p.params?.tab || 'local';
  const tabs: Tab[] = history
    ? [
        {
          id: 'local',
          label: '本地',
          target: 'history',
          source: '本地记录',
          active: current === 'local',
        },
        {
          id: 'cloud',
          label: 'B 站云端',
          target: 'history',
          tab: 'cloud',
          source: 'B 站云端历史',
          active: current === 'cloud',
        },
      ]
    : [
        ['local', '本地收藏'],
        ['cloud', 'B 站收藏'],
        ['later', '稍后再看'],
        ['pgc', '追番追剧'],
      ]
        .slice(0, draft ? 2 : 4)
        .map(([id, label]) => ({
          id: id!,
          label: label!,
          source: label!,
          active: id === current,
          target: id === 'later' ? 'later' : 'favorites',
          tab: id === 'later' ? undefined : id,
        }));
  const props = { kind: 'shelf', maxWidth: width, gate, draft } as const;
  const rows: Row[] = [];
  if (!organize)
    rows.push(
      { ...props, widget: { kind: 'libraryTabs', key, entries: tabs, font: 15 } },
      { kind: 'gap', height: 16 },
    );
  rows.push(
    { ...props, widget: body, motion: organize ? undefined : key },
    { kind: 'gap', height: 20 },
  );
  return scroll(...rows);
}
