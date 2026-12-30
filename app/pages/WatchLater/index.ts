import type { PageInput, Snapshot } from '../../contracts/sections';
import { shelf } from '../../features/library/Shelf';
export function WatchLater(p: PageInput, s: Snapshot) {
  return shelf(p, s, { kind: 'watchLater' }, 1248);
}
