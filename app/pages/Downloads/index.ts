import type { PageInput, Snapshot } from '../../contracts/sections';
import { access } from '../../features/library/Shelf';
import { scroll } from '../../contracts/sections';
export function Downloads(p: PageInput, s: Snapshot) {
  return access(p, s).fallback
    ? scroll({ kind: 'blocks' })
    : scroll({ kind: 'shelf', widget: { kind: 'downloads' }, gate: false, draft: false });
}
