import {
  batch,
  createSlot,
  fixed,
  computed,
  shallowArrayEqual,
  Show,
  For,
  LimNode,
  signal,
  untrack,
  watch,
  type Accessor,
  type Scope,
} from '@lim/signals-runtime';
import {
  SlotKind,
  skia,
  hexColor4f,
  HitMode,
  taffy,
  type NodeHandle,
  type Vec2,
  type Vec4,
} from '@lim/ui-core';
import { LimText, TextAlign, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { ensureTextFonts } from '../native/fonts';
import { createMatrixTweenController, createScalarTweenController } from '../native/motion';
import { screen, colors } from '../theme/layout';
import { DURATION } from '../theme/motion';
import { color4f, resolvePalette } from '../theme/tokens';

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
  reduced: Accessor<boolean>;
  interactions: InteractionRegistry;
  nowMs?: (() => number) | undefined;
  onDismiss?: (() => void) | undefined;
  labels: readonly [string, string];
  placeholder: string;
};

type DialogPhase = 'closed' | 'opening' | 'open' | 'closing';

const STANDARD_DURATION_SECS = DURATION.standard / 1000;
const CLOSED_MATRIX: Vec4 = [0.98, 0.98, 0, 8];
const OPEN_MATRIX: Vec4 = [1, 1, 0, 0];
const IMMEDIATE_CLOSE_MIN_ALPHA = 0.01;

export function Dialog(owner: Scope, p: Props) {
  // Native lim-motion driven transform + opacity pair per dialog overlay plane.
  const matrix = createSlot(owner, SlotKind.Matrix, skia().Matrix.identity());
  const opacity = createSlot(owner, SlotKind.Scalar, 0);
  const matrixTween = createMatrixTweenController(owner, matrix.handle, {
    pivot: [0, 0],
    initial: CLOSED_MATRIX,
    curve: 'ease',
    durationSecs: STANDARD_DURATION_SECS,
  });
  const opacityTween = createScalarTweenController(owner, opacity.handle, {
    initial: 0,
    curve: 'ease',
    durationSecs: STANDARD_DURATION_SECS,
  });

  const t = taffy();
  const palette = () => (p.dark() ? colors.dark : colors.light);
  const tokenPalette = () => resolvePalette(p.dark());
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

  let phase: DialogPhase = 'closed';
  let activeKey: string | null = null;
  let center: Vec2 = [0, 0];
  const closingSig = signal(false);

  const handleOpenSettled = (): void => {
    if (owner.disposed || owner.closing) return;
    if (phase === 'opening') {
      phase = 'open';
    }
  };

  const handleCloseSettled = (): void => {
    if (owner.disposed || owner.closing) return;
    if (phase !== 'closing') return;
    batch(() => {
      phase = 'closed';
      activeKey = null;
      closingSig(false);
    });
  };

  watch(
    owner,
    () => {
      const f = p.frame();
      return [
        f ? (f.edit ? 'input' : 'confirm') + f.presentation : null,
        f?.closing ?? false,
        f ? (f.left + f.right) * 0.5 : 0,
        f ? (f.top + f.bottom) * 0.5 : 0,
        p.reduced(),
      ] as const;
    },
    ([key, isClosing, cx, cy, isReduced]) => {
      if (key === null) {
        if (phase !== 'closed') {
          phase = 'closed';
          activeKey = null;
          closingSig(false);
          matrixTween.snap(CLOSED_MATRIX, center);
          opacityTween.snap(0);
        }
        return;
      }

      center = [cx, cy];

      if (isClosing) {
        if (isReduced || phase === 'closed') {
          phase = 'closed';
          activeKey = null;
          closingSig(false);
          matrixTween.snap(CLOSED_MATRIX, center);
          opacityTween.snap(0);
          return;
        }
        if (phase !== 'closing' || activeKey !== key) {
          phase = 'closing';
          activeKey = key;
          closingSig(true);
          const curOpacity = opacityTween.current();
          const fromOpacity = curOpacity <= 1e-4 ? IMMEDIATE_CLOSE_MIN_ALPHA : undefined;
          matrixTween.start(CLOSED_MATRIX, {
            durationSecs: STANDARD_DURATION_SECS,
            curve: 'ease',
            pivot: center,
            reducedMotion: false,
          });
          opacityTween.start(
            0,
            {
              durationSecs: STANDARD_DURATION_SECS,
              curve: 'ease',
              ...(fromOpacity !== undefined ? { from: fromOpacity } : {}),
              reducedMotion: false,
            },
            handleCloseSettled,
          );
        }
        return;
      }

      // Opening or open
      const keyChanged = activeKey !== key;
      if (isReduced) {
        phase = 'open';
        activeKey = key;
        closingSig(false);
        matrixTween.snap(OPEN_MATRIX, center);
        opacityTween.snap(1);
      } else if (phase === 'closed' || keyChanged) {
        phase = 'opening';
        activeKey = key;
        closingSig(false);
        matrixTween.start(OPEN_MATRIX, {
          durationSecs: STANDARD_DURATION_SECS,
          curve: 'ease',
          pivot: center,
          from: CLOSED_MATRIX,
          reducedMotion: false,
        });
        opacityTween.start(
          1,
          {
            durationSecs: STANDARD_DURATION_SECS,
            curve: 'ease',
            from: 0,
            reducedMotion: false,
          },
          handleOpenSettled,
        );
      } else if (phase === 'closing') {
        // Reopened mid-close: retarget from live values and invalidate stale close runId.
        phase = 'opening';
        closingSig(false);
        matrixTween.start(OPEN_MATRIX, {
          durationSecs: STANDARD_DURATION_SECS,
          curve: 'ease',
          pivot: center,
          reducedMotion: false,
        });
        opacityTween.start(
          1,
          {
            durationSecs: STANDARD_DURATION_SECS,
            curve: 'ease',
            reducedMotion: false,
          },
          handleOpenSettled,
        );
      } else {
        matrixTween.setPivot(center);
      }
    },
    { immediate: true, equals: shallowArrayEqual },
  );

  let read: (() => object) | undefined;
  const node = Show({
    when: () =>
      p.frame() ? (p.frame()!.edit ? 'input' : 'confirm') + p.frame()!.presentation : undefined,
    keyed: true,
    children: (scope) => {
      const initial = p.frame()!;
      const dimensions = computed(() => dialogBoxes(p.frame() ?? initial));
      const scrimInteractive = useInteractive(scope, p.interactions, {
        onClick: () => {
          if (untrack(() => p.frame()?.closing ?? false)) return;
          p.onDismiss?.();
        },
        trackPress: false,
        trackHover: false,
      });
      const capture = () => ({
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
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        LimNode({
          style: fixed(screen),
          visual: () => ({
            hit: p.frame()?.closing ? HitMode.IgnoreSubtree : HitMode.SelfOnly,
            layer: { opacity: opacity.handle },
            content: [{ op: 'shape', paint: { color: color4f(tokenPalette().scrim) } }],
          }),
          attach: scrimInteractive.attach,
        }),
        LimNode(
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
            children: (itemOwner, id, index) => {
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
                  (() => {
                    ensureTextFonts();
                    return LimText(itemOwner, {
                      text: fixed(p.labels[primary ? 1 : 0]),
                      fontSize: fixed(14),
                      fontWeight: fixed(700),
                      lineHeight: fixed(20.3),
                      maxWidth: () => Math.max(1, Math.ceil(width())),
                      maxLines: fixed(1),
                      textAlign: fixed(TextAlign.Center),
                      color: () => hexColor4f(primary ? palette().label : palette().ink),
                    });
                  })(),
                ),
              );
            },
          }),
        ),
      );
    },
  });
  return {
    node,
    current: () => read?.(),
    active: () =>
      phase === 'opening' ||
      phase === 'closing' ||
      opacityTween.isActive() ||
      matrixTween.isActive(),
    isClosing: () => closingSig(),
  };
}
