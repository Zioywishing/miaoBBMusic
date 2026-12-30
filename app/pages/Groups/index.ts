import { Show } from '@lim/signals-runtime';
import { template, type WidgetTree } from '../../contracts/sections';

function Members(tree: WidgetTree) {
  return [
    tree.named('errors'),
    Show({
      when: () => {
        const item = tree.items()[1]?.row;
        return item?.kind === 'groupList' ? item.mode : null;
      },
      keyed: true,
      children: () => tree.named('groupList'),
    }),
  ];
}
import { disclosures } from '../../features/community/disclosure';
import { scroll, type PageInput, type Snapshot } from '../../contracts/sections';
export function Groups(_: PageInput, s: Snapshot) {
  const mode = s.community?.mid ? 'assign' : s.community?.tag ? 'members' : 'groups';
  return {
    ...scroll({ kind: 'errors' }, { kind: 'groupList', mode, width: 760 }),
    [template]: Members,
  };
}
export const model = () => disclosures('tagSelection');
