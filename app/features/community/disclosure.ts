import { bindControls } from '../../composables/useControls';
import { computed, signal } from '@lim/signals-runtime';

import type { CommunityIntent, Key } from '../../contracts/controls';
export function createDisclosures() {
  const expanded = signal<ReadonlyMap<string, boolean>>(new Map());
  const tags = signal<readonly Key[] | null | undefined>(undefined);
  const bio = signal<boolean | undefined>(undefined);
  const description = signal<boolean | undefined>(undefined);
  const bottom = signal<boolean | undefined>(undefined);
  const photo = signal<number | undefined>(undefined);
  function apply(e: CommunityIntent) {
    switch (e.kind) {
      case 'expandPost':
        expanded(new Map(expanded()).set(e.id, e.open));
        break;
      case 'tagSelection':
        tags(e.ids);
        break;
      case 'description':
        description(e.open);
        break;
      case 'bio':
        bio(e.open);
        break;
      case 'chatBottom':
        bottom(e.open);
        break;
      case 'photo':
        photo(e.index);
        break;
    }
  }
  return {
    apply,
    view: computed(() => ({
      _bio: bio(),
      _description: description(),
      _chatBottom: bottom(),
      index: photo(),
      selectedTagIds: tags(),
      ...Object.fromEntries(Array.from(expanded(), ([id, value]) => ['_expanded_' + id, value])),
    })),
  };
}
export function disclosures(...keys: CommunityIntent['kind'][]) {
  const model = createDisclosures();
  return bindControls(keys, model.apply, model.view);
}
