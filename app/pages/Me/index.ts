import { untrack, type Accessor, type LimChild, type Scope } from '@lim/signals-runtime';
import type { InteractionRegistry } from '@lim/signals-widgets';
import { normalizeLoadFailure } from '../../contracts/loadFailure';
import type { PageInput } from '../../contracts/sections';
import type { DomainStores } from '../../stores/domains';
import type { MeSyncInput } from '../../stores/me';
import { readPageFrame } from '../../utils/collections';
import { MeView } from './view';

export type MePageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface MePageContext {
  readonly address: Accessor<MePageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly stores: Pick<DomainStores, 'me'>;
}

export interface MountedMePage {
  readonly node: LimChild;
  readonly sync: (address: MePageAddress) => void;
}

function toMeStoreInput(address: MePageAddress): MeSyncInput {
  const s = address.snapshot;
  return {
    authenticated: s?.authenticated === true,
    userId: s?.userId ?? '0',
    empty: s?.empty ?? true,
    pending: s?.pending ?? address.loading,
    me: s?.me,
    loadFailure: normalizeLoadFailure(address.loadFailure),
  };
}

export function mountMePage(scope: Scope, ctx: MePageContext): MountedMePage {
  const store = ctx.stores.me;
  store.sync(toMeStoreInput(untrack(ctx.address)));
  const node = MeView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readPageFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: MePageAddress) {
      store.sync(toMeStoreInput(address));
    },
  };
}
