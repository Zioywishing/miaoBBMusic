/**
 * MiaoBili LIM panel for MBX 3. Bundle the author's entry and this module together
 * with Bun (--target=browser --format=iife --minify). No DOM or host imports.
 *
 * The factory runs once. Read state(), width() and dpr() inside Signals
 * accessors such as style, visual, LimText.text and height to handle updates.
 * To make a node interactive spread ...hit(slider(0)) onto its LimNode props.
 * hit(() => state().running ? cancel() : task('profile')) switches actions.
 * A null action temporarily removes the hot zone.
 *
 * Use LimNode, LimText, Show, For, Signals slots and native paths or pictures.
 * The host provides its own viewport and a subset of LIM drawing operations.
 * There are no timers, network, file, audio, shader or font-loading APIs.
 * Panels are synchronous. Keep the IIFE within 256 KiB, the tree within
 * 383 author nodes and 24 levels, and text within 64 mounted LimText nodes.
 * Use axis-aligned controls since hit regions are rectangles.
 */
import type { NodeHandle } from '@lim/ui-core';
import {
  batch,
  flushAll,
  mountLimApp,
  signal,
  type Accessor,
  type LimChild,
  type NodeAttachment,
  type Scope,
} from '@lim/signals-runtime';

export interface PanelState {
  /** Latest view published by this package's optional controller. */
  readonly controller?: unknown;
  readonly dark: boolean;
  readonly playing: boolean;
  /** Normalized values in manifest order, indexed from zero. */
  readonly values: readonly number[];
  readonly running: boolean;
  readonly task: Readonly<Record<string, unknown>>;
  readonly stats: {
    readonly submitted?: number;
    readonly completed?: number;
    readonly inserted?: number;
    readonly bypassed?: number;
    readonly late?: number;
    readonly presented?: number;
    readonly lastUs?: number;
    readonly width?: number;
    readonly height?: number;
    readonly targetFps?: number;
    readonly epoch?: number;
    readonly frames: number;
    readonly changed: number;
    /** Decoded-window processors publish these counters per active source. */
    readonly windowState?: string;
    readonly windowsReady?: number;
    readonly processedFrames?: number;
    readonly changedFrames?: number;
    readonly errors: number;
    readonly ready: boolean;
  };
}

export type Interaction =
  | { readonly kind: 'set'; readonly index: number; readonly value: number }
  | { readonly kind: 'slider'; readonly index: number }
  | { readonly kind: 'task'; readonly id: string }
  | { readonly kind: 'message'; readonly message: unknown }
  | { readonly kind: 'cancel' };

/** A click assigns a normalized value in [0, 1] to a declared parameter. */
export const set = (index: number, value: number): Interaction => ({ kind: 'set', index, value });
/** Dragging from left to right assigns values from zero to one. */
export const slider = (index: number): Interaction => ({ kind: 'slider', index });
/** Start one of the tasks declared by this plug-in's manifest. */
export const task = (id: string): Interaction => ({ kind: 'task', id });
/** Cancel this plug-in's running task. */
export const cancel = (): Interaction => ({ kind: 'cancel' });

/** Deliver a small JSON value only on a real activation of this hit region. */
export const message = (payload: unknown): Interaction => ({ kind: 'message', message: payload });

type ActionSource = Interaction | Accessor<Interaction | null | undefined>;

export interface PanelContext {
  readonly scope: Scope;
  readonly state: Accessor<PanelState>;
  /** Available logical pixels. The native renderer handles device scaling. */
  readonly width: Accessor<number>;
  readonly dpr: Accessor<number>;
  /** At most 64 active zones. Use the whole horizontal track for a slider. */
  readonly hit: (action: ActionSource) => { readonly attach: NodeAttachment };
}

export interface PanelView {
  /** Logical pixels, in [1, 768]. */
  readonly height: number | Accessor<number>;
  readonly content: LimChild;
}

type Zone = { node: NodeHandle; action: Interaction };
type Render = (
  viewport: number,
  root: NodeHandle,
  nextState: PanelState,
  nextWidth: number,
  nextDpr: number,
) => { height: number; hits: Zone[] };

/**
 * Call exactly once in the entry point. The host owns the private viewport
 * and the lifetime of this synchronous panel. It validates interactions again
 * after layout. Interactions describe intent and do not invoke native code.
 */
export function definePanel(factory: (context: PanelContext) => PanelView): void {
  const register = (globalThis as { __mbxMountPanel?: (render: Render) => void })
    .__mbxMountPanel;
  if (!register) throw new Error('MiaoBili panel host unavailable');

  const zones = new Map<NodeHandle, ActionSource>();
  const hit: PanelContext['hit'] = (action) => ({
    attach(node) {
      zones.set(node, action);
      return () => {
        zones.delete(node);
      };
    },
  });

  function mount(
    viewport: number,
    root: NodeHandle,
    initial: PanelState,
    w: number,
    scale: number,
  ) {
    const state = signal(initial);
    const width = signal(w);
    const dpr = signal(scale);
    let height: PanelView['height'];
    const app = mountLimApp(
      (scope) => {
        const view = factory({ scope, state, width, dpr, hit });
        height = view.height;
        return view.content;
      },
      { viewport, root },
    );

    return function update(next: PanelState, nextWidth: number, nextDpr: number) {
      if (app.scope.disposed) throw new Error('Panel scope already disposed');
      batch(() => {
        width(nextWidth);
        dpr(nextDpr);
        state(next);
      });
      flushAll();
      const hits: Zone[] = [];
      for (const [node, source] of zones) {
        const action = typeof source === 'function' ? source() : source;
        if (action != null) hits.push({ node, action });
      }
      return { height: typeof height === 'function' ? height() : height, hits };
    };
  }

  let update: ReturnType<typeof mount> | undefined;
  register((viewport, root, state, width, dpr) => {
    update ??= mount(viewport, root, state, width, dpr);
    return update(state, width, dpr);
  });
}
