import { batch, computed, signal } from '@lim/signals-runtime';
import type { Fields } from '../../types/preferences';
import { Settings, emptyPresentation, type Origin } from '../settings';

type Stamp = { epoch: number; revision: number; read: number };
type Identity = { status: string; uid: string };
type Event =
  | { op: 'begin' }
  | { op: 'display'; defaults?: boolean }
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
  const rejection = signal<{
    revision: string | null;
    dismissed: string | null;
    id: number;
    epoch: number;
  }>({ revision: null, dismissed: null, id: 0, epoch: 0 });
  const expiration = computed(() => {
    const r = rejection();
    const expired =
      account()?.status === 'authenticated' && r.revision !== null && r.revision !== r.dismissed;
    return Object.freeze({ epoch: r.epoch, revision: r.id, expired });
  });
  let epoch = 0,
    read = 0,
    accepted = 0;
  const stamp = (): Stamp => ({ epoch, revision: settings.revision, read });
  const state = () => {
    const values = settings.values;
    if (expiration().expired) values.sessionExpired = true;
    return {
      stamp: stamp(),
      settings: values,
      display: settings.display(),
      policy: settings.policy,
    };
  };
  const handle = (e: Event) => {
    const identity = account();
    switch (e.op) {
      case 'display':
        return e.defaults ? emptyPresentation : settings.display();
      case 'begin':
        read++;
        return stamp();
      case 'version':
        return stamp();
      case 'next':
        return settings.next();
      case 'rejected':
      case 'dismiss': {
        const prev = rejection();
        rejection({
          revision: e.revision,
          dismissed:
            e.op === 'dismiss' && prev.revision === e.revision ? e.revision : prev.dismissed,
          epoch,
          id: prev.id + Number(prev.revision !== e.revision),
        });
        // A press on the old notification must never acknowledge a rejection
        // the host received between pointer-down and delivery of the action.
        return { ...state(), rebindBanner: prev.revision !== e.revision && expiration().expired };
      }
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
      rejection({ revision: null, dismissed: null, id: rejection().id, epoch });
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
    expiration,
    account: computed(() => account() && Object.freeze({ ...account()! })),
  });
}
