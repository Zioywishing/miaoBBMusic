import { disclosures } from '../../features/community/disclosure';
import { scroll, type PageInput } from '../../contracts/sections';
export function Space({ params: p }: PageInput) {
  if (p?.tab === 'followers' || p?.tab === 'followings') return scroll({ kind: 'relations' });
  return scroll({ kind: 'profileHeader' }, { kind: 'profileFeed' });
}
export const model = () => disclosures('bio', 'expandPost');
