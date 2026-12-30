import { signal, computed } from '@lim/signals-runtime';
import { delivery, type PageResult } from './delivery';
import type { Route } from './routes';

export type LoadEvent = {
  op: 'lifecycle';
  step: 'cancel' | 'start' | 'append' | 'resolved' | 'finishAppend' | 'select' | 'inspect';
  route?: Route;
  generation?: number;
  retain?: boolean;
};

// One load epoch per committed screen. Rust cancels resources immediately,
// while this state controls which results and loading indicators remain valid.
export class CurrentRoute {
  private readonly location = signal<Route | undefined>(undefined);
  private get current() {
    return this.location();
  }
  readonly address = computed(() => this.location());
  private generation = 0;
  private switched = false;
  private retry: string | null = null;
  replacePart(value: boolean) {
    this.switched = value;
  }
  result(e: PageResult) {
    if (e.generation !== this.generation || !this.current) return null;
    const plan = delivery(this.current, this.phase === 'load', this.switched, e);
    this.switched = false;
    this.retry = plan.retry;
    return plan;
  }
  get failure() {
    return this.retry;
  }
  private readonly status = signal<'idle' | 'load' | 'retain' | 'append'>('idle');
  private get phase() {
    return this.status();
  }
  private set phase(v: 'idle' | 'load' | 'retain' | 'append') {
    this.status(v);
  }
  readonly progress = computed(() => ({
    loading: this.phase === 'load',
    fetching: this.phase === 'load' || this.phase === 'retain',
    appending: this.phase === 'append',
  }));
  constructor(private readonly changed?: (r: Route) => void) {}
  get route() {
    return this.current;
  }
  get version() {
    return this.generation;
  }
  commit(route: Route) {
    this.location(route);
    this.changed?.(route);
  }
  apply(e: LoadEvent) {
    const current = e.generation === undefined || e.generation === this.generation;
    if (current) {
      if (e.route) this.commit(e.route);
      switch (e.step) {
        case 'cancel':
          this.generation++;
          this.phase = 'idle';
          break;
        case 'start':
          this.retry = null;
          this.phase = e.retain ? 'retain' : 'load';
          break;
        case 'append':
          if (this.phase === 'idle') this.phase = 'append';
          break;
        case 'finishAppend':
          if (this.phase === 'append') this.phase = 'idle';
          break;
        case 'resolved':
          this.phase = 'idle';
          break;
      }
    }
    return {
      current,
      generation: this.generation,
      partSwitch: this.switched,
      ...this.progress(),
    };
  }
}
