import { template, type WidgetTree } from '../../contracts/sections';
const viewer = (tree: WidgetTree) => tree.named('lightbox');
import { disclosures } from '../../features/community/disclosure';
import { scroll } from '../../contracts/sections';
export function Image() {
  return { ...scroll({ kind: 'lightbox' }), [template]: viewer };
}
export const model = () => disclosures('photo');
