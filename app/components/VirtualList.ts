import { HitMode, SlotKind, taffy, type NodeHandle } from '@lim/ui-core';
import {
  createSlot,
  LimNode,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { fill, screen } from '../theme/layout';

type ListProps = {
  children: LimChild;
  height: Accessor<number>;
  scrolling: Accessor<boolean>;
  capture: (node: NodeHandle) => void;
  footer: LimChild;
};

// The scope owns the slot and its visual. Only the native recognizer writes
// the sampled offset. Items are sections, never all the cells of a long list.
export function VirtualList(scope: Scope, p: ListProps) {
  const scroll = createSlot(scope, SlotKind.Vec2, [0, 0]);
  const node = LimNode(
    {
      style: () =>
        p.scrolling()
          ? { ...screen, size: { width: fill.width, height: taffy().Dimension.length(p.height()) } }
          : screen,
      visual: () =>
        p.scrolling()
          ? { scroll: scroll.handle, clip: 'Children', hit: HitMode.Auto }
          : { hit: HitMode.PassThroughSelf },
      onMountNode: p.capture,
    },
    p.children,
    p.footer,
  );
  return { node, offset: scroll.handle };
}

export function NativePart(attach: (node: NodeHandle) => () => void) {
  return LimNode({ style: fixed(screen), visual: fixed({ hit: HitMode.PassThroughSelf }), attach });
}
