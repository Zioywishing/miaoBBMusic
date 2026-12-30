import { liveEvent, type LiveEvent } from './live';
import { catalogEvent, type CatalogEvent } from './catalog';
import { discussionEvent, type DiscussionEvent } from './discussion';

export function socialEvent(input: unknown) {
  if (!input || typeof input !== 'object') throw new Error('社交事件无效');
  const event = input as CatalogEvent | DiscussionEvent | LiveEvent;
  switch (event.type) {
    case 'liveList':
    case 'liveRoom':
    case 'liveRows':
    case 'liveChat':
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
