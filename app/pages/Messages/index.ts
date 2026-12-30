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
  return { ...scroll({ kind: 'inbox' }), pinned: 'messages', headerHeight: 44, spacing: 8 };
}

export { messagePrompt as model } from './model';
