import { hexColor4f, HitMode, skia, SlotKind, taffy, type NodeHandle } from '@lim/ui-core';
import {
  computed,
  createSlot,
  fixed,
  LimNode,
  type Accessor,
  type Scope,
} from '@lim/signals-runtime';
import { LimText, TextAlign } from '@lim/signals-widgets';
import { ensureTextFonts } from '../native/fonts';

type Props = {
  width: Accessor<number>;
  palette: Accessor<{ card: string; ink: string; action: string; label: string }>;
  title: string;
  retry: string;
  bindMessage: (node: NodeHandle) => () => void;
  bindRetry: (node: NodeHandle) => () => void;
};
export function RetryCard(scope: Scope, p: Props) {
  const t = taffy();
  const offset = createSlot(scope, SlotKind.Matrix, skia().Matrix.translate(0, 0));
  const box = (x: number, y: number, width: number, height: number) => ({
    position: t.Position.Absolute,
    inset: { left: t.LengthPercentageAuto.length(x), top: t.LengthPercentageAuto.length(y) },
    size: { width: t.Dimension.length(width), height: t.Dimension.length(height) },
  });
  const bg = (width: number, height: number, radius: number, color: string) => ({
    shape: { kind: 'RRect' as const, rect: { x: 0, y: 0, width, height }, radius },
    underlay: [{ op: 'shape' as const, paint: { color: hexColor4f(color), antiAlias: true } }],
  });
  const width = computed(() => Math.max(1, Math.min(448, p.width())));
  const caption = (
    text: string,
    font: number,
    maxWidth: Accessor<number>,
    ink: Accessor<string>,
  ) => {
    ensureTextFonts();
    return LimText(scope, {
      text: fixed(text),
      fontSize: fixed(font),
      fontWeight: fixed(700),
      lineHeight: fixed(1.45 * font),
      maxWidth,
      maxLines: fixed(1),
      textAlign: fixed(TextAlign.Center),
      color: () => hexColor4f(ink()),
    });
  };
  const centered = { alignItems: t.AlignItems.Center, justifyContent: t.JustifyContent.Center };
  const node = LimNode(
    {
      style: () => box(0, 0, width(), 148),
      visual: () => ({
        ...bg(width(), 148, 16, p.palette().card),
        hit: HitMode.PassThroughSelf,
        transform: offset.handle,
      }),
    },
    LimNode(
      {
        style: () => ({ ...box(0, 12, width(), 32), ...centered }),
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      caption(p.title, 16, width, () => p.palette().ink),
    ),
    LimNode({
      style: () => box(18, 44, Math.max(1, width() - 36), 44),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
      attach: p.bindMessage,
    }),
    LimNode(
      {
        style: () => ({ ...box((width() - 88) / 2, 94, 88, 38), ...centered }),
        visual: () => ({ ...bg(88, 38, 19, p.palette().action), hit: HitMode.SelfOnly }),
        onMountNode: (target) => {
          dispose = p.bindRetry(target);
        },
        onUnmountNode: () => dispose?.(),
      },
      caption(
        p.retry,
        14,
        () => 88,
        () => p.palette().label,
      ),
    ),
  );
  let dispose: (() => void) | undefined;
  return { node, offset: offset.handle };
}
