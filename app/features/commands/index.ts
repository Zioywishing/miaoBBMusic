import type { Intent } from '../../contracts/controls';
import { closeOverlay } from '../../stores/notifications';
/** UI commands are not host methods. Payloads (including clipboard contents,
 * signed links and native document tokens) stay at their original bindings. */
const actions = {
  'ui.loginHint': 'login',
  'ui.notice': 'notice',
  'ui.dismiss': 'dismiss',
  'ui.dismissSuggestions': 'dismissSuggestions',
  'ui.submit': 'submit',
  'ui.update.check': 'check',
  'ui.update.start': 'update',
  'ui.update.browser': 'browser',
  'ui.update.cancel': 'close',
  'ui.focus': 'focus',
  'ui.cancelSearch': 'cancelSearch',
  'ui.clear': 'clear',
  'ui.append': 'append',
  'ui.dismissSessionExpired': 'dismissSession',
  'ui.copy': 'copy',
  'ui.openUrl': 'open',
  'ui.tile': 'tile',
  'ui.enqueueAll': 'media',
  'ui.playAll': 'media',
  'ui.playChart': 'media',
  'ui.queueAdd': 'media',
  'ui.seek': 'media',
} as const;

const writes = new Set([
  'settings.update',
  'auth.startQrLogin',
  'auth.pollQrLogin',
  'auth.logout',
  'cache.clear',
  'comments.like',
  'comments.post',
  'comments.delete',
  'video.interact',
  'dynamic.like',
  'danmaku.send',
  'pgc.follow',
  'pgc.followStatusUpdate',
  'pgc.updateFollowStatus',
  'live.sendDanmaku',
  'relation.createTag',
  'relation.renameTag',
  'relation.deleteTag',
  'relation.setUserTags',
  'search.history.remove',
  'search.history.clear',
  'player.downloadBatch',
  'blocklist.addKeyword',
  'blocklist.addUp',
  'blocklist.removeKeyword',
  'blocklist.removeUp',
  'favorite.createFolder',
  'favorite.addVideo',
  'favorite.removeVideo',
  'favorite.renameNode',
  'favorite.deleteNode',
  'favorite.applySelection',
  'cloudFavorites.importLocal',
  'cloudFavorites.create',
  'cloudFavorites.edit',
  'cloudFavorites.delete',
  'cloudFavorites.deal',
  'cloudFavorites.subscribe',
  'cloudFavorites.unsubscribe',
  'cloudFavorites.moveResources',
  'cloudFavorites.copyResources',
  'cloudFavorites.cleanInvalid',
  'watchLater.add',
  'watchLater.remove',
  'watchLater.clearAll',
  'watchLater.clearViewed',
  'downloads.start',
  'downloads.setQuota',
  'downloads.cancel',
  'downloads.remove',
  'downloads.clearAll',
  'downloads.pause',
  'downloads.resume',
  'history.articleNotice',
  'history.remove',
  'history.clear',
  'history.cloudClear',
  'history.cloudRemove',
  'history.cloudShadowSet',
  'library.exportJson',
  'library.importJson',
  'library.exportM3u8',
]);

type Activation = {
  op: 'run';
  key: string;
  system: boolean;
  cursor?: { present: boolean; matches: boolean };
  picker?: { mounted: boolean; busy: boolean };
  control?: {
    kind: Intent['kind'] | null;
    current?: string | null;
    order?: string | null;
    tab?: string | null;
  };
};
type Input =
  | Activation
  | {
      op: 'transport';
      command: string;
      playing: boolean;
      paused: boolean;
      next: boolean;
      prev: boolean;
      seekable: boolean;
    }
  | { op: 'menu'; kind: 'none' | 'menu' | 'confirm' | 'input' | 'command'; dismiss: boolean }
  | {
      op: 'close';
      open: boolean;
      update: boolean;
      parent: boolean;
      playing: boolean;
      animate: boolean;
      reduced: boolean;
    }
  | { op: 'dismiss'; composer: boolean; sending: boolean };

function run({ key, cursor, picker, control, system }: Activation) {
  if (key === 'ui.retrySystem') return { effect: system ? 'refresh' : 'system' };
  if (key === 'ui.favorite')
    return { effect: picker?.mounted && !picker.busy ? 'editFavorite' : 'ignore' };
  if (key === 'ui.comments')
    return { effect: cursor?.present && cursor.matches ? 'comments' : 'ignore' };
  if (key === 'ui.control') {
    if (!control?.kind) return { effect: 'invalid' };
    const { kind, order, current } = control;
    const reset = kind === 'sortComments';
    if (reset) {
      if (order !== 'hot' && order !== 'time') return { effect: 'invalid' };
      if (order === (current === 'time' ? 'time' : 'hot')) return { effect: 'ignore' };
    }
    return {
      effect: 'patch',
      reset,
      inline: kind === 'episodeTab',
      drawer: kind === 'chooseList',
      supplement: reset || kind === 'retryPanel',
    };
  }
  if (Object.prototype.hasOwnProperty.call(actions, key))
    return { effect: actions[key as keyof typeof actions] };
  if (writes.has(key)) return { effect: 'write' };
  switch (key.slice(0, key.indexOf('.'))) {
    case 'watch':
      return { effect: 'watch' };
    case 'extension':
      return { effect: 'extension' };
    case 'audioScenes':
      return { effect: 'scene' };
    case 'tracks':
    case 'queue':
    case 'player':
      return { effect: 'media' };
    default:
      return { effect: 'invalid' };
  }
}
export function commandEvent(e: Input) {
  switch (e.op) {
    case 'run':
      return run(e);
    case 'transport':
      if (!e.playing) return null;
      switch (e.command) {
        case 'play':
          return e.paused ? 'toggle' : null;
        case 'pause':
          return e.paused ? null : 'toggle';
        case 'toggle':
          return 'toggle';
        case 'next':
          return e.next ? 'next' : null;
        case 'prev':
          return e.prev ? 'prev' : null;
        case 'seek':
          return e.seekable ? 'seek' : null;
        case 'stop':
          return 'close';
        default:
          return null;
      }
    case 'menu':
      if (e.kind === 'none' || e.dismiss) return 'keep';
      return e.kind === 'command' ? 'close' : 'replace';
    case 'dismiss':
      return e.composer ? (e.sending ? 'keep' : 'composer') : 'modal';
    case 'close':
      return closeOverlay(e);
  }
}
