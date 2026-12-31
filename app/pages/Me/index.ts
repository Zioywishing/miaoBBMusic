import { untrack, type Accessor, type LimChild, type Scope } from '@lim/signals-runtime';
import type { InteractionRegistry } from '@lim/signals-widgets';
import { normalizeLoadFailure } from '../../contracts/loadFailure';
import {
  scroll,
  template,
  type PageInput,
  type Plan,
  type Snapshot,
} from '../../contracts/sections';
import { emitUiIntent } from '../../native/uiIntents';
import { createMeStore, type MeSyncInput } from '../../stores/me';
import { MeView, type MeFrame } from './view';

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

function readFrame(address: MePageAddress): MeFrame {
  const f = address.snapshot?.frame;
  if (f !== undefined) {
    return {
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      top: f.top,
      bottom: f.bottom,
    };
  }
  return {
    x: 16,
    y: address.top,
    width: Math.max(1, address.w - 32),
    height: Math.max(1, address.h - address.top),
    top: 0,
    bottom: address.bottom + address.mini,
  };
}

export function mountMePage(scope: Scope, ctx: MePageContext): MountedMePage {
  const initial = untrack(ctx.address);
  const store = createMeStore(emitUiIntent, toMeStoreInput(initial));
  const node = MeView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readFrame(ctx.address()),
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

export function Me(_input: PageInput, _state: Snapshot): Plan {
  return { ...scroll(), [template]: () => null };
}
