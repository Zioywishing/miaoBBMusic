import { Show } from '@lim/signals-runtime';
import { feedPlan } from './query';
import { scroll, template, type WidgetTree, type Snapshot } from '../../contracts/sections';
function Feed(tree: WidgetTree) {
  return tree.group(
    tree.named('tiles'),
    Show({
      when: () => tree.items().some((entry) => entry.kind === 'rankingSummary'),
      children: () => tree.named('rankingSummary'),
    }),
    tree.named('tileGrid'),
    Show({
      when: () => tree.items().some((entry) => entry.kind === 'feedEnd'),
      children: () => tree.named('feedEnd'),
    }),
  );
}
export function feed(ranked: boolean, w: number, s: Snapshot) {
  const content = s.hasGrid ? 'grid' : s.pending || s.empty ? 'pending' : s.next ? 'next' : 'empty';
  const plan = s.feed ? feedPlan(s.feed) : undefined;
  const header = {
    plan,
    play: ranked && plan?.queue && (s.hasGrid || s.pending || s.empty) ? '播放榜单' : null,
    kind: 'tiles',
    ranked,
    gap: w <= 750 ? 16 : ranked ? 18 : 20,
    content,
    sentinel: ranked || s.next,
    end: !s.next,
    emptyHeight: ranked ? 224 : 256,
  } as const;
  return {
    [template]: Feed,
    ...scroll(
      header,
      ...(ranked ? [{ kind: 'rankingSummary' as const }] : []),
      { kind: 'tileGrid' },
      ...(content === 'grid' && !s.next
        ? [{ kind: 'feedEnd' as const, label: '已浏览全部内容' }]
        : []),
    ),
  };
}
