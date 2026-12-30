import { HitMode, taffy, type NodeHandle } from '@lim/ui-core';
import { LimNode, fixed, type Accessor } from '@lim/signals-runtime';
export function IconButton(p: {
  rect: Accessor<{ x: number; y: number; width: number; height: number }>;
  bind: (node: NodeHandle) => () => void;
}) {
  const t = taffy();
  return LimNode({
    style: () => {
      const r = p.rect();
      return {
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(r.x),
          top: t.LengthPercentageAuto.length(r.y),
        },
        size: { width: t.Dimension.length(r.width), height: t.Dimension.length(r.height) },
      };
    },
    visual: fixed({ hit: HitMode.Auto }),
    attach: p.bind,
  });
}
