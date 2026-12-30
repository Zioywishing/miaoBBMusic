import { template, type WidgetTree } from '../../contracts/sections';
function CollectionGrid(tree: WidgetTree) {
  return tree.group(
    tree.named('profileHeader'),
    tree.named('profileTabs'),
    tree.named('collectionVideos'),
  );
}
import { disclosures } from '../../features/community/disclosure';
import { scroll } from '../../contracts/sections';
export function Collection() {
  return {
    ...scroll({ kind: 'profileHeader' }, { kind: 'profileTabs' }, { kind: 'collectionVideos' }),
    [template]: CollectionGrid,
  };
}
export const model = () => disclosures('bio');
