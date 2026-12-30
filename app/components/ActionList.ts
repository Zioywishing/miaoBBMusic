import { LimNode, For, createSlot, computed, fixed, type Scope } from '@lim/signals-runtime';
import { hexColor4f, HitMode, taffy, SlotKind, skia } from '@lim/ui-core';
import { LimText, TextAlign } from '@lim/signals-widgets';
import type { Accessor, LimChild } from '@lim/signals-runtime';
import type { NodeHandle } from '@lim/ui-core';
type Entry = { id: string; label: string };
type ListProps = {
  entries: Accessor<readonly Entry[]>;
  width: Accessor<number>;
  dark: Accessor<boolean>;
  horizontal?: boolean;
  rowHeight: number;
  font: number;
  weight?: number;
  leading?: number;
  outlined?: boolean;
  labelY: number;
  left: number;
  right: number;
  register: (handle: unknown) => void;
  bind: (key?: string) => { onMountNode: (node: NodeHandle) => void; onUnmountNode: () => void };
  decoration: (key: string) => LimChild;
};
export function ActionList(scope: Scope, props: ListProps) {
  const t = taffy();
  const offset = createSlot(scope, SlotKind.Matrix, skia().Matrix.translate(0, 0));
  props.register(offset.handle);
  const box = (x: number, y: number, width: number, height: number) => ({
    position: t.Position.Absolute,
    inset: { left: t.LengthPercentageAuto.length(x), top: t.LengthPercentageAuto.length(y) },
    size: { width: t.Dimension.length(Math.max(1, width)), height: t.Dimension.length(height) },
  });
  const width = props.width;
  const horizontal = props.horizontal;
  const cell = computed(() => width() / (horizontal ? props.entries().length : 1));
  const h = props.rowHeight;
  const height = computed(() => (horizontal ? h : h * props.entries().length));
  const color = () => hexColor4f(props.dark() ? '#eeeeee' : '#14161a');
  return LimNode(
    {
      ...props.bind(),
      style: () => box(0, 0, width(), height()),
      visual: () => ({
        transform: offset.handle,
        hit: HitMode.PassThroughSelf,
        shape: {
          kind: 'RRect',
          rect: { x: 0, y: 0, width: width(), height: height() },
          radius: 20,
        },
        underlay: [
          {
            op: 'shape',
            paint: { color: hexColor4f(props.dark() ? '#16171c' : '#fff'), antiAlias: true },
          },
          ...(props.outlined
            ? [
                {
                  op: 'shape' as const,
                  geometry: {
                    kind: 'RRect' as const,
                    rect: {
                      x: 0.5,
                      y: 0.5,
                      width: Math.max(0, width() - 1),
                      height: Math.max(0, height() - 1),
                    },
                    radius: 19.5,
                  },
                  paint: {
                    style: 'Stroke' as const,
                    strokeWidth: 1,
                    color: hexColor4f(props.dark() ? '#ffffff12' : '#0f172a12'),
                    antiAlias: true,
                  },
                },
              ]
            : []),
        ],
      }),
    },
    For({
      each: props.entries,
      key: (item) => item.id,
      children: (owner, item, index) => {
        const size = computed(() => (horizontal && cell() < 65 ? 12 : props.font));
        const labelWidth = computed(() =>
          Math.ceil(Math.max(1, cell() - props.left - props.right)),
        );
        const key = item().id;
        return LimNode(
          {
            ...props.bind(key),
            style: () =>
              box(horizontal ? cell() * index() : 0, horizontal ? 0 : h * index(), cell(), h),
            visual: fixed({ hit: HitMode.SelfOnly }),
          },
          props.decoration(key),
          LimNode(
            {
              style: () => ({
                ...box(props.left, props.labelY, labelWidth(), horizontal ? 30 : 32),
                flexDirection: t.FlexDirection.Column,
                justifyContent: horizontal ? t.JustifyContent.Center : t.JustifyContent.FlexStart,
              }),
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            LimText(owner, {
              text: () => item().label,
              fontSize: size,
              fontWeight: fixed(props.weight ?? 400),
              lineHeight: () => size() * (props.leading ?? 1.45),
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
