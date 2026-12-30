import { Relations, type RelationEvent, detailReceipt, type DetailReceipt } from './relations';
import { ReactionJournal, type Reaction } from './reactions';
import { delivery, type View } from './receipts';
import { routes, type Dest } from '../../router/routes';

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
  | RelationEvent
  | DetailReceipt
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

const interactions = new Map(
  Object.entries({
    like: '已点赞',
    unlike: '已取消点赞',
    coin: '已投币',
    triple: '已一键三连',
    follow: '已关注',
    unfollow: '已取消关注',
  }),
);
const completion = new Map(
  Object.entries({
    'settings.update': '设置已保存',
    'danmaku.send': '弹幕已发送',
    'comments.post': '评论已发送',
    'comments.delete': '评论已删除',
    'watchLater.add': '已加入稍后再看',
    'watchLater.remove': '已移出稍后再看',
    'downloads.start': '已加入下载列表',
    'pgc.updateFollowStatus': '已更新追看状态',
    'pgc.followStatusUpdate': '已更新追看状态',
    'relation.setUserTags': '已更新关注分组',
    'relation.createTag': '已创建分组',
    'relation.renameTag': '已重命名分组',
    'relation.deleteTag': '已删除分组',
    'search.history.remove': '已移除搜索记录',
    'search.history.clear': '已清空搜索记录',
    'blocklist.addUp': '已屏蔽此 UP 主',
    'blocklist.removeUp': '已取消屏蔽',
  }),
);
// Preserve the action as submitted even if the focused row or page changes
// before the host returns. A nonempty server message always takes precedence.
function successMessage(e: WriteInput) {
  switch (e.method) {
    case 'video.interact':
      return interactions.get(e.action) ?? '';
    case 'comments.like':
      return e.liked ? '已点赞' : '已取消点赞';
    case 'dynamic.like':
      return e.like ? '已点赞' : '已取消点赞';
    case 'pgc.follow':
      return e.follow ? '已追看' : '已取消追看';
    default:
      return completion.get(e.method) ?? '';
  }
}

// An account replacement invalidates the receipt, never the accepted write.
// The monotonically increasing id outlives both account and page lifetimes.
export function createWrites() {
  let serial = 0;
  let journal = new ReactionJournal();
  let relations = new Relations();
  let failed: { id: number; undo: Patch } | undefined;
  let active:
    | { id: number; message: string; method: string; action: string; undo: Patch | null }
    | undefined;
  return (e: WriteEvent) => {
    switch (e.op) {
      case 'detailReceipt':
        return detailReceipt(e);
      case 'relation':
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
        return e.op === 'relation' ? relations.project(e) : journal.project(e);
      }
      case 'reset':
        journal = new ReactionJournal();
        relations = new Relations();
        failed = undefined;
        active = undefined;
        return null;
      case 'unchanged':
        if (active?.id === e.id) active.undo = null;
        return null;
      case 'finish': {
        if (!active || active.id !== e.id) return { accepted: false };
        const { method, action, undo, message } = active;
        failed = !e.success && undo ? { id: e.id, undo } : undefined;
        if (!failed) {
          journal = new ReactionJournal();
          relations = new Relations();
        }
        active = undefined;
        return {
          accepted: true,
          ...(e.success ? { message } : {}),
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
        relations = new Relations();
        const update = change(e);
        active = {
          message: successMessage(e),
          method: e.method,
          action: e.action,
          id: ++serial,
          undo: update?.undo ?? null,
        };
        return { kind: 'submit', id: active.id, patch: update?.patch ?? null, service: service(e) };
      }
    }
  };
}
