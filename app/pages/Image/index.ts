import { photoControls } from '../../features/community/photo';
import { template, type PageInput, type WidgetTree } from '../../contracts/sections';
const viewer = (tree: WidgetTree) => tree.named('lightbox');
import { disclosures } from '../../features/community/disclosure';
import { scroll } from '../../contracts/sections';
export function Image(p: PageInput) {
  return {
    ...scroll({ kind: 'lightbox', controls: photoControls(p.w, !!p.coarse) }),
    [template]: viewer,
  };
}
export const model = () => disclosures('photo');
