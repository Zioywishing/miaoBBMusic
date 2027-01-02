/**
 * Pure UI continuous horizontal slider primitive (`Slider`).
 *
 * - Zero business/store imports.
 * - Guarantees `>= 44 dp` vertical hit target (`HIT_TARGET_MIN`) while keeping a crisp
 *   4 dp visual rail and 16 dp circular thumb.
 * - Uses `DragAxis.Horizontal` so vertical scrolling inside drawers/pages is never stolen.
 * - Drives active fill width and thumb position via a native slot mapping (zero Taffy reflow).
 */

import {
  HitMode,
  SlotKind,
  skia,
  taffy,
  type Color4f,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  computed,
  createSlot,
  fixed,
  readProp,
  signal,
  untrack,
  createDerivedSlot,
  type Accessor,
  type LimChild,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import {
  A11yRole,
  DragPhase,
  useInteractive,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import { bindMotionMapping } from '../native/motionMapping';
import { observeNodeLayout } from '../native/layoutMeasure';
import { HIT_TARGET_MIN, color4f, type ThemePalette } from '../theme/tokens';

export interface SliderProps {
  readonly value: Prop<number>;
  readonly min?: Prop<number> | undefined;
  readonly max?: Prop<number> | undefined;
  readonly step?: Prop<number> | undefined;
  readonly disabled?: Prop<boolean> | undefined;
  readonly width?: Prop<number> | undefined;
  readonly trackColor?: Prop<Color4f> | undefined;
  readonly fillColor?: Prop<Color4f> | undefined;
  readonly thumbColor?: Prop<Color4f> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly a11yLabel?: Prop<string> | undefined;
  readonly a11yValue?: Prop<string> | undefined;
  readonly revertOnCancel?: boolean | undefined;
  readonly onChange: (value: number, commit: boolean) => void;
}

const RAIL_HEIGHT = 4;
const THUMB_SIZE = 16;

function clamp(v: number, lo: number, hi: number): number {
  if (!Number.isFinite(v)) return lo;
  return v < lo ? lo : v > hi ? hi : v;
}

function quantize(value: number, min: number, max: number, step: number): number {
  const clamped = clamp(value, min, max);
  if (!Number.isFinite(step) || step <= 0) return clamped;
  const steps = Math.round((clamped - min) / step);
  return clamp(min + steps * step, min, max);
}

export function Slider(scope: Scope, props: SliderProps): LimChild {
  const t = taffy();
  const minVal = computed(() => {
    const v = props.min !== undefined ? readProp(props.min) : 0;
    return Number.isFinite(v) ? v : 0;
  });
  const maxVal = computed(() => {
    const lo = minVal();
    const v = props.max !== undefined ? readProp(props.max) : 1;
    return Number.isFinite(v) && v > lo ? v : lo + 1;
  });
  const stepVal = computed(() => {
    const v = props.step !== undefined ? readProp(props.step) : 0;
    return Number.isFinite(v) && v > 0 ? v : 0;
  });
  const disabledVal = computed(() =>
    props.disabled !== undefined ? readProp(props.disabled) : false,
  );

  const measuredWidth = signal<number>(0);
  const draggingVal = signal<number | null>(null);

  const effectiveWidth = computed(() => {
    if (props.width !== undefined) {
      const w = readProp(props.width);
      if (Number.isFinite(w) && w > 0) return w;
    }
    return Math.max(THUMB_SIZE, measuredWidth());
  });

  const ratio = computed(() => {
    const lo = minVal();
    const hi = maxVal();
    const raw = draggingVal() ?? readProp(props.value);
    return clamp((raw - lo) / (hi - lo), 0, 1);
  });

  const progress = createDerivedSlot(scope, SlotKind.Scalar, ratio);
  const fillRect = createSlot(scope, SlotKind.Vec4, [0, 0, 0, RAIL_HEIGHT]);
  const thumbMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  bindMotionMapping(scope, (m) => {
    const travel = Math.max(0, effectiveWidth() - THUMB_SIZE);
    const x = m.mul(travel, m.read(progress.handle));
    m.write(fillRect.handle, 0, 0, x, RAIL_HEIGHT);
    m.write(thumbMatrixSlot.handle, 1, 0, x, 0, 1, 0);
  });

  const valueFromLocalX = (localX: number): number => {
    const w = untrack(effectiveWidth);
    const half = THUMB_SIZE * 0.5;
    const travel = Math.max(1, w - THUMB_SIZE);
    const r = clamp((localX - half) / travel, 0, 1);
    const lo = untrack(minVal);
    const hi = untrack(maxVal);
    return quantize(lo + (hi - lo) * r, lo, hi, untrack(stepVal));
  };

  let dragStartValue = 0;

  const interactive = useInteractive(scope, props.interactions, {
    dragAxis: 'horizontal',
    trackPress: false,
    trackHover: false,
    onClick: (_handle, pointer) => {
      if (untrack(disabledVal) || !pointer?.localPos) return;
      const next = valueFromLocalX(pointer.localPos[0]);
      draggingVal(null);
      props.onChange(next, true);
    },
    onDrag: (_normX, _normY, phase, localX, _localY) => {
      if (untrack(disabledVal)) return;
      if (phase === DragPhase.Down) {
        dragStartValue = untrack(() => readProp(props.value));
        const next = valueFromLocalX(localX);
        draggingVal(next);
        props.onChange(next, false);
        return;
      }
      if (phase === DragPhase.Move) {
        const next = valueFromLocalX(localX);
        if (untrack(draggingVal) !== next) {
          draggingVal(next);
          props.onChange(next, false);
        }
        return;
      }
      if (phase === DragPhase.Up) {
        const finalVal = Number.isFinite(localX)
          ? valueFromLocalX(localX)
          : (untrack(draggingVal) ?? dragStartValue);
        draggingVal(null);
        props.onChange(finalVal, true);
        return;
      }
      // Cancel: restore pre-drag value without committing.
      draggingVal(null);
      if (props.revertOnCancel !== false) props.onChange(dragStartValue, false);
    },
    a11y: () => ({
      role: A11yRole.Slider,
      ...(props.a11yValue !== undefined
        ? {
            value: readProp(props.a11yValue),
            numericValue: clamp(readProp(props.value), minVal(), maxVal()),
            minNumericValue: minVal(),
            maxNumericValue: maxVal(),
            ...(stepVal() > 0 ? { numericValueStep: stepVal() } : {}),
          }
        : {}),
      disabled: disabledVal(),
      ...(props.a11yLabel !== undefined ? { label: readProp(props.a11yLabel) } : {}),
    }),
  });

  const attachContainer = (handle: import('@lim/ui-core').NodeHandle): (() => void) => {
    const detachInteractive = interactive.attach(handle);
    const detachMeasure = observeNodeLayout(handle, (rect) => {
      const w = Math.max(0, Math.round(rect.width));
      if (w > 0 && untrack(measuredWidth) !== w) {
        measuredWidth(w);
      }
    });
    return () => {
      detachMeasure();
      if (typeof detachInteractive === 'function') {
        detachInteractive();
      }
    };
  };

  const railOffsetX = THUMB_SIZE * 0.5;
  const railTop = (HIT_TARGET_MIN - RAIL_HEIGHT) * 0.5;
  const thumbTop = (HIT_TARGET_MIN - THUMB_SIZE) * 0.5;

  const containerStyle = computed<TaffyStyle>(() => ({
    position: t.Position.Relative,
    size: {
      width:
        props.width !== undefined
          ? t.Dimension.length(Math.max(THUMB_SIZE, readProp(props.width)))
          : t.Dimension.percent(1),
      height: t.Dimension.length(HIT_TARGET_MIN),
    },
    flexGrow: props.width !== undefined ? 0 : 1,
    flexShrink: 1,
  }));

  const railStyle = computed<TaffyStyle>(() => ({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(railOffsetX),
      right: t.LengthPercentageAuto.length(railOffsetX),
      top: t.LengthPercentageAuto.length(railTop),
    },
    size: {
      width: t.Dimension.auto(),
      height: t.Dimension.length(RAIL_HEIGHT),
    },
  }));

  const trackVisual = computed<VisualSpec>(() => {
    const p = props.palette();
    const bg = props.trackColor !== undefined ? readProp(props.trackColor) : color4f(p.strong);
    return {
      hit: HitMode.IgnoreSubtree,
      shape: { kind: 'SelfRRect', radius: RAIL_HEIGHT * 0.5 },
      content: [{ op: 'shape', paint: { color: bg, antiAlias: true } }],
    };
  });

  const fillVisual = computed<VisualSpec>(() => {
    const p = props.palette();
    const fg = props.fillColor !== undefined ? readProp(props.fillColor) : color4f(p.accent);
    return {
      hit: HitMode.IgnoreSubtree,
      shape: { kind: 'SlotRRect', rect: fillRect.handle, radius: RAIL_HEIGHT * 0.5 },
      content: [{ op: 'shape', paint: { color: fg, antiAlias: true } }],
    };
  });

  const thumbVisual = computed<VisualSpec>(() => {
    const p = props.palette();
    const col = props.thumbColor !== undefined ? readProp(props.thumbColor) : color4f(p.surface);
    const rim = color4f(p.accent);
    return {
      hit: HitMode.IgnoreSubtree,
      transform: thumbMatrixSlot.handle,
      shape: { kind: 'SelfRRect', radius: THUMB_SIZE * 0.5 },
      underlay: [{ op: 'shape', paint: { color: col, antiAlias: true } }],
      overlay: [
        {
          op: 'shape',
          paint: { color: rim, style: 'Stroke', strokeWidth: 2, antiAlias: true },
        },
      ],
    };
  });

  return LimNode(
    {
      style: containerStyle,
      visual: () => ({
        hit: disabledVal() ? HitMode.IgnoreSubtree : HitMode.SelfOnly,
        ...(disabledVal() ? { layer: { opacity: 0.45 } } : {}),
      }),
      attach: attachContainer,
    },
    LimNode({ style: railStyle, visual: trackVisual }),
    LimNode({ style: railStyle, visual: fillVisual }),
    LimNode({
      style: fixed({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(thumbTop),
        },
        size: {
          width: t.Dimension.length(THUMB_SIZE),
          height: t.Dimension.length(THUMB_SIZE),
        },
      }),
      visual: thumbVisual,
    }),
  );
}
