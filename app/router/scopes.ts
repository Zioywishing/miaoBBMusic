import { batch } from '@lim/signals-runtime';
import { plans, type PageControls } from './pages';
import type { Route } from './routes';
import type { Intent } from '../contracts/controls';
import type { createMediaTray } from '../features/playback/trayOwner';

export type ViewInput =
  | { op: 'intent'; generation: number; intent: Intent; stamp?: number }
  | { op: 'resetView' | 'resetViews' | 'readView' };
type Screen = { route: Route; controls: PageControls | undefined };
export class PageScopes {
  private present: Screen | undefined;
  private suspended = false;
  suspend() {
    this.suspended = true;
  }
  private next: Route | undefined;
  private retained = new Map<number, Screen>();
  constructor(private readonly tray?: ReturnType<typeof createMediaTray>) {}
  presentation() {
    return this.present?.controls?.presentation?.();
  }
  searchOpen() {
    const instance = this.present?.controls;
    return instance?.open?.();
  }
  prepare(route: Route) {
    this.next = route;
  }
  enter(route: Route) {
    this.next = undefined;
    this.suspended = false;
    if (this.present?.route.name === route.name) return;
    this.present = { route, controls: plans[route.name]?.model?.(route) };
  }
  replace() {
    this.present = undefined;
    if (this.next) this.enter(this.next);
  }
  save(id: number, evict?: number) {
    if (evict !== undefined) this.retained.delete(evict);
    if (this.present) this.retained.set(id, this.present);
    this.replace();
  }
  restore(id: number) {
    this.present = this.retained.get(id);
    this.retained.delete(id);
    this.next = undefined;
  }
  clear() {
    this.retained.clear();
    this.next = undefined;
    this.present = undefined;
    this.tray?.release();
  }
  event(e: ViewInput, generation: number) {
    if (e.op === 'intent') {
      if (e.generation !== generation || this.suspended || this.next || !this.present || !e.intent)
        return null;
      const accepted = batch(
        () => this.present?.controls?.accept(e.intent) || this.tray?.accept(e.intent, e.stamp),
      );
      if (!accepted) return null;
    } else if (e.op === 'resetViews') this.clear();
    else if (e.op === 'resetView') this.replace();
    const projection = { ...this.present?.controls?.read(), ...this.tray?.read() };
    return Object.fromEntries(Object.entries(projection).filter(([, v]) => v !== undefined));
  }
}
