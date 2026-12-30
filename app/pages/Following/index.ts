import { disclosures } from '../../features/community/disclosure';
import { scroll, type PageInput, type Snapshot, type Plan } from '../../contracts/sections';
import { compact } from '../../theme/metrics';
export function Following(p: PageInput, s: Snapshot): Plan {
  if (!s.authenticated && (s.community?.known || s.community?.prompt))
    return scroll({ kind: 'feedGate' });
  const small = compact(p.w);
  const spacing = small ? 16 : 18.390625;
  const strip = s.community?.upStrip ? 8.78125 + (small ? 44 : 48) + 6.390625 + 24 : 0;
  return {
    ...scroll({ kind: 'activity' }),
    pinned: 'creators',
    headerHeight: strip + spacing + 44,
    spacing,
  };
}
export const model = () => disclosures('expandPost');
