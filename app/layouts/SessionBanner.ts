import { fixed, LimNode, Show, signal } from '@lim/signals-runtime';
import { hexColor4f, HitMode, taffy, type NodeHandle, type SlotHandle } from '@lim/ui-core';
import { LimText, TextAlign } from '@lim/signals-widgets';
import { colors } from '../theme/layout';
import { isPrimary } from './Chrome';
import type { Shell, ShellState } from './Shell';

export type BannerMotion = { matrix: SlotHandle<'matrix'>; alpha: SlotHandle<'scalar'> };
type Expiration = Readonly<{ epoch: number; revision: number; expired: boolean }>;

// The shell samples the notification only while holding the engine. Dismissing
// it retires both bindings immediately, while the exit keeps the old paint.
export function SessionBanner(ui: Shell, slots?: BannerMotion | null) {
  const scene = signal<{ key: number; active: boolean } | null>(null);
  const t = taffy();
  const palette = () => (ui.dark() ? colors.dark : colors.light);
  const width = () => Math.max(1, Math.min(400, ui.width() - 32));
  const box = (left: number, top: number, w: number, h: number) => ({
    position: t.Position.Absolute,
    inset: { left: t.LengthPercentageAuto.length(left), top: t.LengthPercentageAuto.length(top) },
    size: { width: t.Dimension.length(Math.max(0, w)), height: t.Dimension.length(h) },
  });
  const actions = new Map<string, NodeHandle>();
  const bind = (key: string) => ({
    onMountNode(node: NodeHandle) {
      actions.set(key, node);
    },
    onUnmountNode() {
      actions.delete(key);
    },
  });
  const actionable = () => ({ hit: scene()?.active ? HitMode.SelfOnly : HitMode.IgnoreSubtree });
  const node = Show({
    when: () => scene()?.key,
    keyed: true,
    children: (scope) =>
      LimNode(
        {
          style: () => box((ui.width() - width()) / 2, ui.top() + 8, width(), 48),
          visual: () => ({
            hit:
              scene()?.active && !ui.compositeCover()
                ? HitMode.PassThroughSelf
                : HitMode.IgnoreSubtree,
            transform: slots!.matrix,
            layer: { opacity: ui.compositeCover() ? 0 : slots!.alpha },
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
          LimText(scope, {
            text: fixed('登录已过期，点此重新登录'),
            fontSize: fixed(14),
            fontWeight: fixed(400),
            lineHeight: fixed(20.3),
            textAlign: fixed(TextAlign.Left),
            maxWidth: () => Math.max(1, width() - 64),
            maxLines: fixed(1),
            color: () => hexColor4f(palette().ink),
          }),
        ),
        LimNode({ ...bind('login'), style: () => box(0, 0, width() - 48, 48), visual: actionable }),
        LimNode({
          ...bind('dismiss'),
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
      ),
  });
  let epoch = -1;
  function present(s: ShellState, notice: Expiration) {
    const prior = scene();
    const active = notice.expired;
    const exiting = prior && epoch === notice.epoch && !s.reduced && s.retainingBanner;
    epoch = notice.epoch;
    if (!slots || !isPrimary(s.route) || s.fullscreen || (!active && !exiting)) {
      if (prior) scene(null);
      return;
    }
    const key = active ? notice.revision : prior!.key;
    if (prior?.key !== key || prior.active !== active) scene({ key, active });
  }
  return {
    node,
    present,
    bindings: () =>
      scene()?.active ? { login: actions.get('login'), dismiss: actions.get('dismiss') } : null,
  };
}
