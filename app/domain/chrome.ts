import type { Dest } from '../router/routes';

// The route direction and the drag target index use the same dock order.
export const destinations = [
  'home',
  'following',
  'messages',
  'me',
] as const satisfies readonly Dest[];
export const isPrimary = (name: string) => destinations.some((id) => id === name);
export const destinationIndex = (name: (typeof destinations)[number]) => destinations.indexOf(name);

// Resolve the route policy once when the host publishes a viewport change.
export function chrome(name: Dest, hasRoom: boolean) {
  const video = name === 'detail' || name === 'player';
  const stage = video || (name === 'live' && hasRoom);
  const fixed =
    stage ||
    name === 'dynamic' ||
    name === 'article' ||
    name === 'comments' ||
    name === 'image' ||
    name === 'search';
  return {
    bar: !fixed && !isPrimary(name),
    inset: !stage,
    mini: !video && name !== 'login' && !hasRoom,
    resume: !video && name !== 'login',
  };
}
