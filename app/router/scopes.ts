import { batch, signal } from '@lim/signals-runtime';
import { plans, type PageControls } from './pages';
import type { Route } from './routes';
import type { Intent } from '../contracts/controls';
import type { createMediaTray } from '../features/playback/trayOwner';

export type ViewInput =
  | { op: 'intent'; generation: number; intent: Intent; stamp?: number }
  | { op: 'resetView' | 'resetViews' | 'readView' };
function defined(values: object | undefined) {
  return Object.fromEntries(
    Object.entries(values ?? {}).filter(([, value]) => value !== undefined),
  );
}
type Screen = { key: string; controls: PageControls | undefined };
export class PageScopes {
  private readonly active = signal<Screen | undefined>(undefined);
  private get present() {
    return this.active();
  }
  private set present(scope: Screen | undefined) {
    this.active(scope);
  }
  private suspended = false;
  suspend() {
    this.suspended = true;
  }
  private next: Route | undefined;
  private retained = new Map<number, Screen>();
  constructor(private readonly tray?: ReturnType<typeof createMediaTray>) {}
  binding() {
    return this.present?.controls?.binding;
  }
  presentation() {
    return this.present?.controls?.presentation?.();
  }
  messageNotice() {
    return this.present?.controls?.notice?.();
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
    const page = plans[route.name];
    const key = JSON.stringify([route.name, page?.identity?.(route)]);
    if (this.present?.key !== key) this.present = { key, controls: page?.model?.(route) };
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
      const controls = this.present.controls;
      return batch(() => {
        if (controls?.accept(e.intent)) return { page: defined(controls.read()) };
        if (this.tray?.accept(e.intent, e.stamp)) return { tray: defined(this.tray.read()) };
        return null;
      });
    } else if (e.op === 'resetViews') this.clear();
    else if (e.op === 'resetView') this.replace();
    return defined(this.present?.controls?.read());
  }
}
