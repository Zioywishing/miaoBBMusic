import { scroll, type Snapshot } from '../../contracts/sections';
export function feed(ranked: boolean, w: number, s: Snapshot) {
  const content = s.hasGrid ? 'grid' : s.pending || s.empty ? 'pending' : s.next ? 'next' : 'empty';
  const header = {
    kind: 'tiles',
    ranked,
    gap: w <= 750 ? 16 : ranked ? 18 : 20,
    content,
    sentinel: ranked || s.next,
    end: !s.next,
    emptyHeight: ranked ? 224 : 256,
  } as const;
  return scroll(
    header,
    { kind: 'tileGrid' },
    ...(content === 'grid' && !s.next
      ? [{ kind: 'feedEnd' as const, label: '已浏览全部内容' }]
      : []),
  );
}
