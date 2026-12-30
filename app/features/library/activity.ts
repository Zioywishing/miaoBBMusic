import { unavailable, type ResourceFacts } from './availability';
import { predicate, included, query } from './policy';
import { type Fields, text, uint } from '../../utils/scalars';

function target(i: Fields) {
  const id = text(i.videoId) || text(i.id) || text(i.bvid),
    kid = text(i.kid),
    business = text(i.business);
  if (i.invalid === true) return { type: 'none', label: '视频已失效' };
  if (business === 'live' || id.startsWith('live_') || kid.startsWith('live_')) {
    const room =
      uint(i.roomId) || uint(id.match(/^live_(\d+)$/)?.[1]) || uint(kid.match(/^live_(\d+)$/)?.[1]);
    return {
      type: room ? 'live' : 'none',
      room: String(room),
      label: i.liveStatus === '1' ? '直播中' : '直播间',
    };
  }
  if (
    business.startsWith('article') ||
    /^cv/i.test(id) ||
    /^article($|_|-)/.test(kid) ||
    (i.badge === '专栏' && !/^(BV|av|ep|ss)/.test(id))
  )
    return { type: 'article', label: '专栏文章' };
  const ep = uint(i.epId),
    season = uint(i.seasonId);
  const video = ep ? 'ep' + ep : (business === 'pgc' || !id) && season ? 'ss' + season : id;
  if (!video) return { type: 'none', label: '视频不可用' };
  const duration = uint(i.durationMs),
    pos = uint(i.positionMs),
    progress = uint(i.progressMs);
  const at = pos > progress ? pos : progress;
  const finished =
    i.watched === true ||
    i.finished === true ||
    (duration > 0n && at > 0n && at + 1500n >= duration);
  const nearEnd = i.progressMs != null && duration > 0n && at + 10000n >= duration;
  return {
    type: 'detail',
    video,
    start: String(finished || at <= 5000n || nearEnd ? 0n : at),
    label: finished ? '已看完' : at ? '看到 ' : '',
    time: String(finished ? 0n : at || duration),
  };
}

export function activity(
  kind: string,
  p: Fields,
  items: readonly (Fields & { resource?: ResourceFacts })[],
) {
  const rule = predicate(kind, p);
  const later = kind === 'later',
    local = kind === 'history';
  return items.map((i) => {
    const visible = included(rule, i);
    const ts = uint(i.watchedAt);
    return {
      visible,
      unavailable: later && i.resource ? unavailable('later', i.resource) : i.invalid === true,
      watched: later && i.watched === true,
      target: target(i),
      order: String(kind === 'search' ? 0n : ts < 1000000000000n ? ts * 1000n : ts),
      removeLabel: '移除',
      prompt: later || local || kind === 'me' ? undefined : '从 B 站云端历史中移除这条记录？',
      remove: later ? 'later' : local ? 'local' : 'cloud',
    };
  });
}
export function listSummary(
  kind: string,
  p: Fields,
  count: number,
  done: number,
  running: boolean,
) {
  if (kind === 'later') {
    const pending = p.pending === true || p.filter === 'unwatched';
    return {
      pending,
      clearViewed: done > 0,
      clearAll: count > 0,
      empty: pending ? '列表里的视频都看完了' : '稍后再看中还没有视频',
    };
  }
  if (kind === 'downloads') {
    return { refresh: running ? 1500 : null };
  }
  return { empty: query(p) ? '没有匹配的观看记录' : '还没有观看记录' };
}
export function download(tab: unknown, status: unknown) {
  const completed = status === 'completed';
  const operation = completed
    ? 'play'
    : status === 'paused'
      ? 'resume'
      : status === 'failed'
        ? 'retry'
        : status === 'queued'
          ? 'queued'
          : 'pause';
  return {
    operation,
    remove: completed ? 'delete' : 'cancel',
    running: status === 'queued' || status === 'downloading',
    visible: included(predicate('downloads', { tab }), { status }),
  };
}
