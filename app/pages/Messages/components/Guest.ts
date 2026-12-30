import { createSlot, fixed, LimNode, Show, type Scope } from '@lim/signals-runtime';
import { hexColor4f, HitMode, SlotKind, skia, taffy } from '@lim/ui-core';
import { LimText, TextAlign } from '@lim/signals-widgets';
import type { Row, WidgetTree } from '../../../contracts/sections';
import { colors } from '../../../theme/layout';

// The scrolling lane supplies the origin. Resizing the page or changing the
// pointing device only adjusts this group's geometry, never its login target.
type Card = Extract<Row, { kind: 'messageGate' }>;
export function Guest(scope: Scope, tree: WidgetTree) {
  const initial = tree.items()[0]!;
  const card = () => tree.items()[0]!.row as Card;
  const color = () => (tree.dark() ? colors.dark : colors.light);
  const t = taffy();
  const pos = createSlot(scope, SlotKind.Matrix, skia().Matrix.translate(0, 0));
  tree.position(scope, 'messageGate', pos.handle);
  const w = () => Math.max(1, Math.min(976, tree.state().snapshot?.frame?.width ?? tree.state().w));
  const abs = (x: number, y: number, width: number, height: number) => ({
    position: t.Position.Absolute,
    inset: { left: t.LengthPercentageAuto.length(x), top: t.LengthPercentageAuto.length(y) },
    size: { width: t.Dimension.length(width), height: t.Dimension.length(height) },
    alignItems: t.AlignItems.Center,
    justifyContent: t.JustifyContent.Center,
  });
  const ink = (
    text: () => string,
    size: number,
    bold: boolean,
    tone: 'ink' | 'muted' | 'label',
    width = w,
  ) =>
    LimText(scope, {
      text,
      fontSize: fixed(size),
      fontWeight: fixed(bold ? 600 : 400),
      lineHeight: fixed(size * (bold ? 1.5 : 1.45)),
      maxWidth: width,
      maxLines: fixed(1),
      textAlign: fixed(TextAlign.Center),
      color: () => hexColor4f(color()[tone]),
    });
  const ignore = fixed({ hit: HitMode.IgnoreSubtree });
  return LimNode(
    {
      ...tree.handle(initial.key),
      style: () => abs(0, 0, w(), card().body),
      visual: fixed({ hit: HitMode.PassThroughSelf, transform: pos.handle }),
    },
    LimNode(
      { style: () => abs((w() - 32) / 2, 0, 32, 32), visual: ignore },
      tree.outlet('messageIcon'),
    ),
    Show({
      when: () => card().title !== null,
      children: () =>
        LimNode(
          {
            style: () => abs(0, 45.6, w(), 31.2),
            visual: ignore,
          },
          ink(() => card().title ?? '', 20.8, true, 'ink'),
        ),
    }),
    LimNode(
      { style: () => abs(0, card().body - card().control - 34.24, w(), 20.64), visual: ignore },
      ink(() => card().hint, 13.76, false, 'muted'),
    ),
    LimNode(
      {
        ...tree.handle('@messageLogin'),
        style: () =>
          abs(
            (w() - Math.min(76, w())) / 2,
            card().body - card().control,
            Math.min(76, w()),
            card().control,
          ),
        visual: () => ({
          shape: {
            kind: 'RRect',
            rect: { x: 0, y: 0, width: Math.min(76, w()), height: card().control },
            radius: card().control / 2,
          },
          underlay: [
            { op: 'shape', paint: { color: hexColor4f(color().action), antiAlias: true } },
          ],
          hit: HitMode.SelfOnly,
        }),
      },
      ink(
        () => card().label,
        14,
        true,
        'label',
        () => Math.min(76, w()),
      ),
    ),
  );
}
