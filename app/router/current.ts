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
  private current?: Route;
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
  private phase: 'idle' | 'load' | 'retain' | 'append' = 'idle';
  constructor(private readonly changed?: (r: Route) => void) {}
  get route() {
    return this.current;
  }
  get version() {
    return this.generation;
  }
  commit(route: Route) {
    this.current = route;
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
      loading: this.phase === 'load',
      fetching: this.phase === 'load' || this.phase === 'retain',
      appending: this.phase === 'append',
    };
  }
}

export type ViewInput =
  | { op: 'patchView'; generation: number; patch: Record<string, unknown> }
  | { op: 'resetView' | 'resetViews' | 'readView' };

// A screen owns its transient fields separately from its URL, request and
// cache identity. Stacked screens keep immutable records by router handle.
export class ScreenFields {
  private shown: Record<string, unknown> = {};
  private retained = new Map<number, Record<string, unknown>>();
  save(id: number, evict?: number) {
    if (evict !== undefined) this.retained.delete(evict);
    this.retained.set(id, this.shown);
    this.shown = {};
  }
  restore(id: number) {
    this.shown = this.retained.get(id) ?? {};
    this.retained.delete(id);
  }
  clear() {
    this.retained.clear();
    this.shown = {};
  }
  event(e: ViewInput, generation: number) {
    switch (e.op) {
      case 'resetViews':
        this.clear();
        break;
      case 'resetView':
        this.shown = {};
        break;
      case 'patchView': {
        if (e.generation !== generation) return null;
        const next = { ...this.shown };
        for (const [key, value] of Object.entries(e.patch)) {
          if (
            key === '__proto__' ||
            key === 'constructor' ||
            key === 'prototype' ||
            key.startsWith('pick.')
          )
            continue;
          next[key] = value;
        }
        this.shown = next;
        break;
      }
    }
    return { ...this.shown };
  }
}
