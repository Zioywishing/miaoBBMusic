import { disclosures } from '../../features/community/disclosure';
import { scroll, type PageInput, type Snapshot } from '../../contracts/sections';
export function Groups(_: PageInput, s: Snapshot) {
  const mode = s.community?.mid ? 'assign' : s.community?.tag ? 'members' : 'groups';
  return scroll({ kind: 'errors' }, { kind: 'groupList', mode, width: 760 });
}
export const model = () => disclosures('tagSelection');
