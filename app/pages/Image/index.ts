import { disclosures } from '../../features/community/disclosure';
import { scroll } from '../../contracts/sections';
export function Image() {
  return scroll({ kind: 'lightbox' });
}
export const model = () => disclosures('photo');
