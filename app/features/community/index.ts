import { linkLabel, type LinkLabel } from '../../domain/presentation';
import { liveEvent, type LiveEvent } from './live';
import { catalogEvent, type CatalogEvent } from './catalog';
import { discussionEvent, type DiscussionEvent } from '../discussion/requests';

export function socialEvent(input: unknown) {
  if (!input || typeof input !== 'object') throw new Error('社交事件无效');
  const event = input as CatalogEvent | DiscussionEvent | LiveEvent | LinkLabel;
  switch (event.type) {
    case 'linkLabel':
      return linkLabel(event);
    case 'liveList':
    case 'liveRoom':
    case 'liveRows':
    case 'liveChat':
    case 'liveError':
    case 'livePost':
    case 'liveEcho':
    case 'liveToggle':
    case 'liveSelect':
      return liveEvent(event);
    case 'feed':
    case 'bucket':
    case 'restore':
    case 'switch':
    case 'portal':
    case 'creators':
    case 'posts':
    case 'space':
    case 'profile':
    case 'spaceResult':
    case 'groups':
    case 'groupRows':
    case 'article':
      return catalogEvent(event);
    case 'query':
    case 'comments':
    case 'focus':
    case 'focused':
    case 'replies':
    case 'replyPage':
    case 'page':
    case 'draft':
    case 'send':
    case 'posted':
    case 'emotes':
    case 'recent':
      return discussionEvent(event);
    default:
      throw new Error('未知社交事件');
  }
}

// The rail is scoped to an account. A reconnect supersedes the pending
// request without letting its eventual callback finish the replacement.
export function createSocial() {
  let epoch = 0,
    loading = false,
    loaded = false;
  let room = '',
    enabled = true;
  return (input: unknown) => {
    const e = input as {
      type: string;
      refresh: boolean;
      force: boolean;
      signedIn: boolean;
      epoch: number;
      success: boolean;
      room: string;
    };
    switch (e.type) {
      case 'resetAccount':
        room = '';
        enabled = true;
        loaded = loading = false;
        return ++epoch;
      case 'clearPortal':
        loaded = loading = false;
        return ++epoch;
      case 'requestPortal':
        if (
          !catalogEvent({
            type: 'portal',
            refresh: e.refresh,
            signedIn: e.signedIn,
            loaded,
            loading: loading && !e.force,
          })
        )
          return null;
        loading = true;
        return ++epoch;
      case 'receivePortal':
        if (!loading || e.epoch !== epoch) return false;
        loading = false;
        loaded ||= e.success;
        return true;
      case 'liveChat': {
        const plan = liveEvent(input as LiveEvent);
        if (typeof plan === 'object' && 'action' in plan) {
          if (plan.action === 'stop') {
            room = '';
            enabled = true;
          }
          if (plan.action === 'start' || plan.action === 'reconnect') {
            if (room !== e.room || plan.action === 'start') enabled = true;
            room = e.room;
            return { ...plan, enabled };
          }
        }
        return plan;
      }
      case 'liveToggle':
        if (!room || room !== e.room) throw new Error('直播间已切换');
        enabled = !enabled;
        return enabled;
      default:
        return socialEvent(input);
    }
  };
}
