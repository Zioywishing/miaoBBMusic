import { createSlot, fixed, LimNode, Show, signal, type Scope } from '@lim/signals-runtime';
import { hexColor4f, HitMode, skia, SlotKind, taffy } from '@lim/ui-core';
import {
  A11yRole,
  LimText,
  TextAlign,
  useInteractive,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import { ensureTextFonts } from '../native/fonts';
import { emitUiIntent } from '../native/uiIntents';
import { colors } from '../theme/layout';
import { DURATION, easeCurve } from '../theme/motion';
import { isPrimary } from './Chrome';
import type { Shell, ShellState } from './Shell';

type Expiration = Readonly<{ epoch: number; revision: number; expired: boolean }>;

const BANNER_TRAVEL_DP = -8;

// The shell samples the notification only while holding the engine. Dismissing
// it retires both interactive targets immediately, while the 120 ms exit keeps
// the frozen paint cleanly fading and sliding upward.
export function SessionBanner(scope: Scope, ui: Shell, interactions: InteractionRegistry) {
  const scene = signal<{ key: number; active: boolean } | null>(null);
  const t = taffy();
  const palette = () => (ui.dark() ? colors.dark : colors.light);
  const width = () => Math.max(1, Math.min(400, ui.width() - 32));
  const box = (left: number, top: number, w: number, h: number) => ({
    position: t.Position.Absolute,
    inset: { left: t.LengthPercentageAuto.length(left), top: t.LengthPercentageAuto.length(top) },
    size: { width: t.Dimension.length(Math.max(0, w)), height: t.Dimension.length(h) },
  });

  const matrixSlot = createSlot(
    scope,
    SlotKind.Matrix,
    skia().Matrix.translate(0, BANNER_TRAVEL_DP),
  );
  const alphaSlot = createSlot(scope, SlotKind.Scalar, 0);

  let value = 0;
  let from = 0;
  let target = 0;
  let startMs: number | null = null;
  let running = false;
  let epoch = -1;

  function applySlots(): void {
    alphaSlot.set(value);
    const dy = BANNER_TRAVEL_DP * (1 - value);
    matrixSlot.set(Math.abs(dy) > 1e-4 ? skia().Matrix.translate(0, dy) : skia().Matrix.identity());
  }

  function animateTo(nextTarget: number, reduced: boolean, nowMs: number): void {
    if (reduced) {
      value = nextTarget;
      from = nextTarget;
      target = nextTarget;
      startMs = null;
      running = false;
      applySlots();
      return;
    }
    if (Math.abs(target - nextTarget) > 1e-5) {
      from = value;
      target = nextTarget;
      startMs = nowMs;
      running = Math.abs(value - nextTarget) > 1e-4;
      applySlots();
    }
  }

  const node = Show({
    when: () => scene()?.key,
    keyed: true,
    children: (childScope) => {
      const loginInteractive = useInteractive(childScope, interactions, {
        onClick: () => {
          if (!scene()?.active) return;
          emitUiIntent({ kind: 'go', route: 'login' });
        },
        trackPress: false,
        trackHover: false,
        a11y: { role: A11yRole.Button, label: '登录已过期，点此重新登录' },
      });
      const dismissInteractive = useInteractive(childScope, interactions, {
        onClick: () => {
          if (!scene()?.active) return;
          emitUiIntent({ kind: 'run', command: 'ui.dismissSessionExpired' });
        },
        trackPress: false,
        trackHover: false,
        a11y: { role: A11yRole.Button, label: '关闭登录过期提示' },
      });
      const actionable = () => ({
        hit: scene()?.active ? HitMode.SelfOnly : HitMode.IgnoreSubtree,
      });
      return LimNode(
        {
          style: () => box((ui.width() - width()) / 2, ui.top() + 8, width(), 48),
          visual: () => ({
            hit:
              scene()?.active && !ui.compositeCover()
                ? HitMode.PassThroughSelf
                : HitMode.IgnoreSubtree,
            transform: matrixSlot.handle,
            layer: { opacity: ui.compositeCover() ? 0 : alphaSlot.handle },
            shape: { kind: 'RRect', rect: { x: 0, y: 0, width: width(), height: 48 }, radius: 24 },
            underlay: [
              { op: 'shape', paint: { color: hexColor4f(palette().surface), antiAlias: true } },
            ],
          }),
        },
        LimNode(
          {
            style: () => box(16, 13, width() - 64, 21),
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          (() => {
            ensureTextFonts();
            return LimText(childScope, {
              text: fixed('登录已过期，点此重新登录'),
              fontSize: fixed(14),
              fontWeight: fixed(400),
              lineHeight: fixed(20.3),
              textAlign: fixed(TextAlign.Left),
              maxWidth: () => Math.max(1, width() - 64),
              maxLines: fixed(1),
              color: () => hexColor4f(palette().ink),
            });
          })(),
        ),
        LimNode({
          attach: loginInteractive.attach,
          style: () => box(0, 0, width() - 48, 48),
          visual: actionable,
        }),
        LimNode({
          attach: dismissInteractive.attach,
          style: () => box(width() - 48, 0, 48, 48),
          visual: () => ({
            ...actionable(),
            content: [
              {
                op: 'shape',
                geometry: {
                  kind: 'Path',
                  commands: [
                    { op: 'moveTo', x: 20, y: 20 },
                    { op: 'lineTo', x: 28, y: 28 },
                    { op: 'moveTo', x: 28, y: 20 },
                    { op: 'lineTo', x: 20, y: 28 },
                  ],
                },
                paint: {
                  color: hexColor4f(palette().muted),
                  style: 'Stroke',
                  strokeWidth: 1,
                  strokeCap: 'Round',
                  antiAlias: true,
                },
              },
            ],
          }),
        }),
      );
    },
  });

  function present(s: ShellState, notice: Expiration, nowMs: number): void {
    const prior = scene();
    const eligible = isPrimary(s.route) && !s.fullscreen;
    const active = eligible && notice.expired;
    const sameEpoch = epoch === notice.epoch;
    epoch = notice.epoch;

    if (!eligible) {
      if (prior) scene(null);
      if (value !== 0 || target !== 0 || running) {
        animateTo(0, true, nowMs);
      }
      return;
    }

    if (active) {
      const key = notice.revision;
      if (prior?.key !== key || !prior.active) {
        scene({ key, active: true });
      }
      animateTo(1, s.reduced, nowMs);
      return;
    }

    if (prior && sameEpoch && !s.reduced && (value > 0.001 || running)) {
      if (prior.active) {
        scene({ key: prior.key, active: false });
      }
      animateTo(0, false, nowMs);
      return;
    }

    if (prior) scene(null);
    if (value !== 0 || target !== 0 || running) {
      animateTo(0, true, nowMs);
    }
  }

  function active(): boolean {
    return running;
  }

  function sample(nowMs: number): boolean {
    if (!running) {
      return false;
    }
    if (ui.reduced()) {
      value = target;
      from = target;
      startMs = null;
      running = false;
      applySlots();
      if (target <= 0.001) scene(null);
      return false;
    }
    if (startMs === null) {
      startMs = nowMs;
      return true;
    }
    const elapsed = Math.max(0, nowMs - startMs);
    if (elapsed >= DURATION.micro) {
      value = target;
      from = target;
      startMs = null;
      running = false;
      applySlots();
      if (target <= 0.001) scene(null);
      return false;
    }
    const p = easeCurve(elapsed / DURATION.micro);
    value = from + (target - from) * p;
    applySlots();
    return true;
  }

  return {
    node,
    present,
    active,
    sample,
  };
}
