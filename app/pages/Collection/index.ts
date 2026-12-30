import { disclosures } from '../../features/community/disclosure';
import { scroll } from '../../contracts/sections';
export function Collection() {
  return scroll({ kind: 'profileHeader' }, { kind: 'collectionVideos' });
}
export const model = () => disclosures('bio');
