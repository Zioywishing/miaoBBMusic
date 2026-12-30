import type { PageInput, Snapshot } from '../../contracts/sections';
import { shelf } from '../../features/library/Shelf';
export function History(p: PageInput, s: Snapshot) {
  return shelf(p, s, { kind: 'history' }, p.params?.tab === 'cloud' ? 1248 : 976);
}
