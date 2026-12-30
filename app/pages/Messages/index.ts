import { channel, channels } from '../../stores/inbox';
import type { PageInput, Snapshot } from '../../contracts/sections';
import { access } from '../../features/library/Shelf';
import { scroll, type Plan } from '../../contracts/sections';
export function Messages(p: PageInput, s: Snapshot): Plan {
  const { gate, fallback } = access(p, s);
  if (fallback) return scroll({ kind: 'blocks' });
  if (gate)
    return scroll(
      { kind: 'shelf', widget: { kind: 'messageGate' }, gate: true, draft: false, maxWidth: 976 },
      { kind: 'gap', height: 16 },
    );
  const selected = channel(p.params?.tab);
  const tabs = channels.map(({ id, label }) => ({
    id,
    label,
    active: id === selected.id,
    dot: id !== selected.id && (p.inbox?.counts?.[id] ?? 0) > 0,
  }));
  const notice = p.inbox?.unsupported
    ? '暂不支持站内查看该类型内容的原评论，可点击头像查看对方空间'
    : null;
  return {
    ...scroll({
      kind: 'inbox',
      tabs,
      empty: selected.empty,
      system: selected.id === 'system',
      notice,
    }),
    pinned: 'messages',
    headerHeight: 44,
    spacing: 8,
  };
}

export { messagePrompt as model } from './model';
