import { engine, hexColor4f, HitMode, NodeShapeKind, SlotKind } from '@lim/ui-core';
import { createSlot, LimNode, watch, type Accessor, type Scope } from '@lim/signals-runtime';
import { createScalarTweenController } from '../native/motion';
import { bindMotionMapping } from '../native/motionMapping';
import { screen } from '../theme/layout';
import { DURATION } from '../theme/motion';

/** The target follows spatial changes directly. Retarget only on keyboard focus changes. */
export function FocusRing(scope: Scope, dark: Accessor<boolean>, reduced: Accessor<boolean>) {
  const target = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const origin = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const current = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const outline = createSlot(scope, SlotKind.Vec4, [0, 0, 0, 0]);
  const progress = createSlot(scope, SlotKind.Scalar, 1);
  const opacity = createSlot(scope, SlotKind.Scalar, 0);
  const params = { durationSecs: DURATION.micro / 1000, curve: 'ease' as const };
  const fade = createScalarTweenController(scope, opacity.handle, { ...params, initial: 0 });
  const move = createScalarTweenController(scope, progress.handle, { ...params, initial: 1 });
  let shown = false;
  function settle() {
    move.snap(1);
    fade.snap(shown ? 1 : 0);
  }
  watch(scope, reduced, (enabled) => {
    if (enabled) settle();
  });
  bindMotionMapping(scope, (m) => {
    const p = m.read(progress.handle);
    const coord = (i: number) => m.lerp(m.read(origin.handle, i), m.read(target.handle, i), p);
    const x = coord(0),
      y = coord(1),
      w = coord(2),
      h = coord(3);
    m.write(current.handle, x, y, w, h);
    m.write(outline.handle, m.sub(x, 3), m.sub(y, 3), m.add(w, 6), m.add(h, 6));
  });
  return {
    rect: target.handle,
    outline: outline.handle,
    change(visible: boolean) {
      shown = visible;
      if (reduced()) return settle();
      const alpha = engine().getSlot(opacity.handle);
      if (visible && alpha > 0) {
        origin.set(engine().getSlot(current.handle));
        move.start(1, { from: 0, ...params });
      } else if (visible) move.snap(1);
      fade.start(visible ? 1 : 0, { ...params, from: alpha });
    },
    node: LimNode({
      style: () => screen,
      visual: () => ({
        hit: HitMode.IgnoreSubtree,
        zIndex: 200,
        layer: { opacity: opacity.handle },
        shape: { kind: NodeShapeKind.SlotRRect, rect: outline.handle, radius: 16 },
        content: [
          {
            op: 'shape',
            paint: {
              style: 'Stroke',
              strokeWidth: 2,
              antiAlias: true,
              color: hexColor4f(dark() ? '#ff7aa8' : '#fb7299'),
            },
          },
        ],
      }),
    }),
  };
}
