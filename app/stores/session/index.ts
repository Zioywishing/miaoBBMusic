import { batch, computed, signal } from '@lim/signals-runtime';
import type { Fields } from '../../types/preferences';
import { Settings, type Origin } from '../settings';

type Stamp = { epoch: number; revision: number; read: number };
type Identity = { status: string; uid: string };
type Event =
  | { op: 'begin' }
  | { op: 'version' }
  | { op: 'rejected' | 'dismiss'; revision: string | null }
  | { op: 'next' }
  | { op: 'category'; category: string }
  | {
      op: 'boot' | 'login' | 'logout' | 'snapshot' | 'page';
      stamp?: Stamp;
      auth: Identity;
      settings?: Fields | null;
    }
  | { op: 'stage'; origin: Origin; patch: Fields }
  | { op: 'finish'; id: number; settings: Fields | null };

export function createSession(settings: Settings, onReset?: () => void) {
  const account = signal<Identity | undefined>(undefined);
  let rejected: string | null = null,
    dismissed: string | null = null;
  let epoch = 0,
    read = 0,
    accepted = 0;
  const stamp = (): Stamp => ({ epoch, revision: settings.revision, read });
  const state = () => {
    const values = settings.values;
    if (account()?.status === 'authenticated' && rejected && rejected !== dismissed)
      values.sessionExpired = true;
    return { stamp: stamp(), settings: values, policy: settings.policy };
  };
  const handle = (e: Event) => {
    const identity = account();
    switch (e.op) {
      case 'begin':
        read++;
        return stamp();
      case 'version':
        return stamp();
      case 'next':
        return settings.next();
      case 'rejected':
      case 'dismiss':
        rejected = e.revision;
        if (e.op === 'dismiss') dismissed = e.revision;
        return state();
      case 'category':
        return settings.stage({ kind: 'feed' }, { lastFeedCategory: e.category });
      case 'stage':
        settings.stage(e.origin, e.patch);
        return state();
      case 'finish': {
        const first = settings.finish(e.id, e.settings);
        if (!first) return { stale: true };
        return { ...state(), origin: first.origin, patch: first.patch };
      }
    }
    if (e.stamp && (e.stamp.epoch !== epoch || e.stamp.read < accepted || e.stamp.read !== read))
      return { stale: true };
    // QR polling can show an account preview without completing a login.
    if (e.op === 'page' && !e.settings) return { ...state(), preview: true };
    const changed =
      identity !== undefined &&
      (e.op === 'logout' || identity.status !== e.auth.status || identity.uid !== e.auth.uid);
    const revision = e.stamp?.revision ?? settings.revision;
    if (e.stamp) accepted = e.stamp.read;
    account({ ...e.auth });
    const observed = e.settings && settings.replace(e.settings, revision);
    if (changed) {
      onReset?.();
      epoch++;
      settings.invalidate(e.settings);
      dismissed = null;
      rejected = null;
    }
    return {
      ...state(),
      changed,
      refresh: changed && !observed,
      reload: changed && e.op === 'snapshot',
      redirect: e.op === 'login' && e.auth.status === 'authenticated' ? 'search' : null,
    };
  };
  return Object.assign((event: Event) => batch(() => handle(event)), {
    account: computed(() => account() && Object.freeze({ ...account()! })),
  });
}
