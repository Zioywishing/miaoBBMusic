import type { Dest } from '../router/routes';
import { compact } from '../theme/metrics';
import type { DialogBounds } from '../components/Dialog';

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

export type Prompt = Omit<DialogBounds, 'presentation'> & {
  method?: string;
  hasInput: boolean;
  composer: boolean;
};
type Editor =
  | { kind: 'comment'; sheet: boolean }
  | { kind: 'inline'; placeholder: string; label: string; enabled: boolean };
type Placement = { editor?: Editor; dialog?: DialogBounds };

// Rendering and the LIM dialog scope consume a single choice. Only the method
// identifier crosses this boundary. Drafts and submission targets never do.
export function placePrompt(
  prompt: Prompt | null | undefined,
  width: number,
  coarse: boolean,
  presentation: number,
): Placement {
  if (!prompt) return {};
  const { method, composer, hasInput, ...bounds } = prompt;
  if (bounds.edit && method === 'watch.send' && composer)
    return { editor: { kind: 'comment', sheet: compact(width) } };
  if (bounds.edit && (coarse || compact(width))) {
    if (method === 'live.sendDanmaku')
      return {
        editor: { kind: 'inline', label: '发送', enabled: hasInput, placeholder: '发条直播弹幕…' },
      };
    if (method === 'danmaku.send')
      return {
        editor: {
          kind: 'inline',
          label: '发送',
          enabled: hasInput,
          placeholder: '发个弹幕见证当下…',
        },
      };
  }
  return { dialog: { ...bounds, presentation } };
}
