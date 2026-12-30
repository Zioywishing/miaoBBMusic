import { Guest } from './components/Guest';
import { Show } from '@lim/signals-runtime';
import { template, type WidgetTree, type Row } from '../../contracts/sections';
import { compact } from '../../theme/metrics';
import { channel, channels } from '../../stores/inbox';
import type { PageInput, Snapshot } from '../../contracts/sections';
import { access } from '../../features/library/Shelf';
import { scroll, type Plan } from '../../contracts/sections';
function MessageCenter(tree: WidgetTree) {
  return Show({
    when: () => tree.items()[0]?.kind,
    keyed: true,
    children: (scope, first) =>
      first() === 'messageGate'
        ? tree.group(Guest(scope, tree), tree.named('gap'))
        : tree.group(
            tree.named('gap'),
            Show({
              when: () => tree.items().some((e) => e.kind === 'messageNotice'),
              children: () => tree.named('messageNotice'),
            }),
            tree.named('inbox'),
          ),
  });
}
export function Messages(p: PageInput, s: Snapshot): Plan {
  const { gate, fallback } = access(p, s);
  if (fallback) return { ...scroll(), [template]: MessageCenter };
  const control = compact(p.w) || p.coarse ? 44 : 36;
  if (gate)
    return {
      ...scroll(
        {
          kind: 'messageGate',
          control,
          body: 32 + 13.6 + (compact(p.w) ? 0 : 31.2 + 13.6) + 20.64 + 13.6 + control,
          title: compact(p.w) ? null : '消息中心',
          hint: '登录后查看 B 站回复、@ 与点赞通知',
          label: '去登录',
          dest: 'login',
        },
        { kind: 'gap', height: 16 },
      ),
      [template]: MessageCenter,
    };
  const selected = channel(p.params?.tab);
  const tabs = channels.map(({ id, label }) => ({
    id,
    label,
    active: id === selected.id,
    dot: id !== selected.id && (p.inbox?.counts?.[id] ?? 0) > 0,
  }));
  const headerHeight = 44,
    spacing = 8;
  const rows: Row[] = [{ kind: 'gap', height: headerHeight + spacing }];
  if (p.inbox?.unsupported)
    rows.push({
      kind: 'messageNotice',
      text: '暂不支持站内查看该类型内容的原评论，可点击头像查看对方空间',
    });
  rows.push({
    kind: 'inbox',
    tabs,
    empty: selected.empty,
    system: selected.id === 'system',
    mode: s.library?.records ? 'items' : p.loading ? 'skeleton' : 'empty',
    footer: '已浏览全部消息',
  });
  return {
    ...scroll(...rows),
    [template]: MessageCenter,
    pinned: 'messages',
    headerHeight,
    spacing,
  };
}

export { messagePrompt as model } from './model';
