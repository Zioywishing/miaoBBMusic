import { createTracks } from './tracks';
import { createQueueEvent } from '../queue';
import type { Settings } from '../settings';

type Media = { video: string; part: string } | { room: string };
type Intent =
  | { op: 'match' | 'play'; target: Media; resume: boolean }
  | { op: 'stop' }
  | { op: 'resolved'; epoch: number; video: string; part: string }
  | { op: 'room'; room: string; short: string; available: boolean };
function same(a: Media | undefined, b: Media) {
  return (
    !!a &&
    ('room' in b
      ? 'room' in a && a.room === b.room
      : 'video' in a && a.video === b.video && a.part === b.part)
  );
}

// The intent outlives its detail page. Controller commands use this same
// epoch, while native decoder request IDs guard the actual playback resources.
export function createPlayer(settings: Settings, changed?: () => void) {
  const queue = createQueueEvent(settings);
  const tracks = createTracks();
  let current: Media | undefined;
  let epoch = 0;
  function player(e: Intent) {
    switch (e.op) {
      case 'match':
        return same(current, e.target);
      case 'play': {
        const target = e.target;
        if ('video' in target && !target.part)
          return { action: 'resolve', epoch, same: false, resume: false };
        const unchanged = same(current, target);
        const restart = !unchanged || 'room' in target;
        if (restart) {
          epoch++;
          changed?.();
        }
        current = target;
        return {
          action: restart ? 'start' : 'replay',
          epoch,
          same: unchanged,
          resume: restart && e.resume && 'video' in target,
        };
      }
      case 'resolved':
        if (
          e.epoch !== epoch ||
          !current ||
          !('video' in current) ||
          e.video !== current.video ||
          !e.part
        )
          return null;
        if (current.part !== e.part) {
          current = { video: e.video, part: e.part };
          epoch++;
          changed?.();
        }
        return { epoch };
      case 'room': {
        const match =
          current &&
          'room' in current &&
          (current.room === e.room || (e.short !== '0' && current.room === e.short));
        if (match && e.available && e.room !== '0') current = { room: e.room };
        return match ? (e.available ? 'update' : 'stop') : e.available ? 'start' : 'ignore';
      }
      case 'stop':
        changed?.();
        current = undefined;
        return { epoch: ++epoch };
    }
  }
  return { player, tracks, queue };
}
