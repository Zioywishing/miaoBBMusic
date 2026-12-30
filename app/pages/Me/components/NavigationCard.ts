import { LimNode, For, createSlot, computed, fixed, type Scope } from '@lim/signals-runtime';
import { hexColor4f, HitMode, taffy, SlotKind, skia } from '@lim/ui-core';
import { LimText, TextAlign } from '@lim/signals-widgets';
import type { WidgetTree, Row } from '../../../contracts/sections';

type Card = Extract<Row, { kind: 'links' | 'shortcuts' }>;
export function NavigationCard(scope: Scope, tree: WidgetTree, id: string, card: Card) {
  const t = taffy();
  const offset = createSlot(scope, SlotKind.Matrix, skia().Matrix.translate(0, 0));
  tree.position(scope, card.kind, offset.handle);
  const box = (x: number, y: number, width: number, height: number) => ({
    position: t.Position.Absolute,
    inset: { left: t.LengthPercentageAuto.length(x), top: t.LengthPercentageAuto.length(y) },
    size: { width: t.Dimension.length(Math.max(1, width)), height: t.Dimension.length(height) },
  });
  const width = computed(() => tree.state().snapshot?.frame?.width ?? 1);
  const horizontal = card.kind === 'shortcuts';
  const cell = computed(() => width() / (horizontal ? card.items.length : 1));
  const h = card.rowHeight;
  const color = () => hexColor4f(tree.dark() ? '#eeeeee' : '#14161a');
  return LimNode(
    {
      ...tree.handle(id),
      style: () => box(0, 0, width(), card.height),
      visual: () => ({
        transform: offset.handle,
        hit: HitMode.PassThroughSelf,
        shape: {
          kind: 'RRect',
          rect: { x: 0, y: 0, width: width(), height: card.height },
          radius: 20,
        },
        underlay: [
          {
            op: 'shape',
            paint: { color: hexColor4f(tree.dark() ? '#16171c' : '#fff'), antiAlias: true },
          },
        ],
      }),
    },
    For({
      each: () => card.items,
      key: (item) => item.dest,
      children: (owner, item, index) => {
        const size = computed(() => (horizontal ? (cell() < 65 ? 12 : 14) : 16));
        const labelWidth = computed(() =>
          Math.ceil(Math.max(1, horizontal ? cell() : cell() - 102)),
        );
        const key = card.kind + '.' + item().dest;
        return LimNode(
          {
            ...tree.handle('@' + key),
            style: () =>
              box(horizontal ? cell() * index() : 0, horizontal ? 0 : h * index(), cell(), h),
            visual: fixed({ hit: HitMode.SelfOnly }),
          },
          tree.outlet(key + '.icons'),
          LimNode(
            {
              style: () => ({
                ...box(
                  horizontal ? 0 : 54,
                  horizontal ? 50 : 18,
                  labelWidth(),
                  horizontal ? 30 : 32,
                ),
                flexDirection: t.FlexDirection.Column,
                justifyContent: horizontal ? t.JustifyContent.Center : t.JustifyContent.FlexStart,
              }),
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            LimText(owner, {
              text: () => item().label,
              fontSize: size,
              fontWeight: fixed(400),
              lineHeight: () => size() * 1.45,
              color,
              maxWidth: labelWidth,
              maxLines: fixed(1),
              textAlign: fixed(horizontal ? TextAlign.Center : TextAlign.Left),
            }),
          ),
        );
      },
    }),
  );
}
