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

type LegacyListProps = {
  children: LimChild;
  height: Accessor<number>;
  scrolling: Accessor<boolean>;
  capture: (node: NodeHandle) => void;
  footer: LimChild;
};

// Temporary bridge scroll plane for unmigrated legacy Rust pages in MainLayout.
export function LegacyScrollPlane(scope: Scope, p: LegacyListProps) {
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
