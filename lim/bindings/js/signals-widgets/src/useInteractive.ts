/**
 * Declarative Tactile Interaction & Zero-Boilerplate Accessibility Composable
 * (`@lim/signals-widgets`).
 */

import type { NodeHandle } from '@lim/ui-core';
import { signal, watch } from '@lim/signals-runtime';
import type { NodeAttachment, Scope, Signal } from '@lim/signals-runtime';
import type { LimA11yNodeSpec } from './host';
import type {
  DragAxis,
  DragEventHandler,
  DragHandler,
  InteractionRegistry,
  PointerDetail,
  PressDetail,
} from './interactionRegistry';
import { claimA11yToken, removeA11yNode, setA11yNode } from './useA11y';
import type { A11yActionCallbacks, A11yToken } from './useA11y';

export interface UseInteractiveOptions {
  onClick?: ((handle: NodeHandle, pointer?: PointerDetail | null) => void) | undefined;
  onContextMenu?: ((handle: NodeHandle, pointer: PointerDetail) => void) | undefined;
  onDrag?: DragHandler | undefined;
  onDragEvent?: DragEventHandler | undefined;
  dragAxis?: DragAxis | undefined;
  onPressChange?: ((pressed: boolean, detail?: PressDetail | null) => void) | undefined;
  onPressMove?: ((pointer: PointerDetail) => void) | undefined;
  pressInScroll?: boolean | undefined;
  onLongPress?: ((pointer: PointerDetail) => void) | undefined;
  trackPress?: boolean | undefined;
  trackHover?: boolean | undefined;
  a11y?: LimA11yNodeSpec | (() => LimA11yNodeSpec | null) | undefined;
  a11yCallbacks?: A11yActionCallbacks | undefined;
}

export interface InteractiveHandle {
  readonly pressed: Signal<boolean>;
  readonly hovered: Signal<boolean>;
  readonly attach: NodeAttachment;
}

interface AttachmentBinding {
  readonly handle: NodeHandle;
  a11yToken: A11yToken | undefined;
  disposeReg: (() => void) | null;
}

export function useInteractive(
  scope: Scope,
  registry: InteractionRegistry,
  opts: UseInteractiveOptions,
): InteractiveHandle {
  const pressed = signal(false);
  const hovered = signal(false);
  const bindings = new Set<AttachmentBinding>();

  const resolvedA11yCallbacks: A11yActionCallbacks | undefined =
    opts.onClick !== undefined || opts.a11yCallbacks !== undefined
      ? {
          onClick: opts.onClick ? (h) => opts.onClick!(h, null) : undefined,
          ...opts.a11yCallbacks,
        }
      : undefined;

  function syncBindingA11y(binding: AttachmentBinding): void {
    if (opts.a11y === undefined) return;
    const spec = typeof opts.a11y === 'function' ? opts.a11y() : opts.a11y;
    setA11yNode(binding.handle, spec, resolvedA11yCallbacks, binding.a11yToken);
  }

  function syncAllA11y(): void {
    if (opts.a11y === undefined) return;
    for (const b of bindings) {
      syncBindingA11y(b);
    }
  }

  if (typeof opts.a11y === 'function') {
    watch(scope, opts.a11y, () => {
      syncAllA11y();
    });
  }

  const attach: NodeAttachment = (handle: NodeHandle) => {
    const binding: AttachmentBinding = {
      handle,
      a11yToken: opts.a11y !== undefined ? claimA11yToken(handle) : undefined,
      disposeReg: null,
    };
    bindings.add(binding);
    try {
      binding.disposeReg = registry.registerScoped(handle, {
        onClick: opts.onClick,
        onContextMenu: opts.onContextMenu,
        onDrag: opts.onDrag,
        onDragEvent: opts.onDragEvent,
        dragAxis: opts.dragAxis,
        onPressChange:
          opts.trackPress !== false || opts.onPressChange !== undefined
            ? (p, detail) => {
                if (opts.trackPress !== false) {
                  pressed(p);
                }
                opts.onPressChange?.(p, detail);
              }
            : undefined,
        onPressMove: opts.onPressMove,
        pressInScroll: opts.pressInScroll,
        onLongPress: opts.onLongPress,
        onHoverChange:
          opts.trackHover !== false
            ? (h) => {
                hovered(h);
              }
            : undefined,
      });
      syncBindingA11y(binding);
    } catch (err) {
      bindings.delete(binding);
      if (binding.a11yToken !== undefined) {
        const tok = binding.a11yToken;
        binding.a11yToken = undefined;
        try {
          removeA11yNode(handle, tok);
        } catch {
          // preserve primary error
        }
      }
      if (binding.disposeReg) {
        const disposeReg = binding.disposeReg;
        binding.disposeReg = null;
        try {
          disposeReg();
        } catch {
          // preserve primary error
        }
      }
      throw err;
    }

    return () => {
      pressed(false);
      hovered(false);
      bindings.delete(binding);
      if (binding.disposeReg) {
        const disposeReg = binding.disposeReg;
        binding.disposeReg = null;
        disposeReg();
      }
      if (binding.a11yToken !== undefined) {
        const tok = binding.a11yToken;
        binding.a11yToken = undefined;
        removeA11yNode(handle, tok);
      }
    };
  };

  scope.onCleanup(() => {
    for (const b of Array.from(bindings)) {
      bindings.delete(b);
      if (b.disposeReg) {
        const disposeReg = b.disposeReg;
        b.disposeReg = null;
        disposeReg();
      }
      if (b.a11yToken !== undefined) {
        const tok = b.a11yToken;
        b.a11yToken = undefined;
        removeA11yNode(b.handle, tok);
      }
    }
  });

  return {
    pressed,
    hovered,
    attach,
  };
}
