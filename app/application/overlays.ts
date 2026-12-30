import { commandEvent } from './commands';

type Kind = 'input' | 'confirm' | 'menu' | 'drawer' | 'update';
type Request =
  | { op: 'menu' }
  | { op: 'show'; kind: Kind; capture: boolean }
  | { op: 'take' | 'forgetParent' | 'dispose' }
  | { op: 'close'; animate: boolean; reduced: boolean; playing: boolean }
  | { op: 'offer'; lifetime: number }
  | { op: 'notify' }
  | { op: 'expire' | 'activate' | 'dismiss'; ticket: number; elapsed?: boolean };

// Text, platform resources and action payloads stay attached to ticketed native
// objects. Notifications and modal navigation are independent state machines.
export function createOverlays() {
  let modal: Kind | null = null;
  let parent = false;
  let next = 0,
    menu = 0;
  let message: { kind: 'toast' | 'action'; ticket: number } | null = null;
  return (e: Request) => {
    switch (e.op) {
      case 'menu':
        return ++menu;
      case 'show': {
        const capture = e.capture && modal === 'drawer';
        parent = capture || (parent && e.kind !== 'drawer');
        modal = e.kind;
        return { capture };
      }
      case 'forgetParent':
        parent = false;
        return null;
      case 'take':
        modal = null;
        return null;
      case 'close': {
        const decision = commandEvent({
          ...e,
          open: modal !== null,
          update: modal === 'update',
          parent,
        });
        if (modal) parent = false;
        modal = null;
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
        modal = message = null;
        parent = false;
        return null;
    }
  };
}
