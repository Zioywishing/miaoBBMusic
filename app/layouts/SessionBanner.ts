import {
  batch,
  createSlot,
  fixed,
  LimNode,
  Show,
  signal,
  untrack,
  type Scope,
} from '@lim/signals-runtime';
import { hexColor4f, HitMode, skia, SlotKind, taffy, type Vec4 } from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { Text } from '../components/Text';
import { createMatrixTweenController, createScalarTweenController } from '../native/motion';
import { emitUiIntent } from '../native/uiIntents';
import { colors } from '../theme/layout';
import { DURATION } from '../theme/motion';
import { isPrimary } from './Chrome';
import type { Shell, ShellState } from './Shell';

type Expiration = Readonly<{ epoch: number; revision: number; expired: boolean }>;
type BannerPhase = 'closed' | 'opening' | 'open' | 'closing';

const BANNER_TRAVEL_DP = -8;
const BANNER_DURATION_SECS = DURATION.micro / 1000;
const CLOSED_MATRIX: Vec4 = [1, 1, 0, BANNER_TRAVEL_DP];
const OPEN_MATRIX: Vec4 = [1, 1, 0, 0];

// Native lim-motion driven notification banner. Dismissing retires both interactive
// targets immediately, while the 120 ms exit keeps the frozen paint cleanly fading
// and sliding upward before `onSettled` clears `scene(null)`.
export function SessionBanner(scope: Scope, ui: Shell, interactions: InteractionRegistry) {
  const scene = signal<{ key: number; active: boolean } | null>(null);
  const t = taffy();
  const palette = () => (ui.dark() ? colors.dark : colors.light);
  const width = () => Math.max(1, Math.min(400, ui.width() - 32));
  const matrixSlot = createSlot(
    scope,
    SlotKind.Matrix,
    skia().Matrix.translate(0, BANNER_TRAVEL_DP),
  );
  const alphaSlot = createSlot(scope, SlotKind.Scalar, 0);

  const matrixTween = createMatrixTweenController(scope, matrixSlot.handle, {
    pivot: [0, 0],
    initial: CLOSED_MATRIX,
    curve: 'ease',
    durationSecs: BANNER_DURATION_SECS,
  });
  const alphaTween = createScalarTweenController(scope, alphaSlot.handle, {
    initial: 0,
    curve: 'ease',
    durationSecs: BANNER_DURATION_SECS,
  });

  let phase: BannerPhase = 'closed';
  let epoch = -1;

  const handleOpenSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (phase === 'opening') {
      phase = 'open';
    }
  };

  const handleCloseSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (phase !== 'closing') return;
    batch(() => {
      phase = 'closed';
      scene(null);
    });
  };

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
          style: () => ({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              top: t.LengthPercentageAuto.length(ui.top() + 8),
            },
            display: t.Display.Flex,
            justifyContent: t.JustifyContent.Center,
            size: { width: t.Dimension.percent(1), height: t.Dimension.length(48) },
          }),
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        LimNode(
          {
            style: () => ({
              display: t.Display.Flex,
              flexDirection: t.FlexDirection.Row,
              alignItems: t.AlignItems.Center,
              size: { width: t.Dimension.length(width()), height: t.Dimension.length(48) },
            }),
            visual: () => ({
              hit:
                scene()?.active && !ui.compositeCover()
                  ? HitMode.PassThroughSelf
                  : HitMode.IgnoreSubtree,
              transform: matrixSlot.handle,
              layer: { opacity: ui.compositeCover() ? 0 : alphaSlot.handle },
              shape: { kind: 'SelfRRect', radius: 24 },
              underlay: [
                { op: 'shape', paint: { color: hexColor4f(palette().surface), antiAlias: true } },
              ],
            }),
          },
          LimNode(
            {
              attach: loginInteractive.attach,
              style: fixed({
                display: t.Display.Flex,
                alignItems: t.AlignItems.Center,
                flexGrow: 1,
                flexShrink: 1,
                minSize: { width: t.Dimension.length(0) },
                size: { height: t.Dimension.percent(1) },
                padding: { left: t.LengthPercentage.length(16) },
              }),
              visual: actionable,
            },
            Text(childScope, {
              text: '登录已过期，点此重新登录',
              fontSize: 14,
              fontWeight: 400,
              lineHeight: 20.3,
              maxLines: 1,
              ellipsis: true,
              color: () => hexColor4f(palette().ink),
              style: { flexShrink: 1, minSize: { width: t.Dimension.length(0) } },
            }),
          ),
          LimNode({
            attach: dismissInteractive.attach,
            style: fixed({
              flexShrink: 0,
              size: { width: t.Dimension.length(48), height: t.Dimension.length(48) },
            }),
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
      );
    },
  });

  function present(s: ShellState, notice: Expiration, _nowMs?: number): void {
    const prior = untrack(scene);
    const eligible = isPrimary(s.route) && !s.fullscreen;
    const wantActive = eligible && notice.expired;
    const sameEpoch = epoch === notice.epoch;
    epoch = notice.epoch;

    if (!eligible) {
      if (prior) scene(null);
      if (phase !== 'closed') {
        phase = 'closed';
        matrixTween.snap(CLOSED_MATRIX);
        alphaTween.snap(0);
      }
      return;
    }

    if (wantActive) {
      const key = notice.revision;
      if (prior?.key !== key || !prior.active) {
        scene({ key, active: true });
      }
      if (s.reduced) {
        phase = 'open';
        matrixTween.snap(OPEN_MATRIX);
        alphaTween.snap(1);
        return;
      }
      if (phase !== 'opening' && phase !== 'open') {
        const fromClosed = phase === 'closed';
        phase = 'opening';
        matrixTween.start(OPEN_MATRIX, {
          durationSecs: BANNER_DURATION_SECS,
          curve: 'ease',
          ...(fromClosed ? { from: CLOSED_MATRIX } : {}),
          reducedMotion: false,
        });
        alphaTween.start(
          1,
          {
            durationSecs: BANNER_DURATION_SECS,
            curve: 'ease',
            ...(fromClosed ? { from: 0 } : {}),
            reducedMotion: false,
          },
          handleOpenSettled,
        );
      }
      return;
    }

    if (prior && sameEpoch && !s.reduced && phase !== 'closed') {
      const curAlpha = alphaTween.current();
      if (curAlpha > 1e-4) {
        if (prior.active) {
          scene({ key: prior.key, active: false });
        }
        if (phase !== 'closing') {
          phase = 'closing';
          matrixTween.start(CLOSED_MATRIX, {
            durationSecs: BANNER_DURATION_SECS,
            curve: 'ease',
            reducedMotion: false,
          });
          alphaTween.start(
            0,
            {
              durationSecs: BANNER_DURATION_SECS,
              curve: 'ease',
              reducedMotion: false,
            },
            handleCloseSettled,
          );
        }
        return;
      }
    }

    if (prior) scene(null);
    if (phase !== 'closed') {
      phase = 'closed';
      matrixTween.snap(CLOSED_MATRIX);
      alphaTween.snap(0);
    }
  }

  function active(): boolean {
    return (
      phase === 'opening' || phase === 'closing' || alphaTween.isActive() || matrixTween.isActive()
    );
  }

  return {
    node,
    present,
    active,
  };
}
