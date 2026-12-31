import {
  createSlot,
  fixed,
  computed,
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
  type Matrix3,
  type NodeHandle,
} from '@lim/ui-core';
import { LimText, TextAlign, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { ensureTextFonts } from '../native/fonts';
import { screen, colors } from '../theme/layout';
import { DURATION, easeCurve } from '../theme/motion';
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

function dialogMatrix(cx: number, cy: number, progress: number): Matrix3 {
  const k = 1 - Math.max(0, Math.min(1, progress));
  if (k <= 0) return skia().Matrix.identity();
  const scale = 1 - 0.02 * k;
  return [scale, 0, cx * (1 - scale), 0, scale, cy * (1 - scale) + 8 * k, 0, 0, 1];
}

export function Dialog(owner: Scope, p: Props) {
  // One TS-driven transform + opacity pair per dialog overlay plane. Stays alive
  // across interruptions so the departing binding unsubscribes cleanly.
  const matrix = createSlot(owner, SlotKind.Matrix, skia().Matrix.identity());
  const opacity = createSlot(owner, SlotKind.Scalar, 0);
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
  let currentProgress = 0;
  let originProgress = 0;
  let startedAt: number | null = null;
  let activeKey: string | null = null;
  let centerX = 0;
  let centerY = 0;
  const closingSig = signal(false);

  const resolveNow = (): number | null => {
    const raw = p.nowMs?.();
    return raw !== undefined && Number.isFinite(raw) ? raw : null;
  };

  function applySlots(progress: number): void {
    const clamped = Math.max(0, Math.min(1, progress));
    currentProgress = clamped;
    if (!matrix.disposed) {
      matrix.set(dialogMatrix(centerX, centerY, clamped));
    }
    if (!opacity.disposed) {
      opacity.set(clamped);
    }
  }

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
          currentProgress = 0;
          originProgress = 0;
          startedAt = null;
          activeKey = null;
          closingSig(false);
          applySlots(0);
        }
        return;
      }

      centerX = cx;
      centerY = cy;

      if (isClosing) {
        if (isReduced || phase === 'closed') {
          phase = 'closed';
          currentProgress = 0;
          originProgress = 0;
          startedAt = null;
          activeKey = null;
          closingSig(false);
          applySlots(0);
          return;
        }
        if (phase !== 'closing' || activeKey !== key) {
          phase = 'closing';
          originProgress = currentProgress > 0 ? currentProgress : 1;
          startedAt = resolveNow();
          activeKey = key;
          closingSig(true);
          applySlots(originProgress);
        }
        return;
      }

      // Opening or open
      const keyChanged = activeKey !== key;
      if (isReduced) {
        phase = 'open';
        originProgress = 1;
        startedAt = null;
        activeKey = key;
        closingSig(false);
        applySlots(1);
      } else if (phase === 'closed' || keyChanged) {
        phase = 'opening';
        originProgress = 0;
        startedAt = resolveNow();
        activeKey = key;
        closingSig(false);
        applySlots(0);
      } else if (phase === 'closing') {
        phase = 'opening';
        originProgress = currentProgress;
        startedAt = resolveNow();
        closingSig(false);
        applySlots(currentProgress);
      }
    },
  );

  function sample(nowMs: number): boolean {
    if (phase !== 'opening' && phase !== 'closing') {
      return false;
    }
    if (untrack(p.reduced)) {
      const target = phase === 'opening' ? 1 : 0;
      phase = target === 1 ? 'open' : 'closed';
      startedAt = null;
      closingSig(false);
      applySlots(target);
      return false;
    }
    if (startedAt === null) {
      startedAt = nowMs;
      return true;
    }
    const elapsed = Math.max(0, nowMs - startedAt);
    const done = elapsed >= DURATION.standard;
    const eased = done ? 1 : easeCurve(elapsed / DURATION.standard);
    if (phase === 'opening') {
      applySlots(done ? 1 : originProgress + (1 - originProgress) * eased);
      if (done) {
        phase = 'open';
        startedAt = null;
        return false;
      }
      return true;
    }
    applySlots(done ? 0 : originProgress * (1 - eased));
    if (done) {
      phase = 'closed';
      originProgress = 0;
      startedAt = null;
      activeKey = null;
      closingSig(false);
      return false;
    }
    return true;
  }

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
    sample,
    active: () => phase === 'opening' || phase === 'closing',
    isClosing: () => closingSig(),
  };
}
