import type { Tab } from '../../../contracts/search';

// Templates are shared by a window of rows. Identities, images and titles
// stay with the native result buffer and are rebound when a card is visible.
export function resultTemplate(tab: Tab) {
  switch (tab) {
    case 'user':
      return {
        kind: 'creator',
        dest: 'space',
        follow: { label: '关注', intent: 'follow' },
        unfollow: { label: '已关注', intent: 'unfollow' },
      };
    case 'live':
      return { kind: 'room', dest: 'live' };
    case 'ft':
    case 'bangumi':
      return { kind: 'season', dest: 'detail' };
    case 'video':
      return { kind: 'clips' };
  }
}
