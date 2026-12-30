import { signal } from '@lim/signals-runtime';
export function closeOverlay(e: {
  open: boolean;
  update: boolean;
  parent: boolean;
  playing: boolean;
  animate: boolean;
  reduced: boolean;
}) {
  if (!e.open) return { mode: e.animate ? 'keep' : 'cancel', abort: false };
  return {
    mode: e.parent && e.playing ? 'restore' : e.animate && !e.reduced ? 'animate' : 'cancel',
    abort: e.update,
  };
}

type Kind = 'input' | 'confirm' | 'menu' | 'drawer' | 'update';
type Request =
  | { op: 'menu' }
  | { op: 'show'; kind: Kind; capture: boolean; section?: string }
  | { op: 'take' | 'forgetParent' | 'dispose' }
  | { op: 'close'; animate: boolean; reduced: boolean; playing: boolean }
  | { op: 'offer'; lifetime: number }
  | { op: 'notify' }
  | { op: 'expire' | 'activate' | 'dismiss'; ticket: number; elapsed?: boolean };

// Text, platform resources and action payloads stay attached to ticketed native
// objects. Notifications and modal navigation are independent state machines.
export function createOverlays(drawer?: (section: string | undefined) => void) {
  const modal = signal<Kind | null>(null);
  let presentation = 0;
  let parent = false;
  let section: string | undefined;
  let next = 0,
    menu = 0;
  let message: { kind: 'toast' | 'action'; ticket: number } | null = null;
  const accept = (e: Request) => {
    switch (e.op) {
      case 'menu':
        return ++menu;
      case 'show': {
        if (e.kind === 'drawer') section = e.section ?? 'hub';
        const capture = e.capture && modal() === 'drawer';
        parent = capture || (parent && e.kind !== 'drawer');
        presentation++;
        modal(e.kind);
        return { capture };
      }
      case 'forgetParent':
        parent = false;
        return null;
      case 'take':
        modal(null);
        return null;
      case 'close': {
        const decision = closeOverlay({
          ...e,
          open: modal() !== null,
          update: modal() === 'update',
          parent,
        });
        if (modal()) parent = false;
        modal(null);
        return decision;
      }
      case 'offer':
      case 'notify': {
        const ticket = ++next;
        message = { ticket, kind: e.op === 'offer' ? 'action' : 'toast' };
        return { ticket, lifetime: e.op === 'offer' ? e.lifetime : 3000 };
      }
      case 'dismiss':
      case 'expire':
      case 'activate': {
        if (e.ticket !== message?.ticket) return false;
        const allow = e.op !== 'activate' || (message.kind === 'action' && !e.elapsed);
        message = null;
        return allow;
      }
      case 'dispose':
        modal(null);
        message = null;
        parent = false;
        return null;
    }
  };
  const dispatch = (e: Request) => {
    const result = accept(e);
    if (
      e.op === 'show' ||
      e.op === 'take' ||
      e.op === 'close' ||
      e.op === 'forgetParent' ||
      e.op === 'dispose'
    )
      drawer?.(modal() === 'drawer' || parent ? section : undefined);
    return result;
  };
  // The identity survives a closing animation. A replacement gets its own
  // scope even when both prompts have identical text, size and affordances.
  return Object.assign(dispatch, { presentation: () => presentation });
}
