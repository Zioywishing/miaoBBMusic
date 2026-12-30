import { ReactionJournal, type Reaction } from './reactions';
import { delivery, type View } from './receipts';
import { routes, type Dest } from '../router/routes';

type Field = 'comment' | 'dynamic' | 'video' | 'following' | 'season' | 'status';
export type Patch = {
  field: Field;
  id: string;
  value: boolean | number | null;
  previousStatus?: number | null;
  previousFollow?: boolean;
};
export type WriteInput = {
  op: 'begin';
  method: string;
  route: Dest;
  tab: string;
  posting: boolean;
  detail: boolean;
  action: string;
  mid: string;
  rpid: string;
  dynamicId: string;
  videoId: string;
  seasonId: string;
  liked: boolean;
  like: boolean;
  follow: boolean;
  status: number | null;
  wasLiked: boolean | null;
  wasFollowing: boolean | null;
  wasStatus: number | null;
};
type WriteEvent =
  | Reaction
  | WriteInput
  | { op: 'finish'; id: number; success: boolean; view: View }
  | { op: 'reset' }
  | { op: 'unchanged'; id: number };
type Change = { patch: Patch; undo: Patch };
function change(e: WriteInput): Change | null {
  const viewing = e.detail && (e.route === 'detail' || e.route === 'player');
  const toggle = (
    field: Field,
    id: string,
    value: boolean,
    previous?: boolean | null,
  ): Change | null =>
    !id || id === '0'
      ? null
      : { patch: { field, id, value }, undo: { field, id, value: previous ?? !value } };
  switch (e.method) {
    case 'comments.like':
      return toggle('comment', e.rpid, e.liked);
    case 'dynamic.like':
      return toggle('dynamic', e.dynamicId, e.like);
    case 'video.interact':
      if (e.action === 'follow' || e.action === 'unfollow')
        return toggle('following', e.mid, e.action === 'follow', e.wasFollowing);
      if (viewing && (e.action === 'like' || e.action === 'unlike'))
        return toggle('video', e.videoId, e.action === 'like', e.wasLiked);
      break;
    case 'pgc.follow':
      if (viewing) {
        const update = toggle('season', e.seasonId, e.follow, e.wasFollowing);
        if (update) update.undo.previousStatus = e.wasStatus;
        return update;
      }
      break;
    case 'pgc.followStatusUpdate':
    case 'pgc.updateFollowStatus':
      if (
        (viewing || (e.route === 'favorites' && e.tab === 'pgc')) &&
        e.seasonId !== '0' &&
        e.seasonId
      ) {
        return {
          patch: { field: 'status', id: e.seasonId, value: e.status },
          undo: {
            field: 'status',
            id: e.seasonId,
            value: e.wasStatus,
            previousFollow: e.wasFollowing ?? true,
          },
        };
      }
  }
  return null;
}

function service(e: WriteInput) {
  if (
    e.method === 'comments.post' &&
    (e.posting || ['detail', 'player', 'dynamic', 'comments'].includes(e.route))
  )
    return 'post';
  if (e.method === 'player.downloadBatch') return 'batch';
  if (e.method === 'downloads.start') return 'download';
  if (e.method === 'live.sendDanmaku') return 'chat';
  if (e.method === 'danmaku.send') return 'danmaku';
  if (['settings.', 'favorite.', 'auth.'].some((prefix) => e.method.startsWith(prefix)))
    return 'library';
  return routes[e.route] === 'library' ? 'library' : 'catalog';
}

// An account replacement invalidates the receipt, never the accepted write.
// The monotonically increasing id outlives both account and page lifetimes.
export function createWrites() {
  let serial = 0;
  let journal = new ReactionJournal();
  let failed: { id: number; undo: Patch } | undefined;
  let active: { id: number; method: string; action: string; undo: Patch | null } | undefined;
  return (e: WriteEvent) => {
    switch (e.op) {
      case 'reaction': {
        const receipt = e.phase === 'begin' ? active : failed;
        if (
          e.phase !== 'confirmed' &&
          (!receipt ||
            receipt.id !== e.id ||
            receipt.undo?.field !== e.field ||
            receipt.undo.id !== e.entity)
        ) {
          return e.rows.map(() => null);
        }
        return journal.project(e);
      }
      case 'reset':
        journal = new ReactionJournal();
        failed = undefined;
        active = undefined;
        return null;
      case 'unchanged':
        if (active?.id === e.id) active.undo = null;
        return null;
      case 'finish': {
        if (!active || active.id !== e.id) return { accepted: false };
        const { method, action, undo } = active;
        failed = !e.success && undo ? { id: e.id, undo } : undefined;
        if (!failed) journal = new ReactionJournal();
        active = undefined;
        return {
          accepted: true,
          optimistic: undo !== null,
          rollback: e.success ? null : undo,
          ...delivery(method, action, undo !== null, e.success, e.view),
        };
      }
      case 'begin': {
        if (active)
          return { kind: active.undo && active.method === e.method ? 'duplicate' : 'busy' };
        failed = undefined;
        journal = new ReactionJournal();
        const update = change(e);
        active = { method: e.method, action: e.action, id: ++serial, undo: update?.undo ?? null };
        return { kind: 'submit', id: active.id, patch: update?.patch ?? null, service: service(e) };
      }
    }
  };
}
