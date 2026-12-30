// Only the four optional result flags and the display size enter the VM.
// Missing fields and explicit false have different meanings on older records.
export type Completion = {
  op: 'completion';
  method: string;
  paused?: boolean | null;
  resumed?: boolean | null;
  removed?: boolean | null;
  liked?: boolean | null;
  cleared?: string;
};
const labels = new Map(
  Object.entries({
    'history.articleNotice': '专栏暂不支持在应用内直接播放，可在网页端阅读',
    'favorite.createFolder': '已创建收藏夹',
    'cloudFavorites.create': '已创建收藏夹',
    'favorite.addVideo': '已加入收藏夹',
    'favorite.removeVideo': '已移出收藏夹',
    'favorite.renameNode': '已更新收藏夹',
    'cloudFavorites.edit': '已更新收藏夹',
    'favorite.deleteNode': '已删除收藏夹',
    'cloudFavorites.delete': '已删除收藏夹',
    'cloudFavorites.subscribe': '已订阅收藏夹',
    'cloudFavorites.unsubscribe': '已取消订阅',
    'cloudFavorites.cleanInvalid': '已清理失效视频',
    'cloudFavorites.moveResources': '已移动视频',
    'cloudFavorites.copyResources': '已复制视频',
    'cloudFavorites.deal': '已更新 B 站收藏',
    'history.remove': '已移除观看记录',
    'history.cloudRemove': '已移除观看记录',
    'history.clear': '已清空观看记录',
    'history.cloudClear': '已清空观看记录',
    'history.cloudShadowSet': '已恢复云端记录',
    'watchLater.clearViewed': '已清理看完的视频',
    'watchLater.clearAll': '已清空稍后再看',
    'watchLater.add': '已加入稍后再看',
    'watchLater.remove': '已从稍后再看移除',
    'blocklist.addUp': '已屏蔽 UP 主',
    'blocklist.removeUp': '已取消屏蔽 UP 主',
    'blocklist.addKeyword': '已保存屏蔽词',
    'blocklist.removeKeyword': '已移除屏蔽词',
    'downloads.pause': '已暂停下载',
    'downloads.resume': '已继续下载',
    'downloads.cancel': '已取消下载',
    'downloads.remove': '已删除下载',
    'downloads.setQuota': '已设置下载空间上限',
    'pgc.follow': '已更新追番追剧列表',
    'pgc.followStatusUpdate': '已更新观看状态',
    'comments.post': '已发送回复',
    'comments.like': '已取消点赞',
    'queue.clearSaved': '已清空保存的队列',
  }),
);
export function completion(e: Completion) {
  switch (e.method) {
    case 'cache.clear':
    case 'downloads.clearAll':
      return '已清理 ' + e.cleared;
    case 'history.cloudShadowSet':
      if (e.paused === true) return '已暂停云端记录';
      break;
    case 'downloads.pause':
      if (e.paused === false) return '任务状态已变化';
      break;
    case 'downloads.resume':
      if (e.resumed === false) return '任务状态已变化';
      break;
    case 'downloads.cancel':
    case 'downloads.remove':
      if (e.removed === false) return '下载任务已移除';
      break;
    case 'comments.like':
      if (e.liked === true) return '已点赞';
      break;
  }
  return labels.get(e.method) ?? '已更新';
}
