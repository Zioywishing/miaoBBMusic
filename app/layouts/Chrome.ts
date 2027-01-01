import type { Dest } from '../router/routes';

// Primary order is also used by the shell motion sampler and by the native
// drag target table. Each position has one of the four authored dock glyphs.
export const destinations = [
  'home',
  'following',
  'messages',
  'me',
] as const satisfies readonly Dest[];
export const isPrimary = (name: string) => destinations.some((id) => id === name);
export const destinationIndex = (name: (typeof destinations)[number]) => destinations.indexOf(name);

// The host needs these layout facts before the first route event (for a
// transition snapshot, touch sampling or an IME inset change). The build
// exports immutable projections for the two possible address shapes.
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
