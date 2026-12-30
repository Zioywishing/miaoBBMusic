import {
  createSlot,
  fixed,
  computed,
  Show,
  For,
  LimNode,
  type Accessor,
  type Scope,
} from '@lim/signals-runtime';
import { SlotKind, skia, hexColor4f, HitMode, taffy, type NodeHandle } from '@lim/ui-core';
import { LimText, TextAlign } from '@lim/signals-widgets';
import { screen, colors } from '../theme/layout';

export type DialogBounds = {
  presentation: number;
  left: number;
  top: number;
  right: number;
  bottom: number;
  edit: boolean;
  closing: boolean;
};
export function dialogBoxes(frame: DialogBounds) {
  const width = Math.min(416, Math.max(1, frame.right - frame.left - 32));
  const height = Math.min(frame.bottom - frame.top, frame.edit ? 188 : 158);
  const x = (frame.left + frame.right - width) / 2,
    y = (frame.top + frame.bottom - height) / 2;
  const inline = frame.edit && height < 136 && width >= 286;
  const compact = height < 188,
    pad = compact ? 12 : 20;
  const inner = Math.max(1, width - pad * 2),
    left = x + pad;
  const controls = height < 158 ? 48 : frame.edit ? height - 110 : 68;
  const head = Math.max(0, height - controls - (frame.edit && !inline ? 44 : 0));
  const bw = inline ? 52 : Math.max(0, Math.min(80, (inner - 8) / 2));
  const by = compact ? y + height - controls / 2 - 19 : y + height - 58;
  const lines = head < 43 ? 1 : frame.edit || head < 68 ? 2 : 3;
  const buttons = left + inner - 8 - 2 * bw;
  return {
    x,
    y,
    width,
    height,
    buttons,
    bw,
    by,
    heading: [left + 2, y + (compact ? (head - lines * 22) / 2 : 20), inner - 4, lines],
    input: frame.edit
      ? [left, inline ? by - 3 : y + head, inline ? Math.max(1, buttons - left - 8) : inner]
      : null,
  };
}
type Props = {
  frame: Accessor<DialogBounds | undefined>;
  dark: Accessor<boolean>;
  labels: readonly [string, string];
  placeholder: string;
};
export function Dialog(owner: Scope, p: Props) {
  // One host-driven transform per overlay plane. It stays alive across
  // interruptions so the departing binding can unsubscribe before disposal.
  const matrix = createSlot(owner, SlotKind.Matrix, skia().Matrix.translate(0, 0));
  const opacity = createSlot(owner, SlotKind.Scalar, 1);
  const t = taffy();
  const palette = () => (p.dark() ? colors.dark : colors.light);
  const box = (x: number, y: number, w: number, h: number) => ({
    position: t.Position.Absolute,
    inset: { left: t.LengthPercentageAuto.length(x), top: t.LengthPercentageAuto.length(y) },
    size: { width: t.Dimension.length(Math.max(0, w)), height: t.Dimension.length(Math.max(0, h)) },
  });
  const fill = (w: number, h: number, r: number, color: string) => ({
    shape: { kind: 'RRect' as const, rect: { x: 0, y: 0, width: w, height: h }, radius: r },
    underlay: [{ op: 'shape' as const, paint: { color: hexColor4f(color), antiAlias: true } }],
  });
  const handles = new Map<string, NodeHandle>();
  const bind = (key: string) => ({
    onMountNode: (node: NodeHandle) => {
      handles.set(key, node);
    },
    onUnmountNode: () => {
      handles.delete(key);
    },
  });
  let read: (() => object) | undefined;
  const node = Show({
    when: () =>
      p.frame() ? (p.frame()!.edit ? 'input' : 'confirm') + p.frame()!.presentation : undefined,
    keyed: true,
    children: (scope) => {
      const initial = p.frame()!;
      const dimensions = computed(() => dialogBoxes(p.frame() ?? initial));
      const capture = () => ({
        matrix: matrix.handle,
        opacity: opacity.handle,
        card: handles.get('card'),
        content: handles.get('content'),
        cancel: handles.get('cancel'),
        submit: handles.get('submit'),
        heading: dimensions().heading,
        input: dimensions().input,
        placeholder: p.placeholder,
      });
      read = capture;
      scope.onCleanup(() => {
        if (read === capture) read = undefined;
      });
      return LimNode(
        {
          style: fixed(screen),
          visual: () => ({
            hit: p.frame()?.closing ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
            transform: matrix.handle,
            layer: { opacity: opacity.handle },
          }),
        },
        LimNode({
          ...bind('card'),
          style: () => {
            const d = dimensions();
            return box(d.x, d.y, d.width, d.height);
          },
          visual: () => ({
            ...fill(dimensions().width, dimensions().height, 28, palette().card),
            hit: HitMode.SelfOnly,
          }),
        }),
        LimNode({
          style: fixed(screen),
          visual: fixed({ hit: HitMode.PassThroughSelf }),
          attach: (node) => {
            handles.set('content', node);
            return () => {
              handles.delete('content');
            };
          },
        }),
        For({
          each: () => ['cancel', 'submit'] as const,
          key: (id) => id,
          children: (owner, id, index) => {
            const primary = id() === 'submit';
            const width = computed(() => dimensions().bw);
            return LimNode(
              {
                ...bind(id()),
                style: () => {
                  const d = dimensions();
                  return box(d.buttons + index() * (d.bw + 8), d.by - 3, d.bw, 44);
                },
                visual: fixed({ hit: HitMode.SelfOnly }),
              },
              LimNode(
                {
                  style: () => ({
                    ...box(0, 3, width(), 38),
                    alignItems: t.AlignItems.Center,
                    justifyContent: t.JustifyContent.Center,
                  }),
                  visual: () => ({
                    ...fill(width(), 38, 19, primary ? palette().action : palette().soft),
                    hit: HitMode.IgnoreSubtree,
                  }),
                },
                LimText(owner, {
                  text: fixed(p.labels[primary ? 1 : 0]),
                  fontSize: fixed(14),
                  fontWeight: fixed(700),
                  lineHeight: fixed(20.3),
                  maxWidth: () => Math.max(1, Math.ceil(width())),
                  maxLines: fixed(1),
                  textAlign: fixed(TextAlign.Center),
                  color: () => hexColor4f(primary ? palette().label : palette().ink),
                }),
              ),
            );
          },
        }),
      );
    },
  });
  return { node, current: () => read?.() };
}
