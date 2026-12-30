import { For, Show } from '@lim/signals-runtime';
import { template, type WidgetTree } from '../../contracts/sections';

function ShelfContents(tree: WidgetTree) {
  return Show({
    when: () =>
      tree.items().length
        ? tree.items()[0]!.kind === 'libraryTabs'
          ? 'tabs'
          : 'organize'
        : undefined,
    keyed: true,
    children: (_, mode) => {
      const header = mode() === 'tabs';
      return tree.group(
        header ? tree.group(tree.named('libraryTabs'), tree.named('gap')) : null,
        For({
          each: () => tree.items().slice(header ? 2 : 0),
          key: (entry) => entry.key,
          children: (_, entry) => tree.widget(entry().key),
        }),
      );
    },
  });
}
import type { Tab, List } from '../../contracts/sections';
import { scroll, type Row, type PageInput, type Snapshot } from '../../contracts/sections';
import { request } from './policy';
export function queueTools(visible: boolean) {
  return visible ? { play: '播放全部', enqueue: '加入队列' } : null;
}
export function access(p: PageInput, s: Snapshot) {
  const source = s.library;
  const policy = request(
    p.route,
    { ...p.params, folderId: source?.folderId ?? '0' },
    s.authenticated ? 'authenticated' : 'guest',
  ).access;
  return {
    fallback: !p.loading && source?.missing && !source.login,
    gate: source?.login === true || policy?.gate === true,
    external: policy?.external === true,
  };
}
export function shelf(p: PageInput, s: Snapshot, body: List | List[], width: number) {
  const { fallback, gate } = access(p, s);
  if (fallback) return { ...scroll(), [template]: ShelfContents };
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
          resetPicker: false,
          active: current === 'local',
        },
        {
          id: 'cloud',
          label: 'B 站云端',
          target: 'history',
          tab: 'cloud',
          resetPicker: false,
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
          resetPicker: p.route === 'favorites' && !draft && (id === 'local' || id === 'cloud'),
          active: id === current,
          target: id === 'later' ? 'later' : 'favorites',
          tab: id === 'later' || (id === 'local' && p.route === 'favorites') ? undefined : id,
        }));
  const props = { kind: 'shelf', maxWidth: width, gate, draft } as const;
  const rows: Row[] = [];
  if (!organize)
    rows.push(
      { ...props, widget: { kind: 'libraryTabs', key, entries: tabs, font: 15 } },
      { kind: 'gap', height: 16 },
    );
  for (const widget of Array.isArray(body) ? body : [body])
    rows.push({ ...props, widget, motion: organize ? undefined : key });
  rows.push({ kind: 'gap', height: 20 });
  return { ...scroll(...rows), [template]: ShelfContents };
}
