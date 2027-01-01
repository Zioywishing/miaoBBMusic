/**
 * Zero-reflow 40×40 floating pull-to-refresh indicator (`PullRefreshIndicator`).
 *
 * Driven exclusively by `Slot<Matrix>` and `Slot<Scalar>` during pull and 120 ms ease-out
 * retract so zero layout reflows occur, and reuses the shared `Spinner` SkSL circular arc
 * primitive from `app/components/Spinner.ts`.
 */

import {
  LimNode,
  Show,
  createSlot,
  fixed,
  shallowArrayEqual,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  SlotKind,
  skia,
  taffy,
  type Matrix3,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { Spinner } from '../../components';
import { PULL_INDICATOR_SIZE, type PullToRefreshController } from '../../stores/feed';
import { color4f, type ThemePalette } from '../../theme/tokens';

const PULL_ICON_SIZE = 18;
const PULL_STROKE_WIDTH = 2.2;
const PULL_CIRCLE_RADIUS = PULL_INDICATOR_SIZE * 0.5;

function buildContainerMatrix(
  viewportWidth: number,
  safeTop: number,
  offset: number,
  retractDy: number,
  scale: number,
  reduced: boolean,
): Matrix3 {
  const s = reduced ? 1 : Math.max(0.05, scale);
  const cx = viewportWidth * 0.5;
  const cy = safeTop + offset - 22 + retractDy;
  const tx = cx - PULL_CIRCLE_RADIUS + PULL_CIRCLE_RADIUS * (1 - s);
  const ty = cy - PULL_CIRCLE_RADIUS + PULL_CIRCLE_RADIUS * (1 - s);
  return [s, 0, tx, 0, s, ty, 0, 0, 1];
}

function buildIconRotationMatrix(angleDeg: number, reduced: boolean): Matrix3 {
  if (reduced || Math.abs(angleDeg) < 0.01) {
    return skia().Matrix.identity();
  }
  const rad = (angleDeg * Math.PI) / 180;
  const c = Math.cos(rad);
  const s = Math.sin(rad);
  const pivot = PULL_ICON_SIZE * 0.5;
  const tx = pivot * (1 - c) + pivot * s;
  const ty = pivot * (1 - c) - pivot * s;
  return [c, -s, tx, s, c, ty, 0, 0, 1];
}

export interface PullIndicatorProps {
  readonly pull: PullToRefreshController;
  readonly width: Accessor<number>;
  readonly safeTop: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
}

export function PullRefreshIndicator(_scope: Scope, props: PullIndicatorProps): LimChild {
  const t = taffy();

  return Show({
    when: props.pull.visible,
    children: (indicatorScope) => {
      const containerMatrixSlot = createSlot(
        indicatorScope,
        SlotKind.Matrix,
        untrack(() =>
          buildContainerMatrix(
            props.width(),
            props.safeTop(),
            props.pull.offset(),
            props.pull.retractDy(),
            props.pull.scale(),
            props.reduced(),
          ),
        ),
      );
      const opacitySlot = createSlot(
        indicatorScope,
        SlotKind.Scalar,
        untrack(() => (props.reduced() ? 1 : props.pull.visibility())),
      );
      const iconMatrixSlot = createSlot(
        indicatorScope,
        SlotKind.Matrix,
        untrack(() => buildIconRotationMatrix(props.pull.angleDeg(), props.reduced())),
      );

      watch(
        indicatorScope,
        () =>
          [
            props.width(),
            props.safeTop(),
            props.pull.offset(),
            props.pull.retractDy(),
            props.pull.scale(),
            props.pull.visibility(),
            props.pull.angleDeg(),
            props.reduced(),
          ] as const,
        ([w, top, offset, retractDy, scale, vis, angleDeg, reduced]) => {
          containerMatrixSlot.set(buildContainerMatrix(w, top, offset, retractDy, scale, reduced));
          opacitySlot.set(reduced ? 1 : vis);
          iconMatrixSlot.set(buildIconRotationMatrix(angleDeg, reduced));
        },
        { equals: shallowArrayEqual },
      );

      const indicatorStyle = fixed<TaffyStyle>({
        display: t.Display.Flex,
        position: t.Position.Absolute,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
        size: {
          width: t.Dimension.length(PULL_INDICATOR_SIZE),
          height: t.Dimension.length(PULL_INDICATOR_SIZE),
        },
      });

      const indicatorVisual = (): VisualSpec => {
        const p = props.palette();
        return {
          shape: { kind: 'SelfRRect', radius: PULL_CIRCLE_RADIUS },
          hit: HitMode.IgnoreSubtree,
          transform: containerMatrixSlot.handle,
          layer: { opacity: opacitySlot.handle },
          underlay: [
            { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
            {
              op: 'shape',
              geometry: {
                kind: 'SelfRRect',
                radius: PULL_CIRCLE_RADIUS,
                inset: 0.5,
              },
              paint: {
                style: 'Stroke',
                strokeWidth: 1,
                color: color4f(p.line),
                antiAlias: true,
              },
            },
          ],
        };
      };

      return LimNode(
        {
          style: indicatorStyle,
          visual: indicatorVisual,
        },
        LimNode(
          {
            style: fixed<TaffyStyle>({
              display: t.Display.Flex,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              size: {
                width: t.Dimension.length(PULL_ICON_SIZE),
                height: t.Dimension.length(PULL_ICON_SIZE),
              },
            }),
            visual: fixed<VisualSpec>({
              hit: HitMode.IgnoreSubtree,
              transform: iconMatrixSlot.handle,
            }),
          },
          Spinner(indicatorScope, {
            size: fixed(PULL_ICON_SIZE),
            strokeWidth: fixed(PULL_STROKE_WIDTH),
            color: () =>
              color4f(props.pull.armed() ? props.palette().accent : props.palette().muted),
            palette: props.palette,
            active: props.pull.retracting,
            reduced: props.reduced,
          }),
        ),
      );
    },
  });
}
