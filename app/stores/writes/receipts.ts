import type { Dest } from '../../router/routes';

// Read the view at delivery time. A write may outlive its page, but never its account.
export type View = {
  current: boolean;
  route: Dest;
  tab: string;
  detail: boolean;
  picking: boolean;
  posting: boolean;
};
type Update =
  | 'retain'
  | 'reload'
  | 'comments'
  | 'commentLike'
  | 'detail'
  | 'pgc'
  | 'laterAdd'
  | 'laterDelete'
  | 'laterRemove'
  | 'history'
  | 'local'
  | 'cloud'
  | 'search'
  | 'block'
  | 'close'
  | 'chat'
  | 'logout'
  | 'back'
  | 'settings'
  | 'keyword'
  | 'import';
function project(method: string, action: string, optimistic: boolean, view: View): Update {
  if (!view.current) return 'retain';
  const { route, tab } = view;
  const watching = route === 'detail' || route === 'player';
  const detail = view.detail && watching;
  switch (method) {
    case 'comments.like':
      return optimistic ? 'retain' : 'commentLike';
    case 'comments.post':
    case 'comments.delete':
      return watching || route === 'dynamic' || route === 'article' || route === 'comments'
        ? 'comments'
        : 'reload';
    case 'dynamic.like':
      return ['following', 'space', 'dynamic', 'article'].includes(route) ? 'retain' : 'reload';
    case 'video.interact':
      if (action === 'follow' || action === 'unfollow')
        return watching || ['space', 'live', 'dynamic', 'article', 'search'].includes(route)
          ? 'retain'
          : 'reload';
      if (!detail) return 'reload';
      return optimistic && (action === 'like' || action === 'unlike') ? 'retain' : 'detail';
    case 'pgc.follow':
    case 'pgc.updateFollowStatus':
    case 'pgc.followStatusUpdate':
      if (detail) return optimistic ? 'retain' : 'detail';
      if (route === 'favorites' && tab === 'pgc')
        return optimistic && method !== 'pgc.follow' ? 'retain' : 'pgc';
      return 'reload';
    case 'watchLater.add':
    case 'watchLater.remove':
      if (detail) return method === 'watchLater.add' ? 'laterAdd' : 'laterDelete';
      if (route === 'later' && method === 'watchLater.remove') return 'laterRemove';
      return route === 'later' || route === 'favorites' ? 'reload' : 'retain';
    case 'history.remove':
    case 'history.cloudRemove':
      return route === 'history' ? 'history' : 'reload';
    case 'favorite.removeVideo':
      return route === 'favorites' && (!tab || tab === 'local') && !view.picking
        ? 'local'
        : 'reload';
    case 'cloudFavorites.deal':
      return route === 'favorites' && tab === 'cloud' && !view.picking ? 'cloud' : 'reload';
    case 'search.history.remove':
      return route === 'search' ? 'search' : 'reload';
    case 'blocklist.removeKeyword':
    case 'blocklist.removeUp':
      return route === 'settings' || route === 'space' ? 'block' : 'reload';
    case 'danmaku.send':
    case 'player.downloadBatch':
    case 'downloads.start':
      return 'close';
    case 'live.sendDanmaku':
      return 'chat';
    case 'auth.logout':
      return 'logout';
    case 'favorite.applySelection':
      return 'back';
    case 'settings.update':
      return 'settings';
    case 'blocklist.addKeyword':
      return 'keyword';
    case 'library.importJson':
      return 'import';
    default:
      return 'reload';
  }
}
export function delivery(
  method: string,
  action: string,
  optimistic: boolean,
  success: boolean,
  view: View,
) {
  if (!success) {
    const failedPost = method === 'comments.post' && view.posting && view.current;
    return {
      failure: optimistic ? 'rollback' : failedPost ? 'draft' : view.current ? 'retry' : 'notify',
      expire: !optimistic && method === 'favorite.applySelection',
    };
  }
  const follow = method === 'video.interact' && (action === 'follow' || action === 'unfollow');
  return {
    update: project(method, action, optimistic, view),
    follow: view.current && follow && !optimistic ? action === 'follow' : null,
    clearFollowing: method.startsWith('blocklist.') || follow,
    clearImages: method === 'cache.clear',
    undoBlock: method === 'blocklist.addUp',
    dynamic: method === 'dynamic.like' && !optimistic,
  };
}
