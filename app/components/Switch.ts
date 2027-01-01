/**
 * Native binary toggle switch primitive (`Switch`).
 *
 * Aligns with `docs/ui-guidelines.md` (>= 44x44 dp hit target, 40x22 dp capsule track,
 * 18 dp circular thumb, 18 dp travel) and `docs/motion-guidelines.md` (120 ms micro-spring
 * interpolation via native `Slot<Scalar>` + `Slot<Matrix>` with zero Taffy layout reflow).
 */

import {
  LimNode,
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
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { createElasticController, createSpringController } from '../native/motion';
import { SPRING_PRESETS } from '../theme/motion';
import { HIT_TARGET_MIN, color4f, type ThemePalette } from '../theme/tokens';
import { mergeTaffyStyle, resolveMaybeProp, type MaybeProp } from './Flex';

export interface SwitchProps {
  readonly checked: Accessor<boolean>;
  readonly disabled?: MaybeProp<boolean | undefined> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onChange: (next: boolean) => void;
  readonly a11yLabel?: MaybeProp<string | undefined> | undefined;
  readonly pressInScroll?: boolean | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
}

const TRACK_WIDTH = 40;
const TRACK_HEIGHT = 22;
const TRACK_RADIUS = 11;
const THUMB_DIAMETER = 18;
const THUMB_RADIUS = 9;
const THUMB_PADDING = 2;
const THUMB_TRAVEL = TRACK_WIDTH - THUMB_PADDING * 2 - THUMB_DIAMETER; // 18 dp

export function Switch(scope: Scope, props: SwitchProps): LimChild {
  const t = taffy();
  const isDisabled = (): boolean => resolveMaybeProp(props.disabled) ?? false;

  const initialChecked = untrack(props.checked);
  const initialProgress = initialChecked ? 1 : 0;
  const initialTx = initialChecked ? THUMB_TRAVEL : 0;

  const progressSlot = createSlot(scope, SlotKind.Scalar, initialProgress);
  const progressCtrl = createSpringController(scope, progressSlot.handle, {
    stiffness: SPRING_PRESETS.micro.stiffness,
    damping: SPRING_PRESETS.micro.damping,
    mass: SPRING_PRESETS.micro.mass,
    initial: initialProgress,
  });

  const thumbMatrixSlot = createSlot(
    scope,
    SlotKind.Matrix,
    initialTx !== 0 ? skia().Matrix.translate(initialTx, 0) : skia().Matrix.identity(),
  );
  const thumbCtrl = createElasticController(scope, thumbMatrixSlot.handle, {
    pivotX: THUMB_RADIUS,
    pivotY: THUMB_RADIUS,
    stiffnessX: SPRING_PRESETS.micro.stiffness,
    dampingX: SPRING_PRESETS.micro.damping,
    stiffnessY: SPRING_PRESETS.micro.stiffness,
    dampingY: SPRING_PRESETS.micro.damping,
    stiffnessPos: SPRING_PRESETS.micro.stiffness,
    dampingPos: SPRING_PRESETS.micro.damping,
    mass: SPRING_PRESETS.micro.mass,
  });
  if (initialTx !== 0) {
    thumbCtrl.snap(1, 1, initialTx, 0);
  }

  watch(
    scope,
    () => [props.checked(), props.reduced()] as const,
    ([on, reduced]) => {
      const targetProgress = on ? 1 : 0;
      const targetTx = on ? THUMB_TRAVEL : 0;
      if (reduced) {
        progressCtrl.snap(targetProgress);
        thumbCtrl.snap(1, 1, targetTx, 0);
      } else {
        progressCtrl.setTarget(targetProgress);
        thumbCtrl.setTarget(1, 1, targetTx, 0);
      }
    },
    { equals: shallowArrayEqual },
  );

  const interactive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!isDisabled()) {
        props.onChange(!props.checked());
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: props.pressInScroll,
    a11y: () => {
      const label = resolveMaybeProp(props.a11yLabel);
      return {
        role: A11yRole.Switch,
        ...(label !== undefined && label.length > 0 ? { label } : {}),
        toggled: props.checked(),
        disabled: isDisabled(),
      };
    },
  });

  const outerStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = resolveMaybeProp(props.style);
    mergeTaffyStyle(st, extra);

    st.display = t.Display.Flex;
    if (extra?.alignItems === undefined) {
      st.alignItems = t.AlignItems.Center;
    }
    if (extra?.justifyContent === undefined) {
      st.justifyContent = t.JustifyContent.Center;
    }
    if (extra?.flexShrink === undefined) {
      st.flexShrink = 0;
    }
    if (extra?.minSize?.width === undefined) {
      st.minSize.width = t.Dimension.length(HIT_TARGET_MIN);
    }
    if (extra?.minSize?.height === undefined) {
      st.minSize.height = t.Dimension.length(HIT_TARGET_MIN);
    }
    return st;
  };

  const outerVisual = (): VisualSpec => {
    const disabled = isDisabled();
    const pressed = !disabled && interactive.pressed();
    const spec: VisualSpec = {
      hit: HitMode.Auto,
    };
    if (disabled) {
      spec.layer = { opacity: 0.45 };
    } else if (pressed) {
      spec.layer = { opacity: 0.85 };
    }
    return spec;
  };

  const trackStyle = fixed<TaffyStyle>({
    display: t.Display.Flex,
    position: t.Position.Relative,
    flexShrink: 0,
    size: {
      width: t.Dimension.length(TRACK_WIDTH),
      height: t.Dimension.length(TRACK_HEIGHT),
    },
  });

  const trackBaseVisual = (): VisualSpec => {
    const p = props.palette();
    return {
      shape: {
        kind: 'RRect',
        rect: { x: 0, y: 0, width: TRACK_WIDTH, height: TRACK_HEIGHT },
        radius: TRACK_RADIUS,
      },
      hit: HitMode.IgnoreSubtree,
      underlay: [
        {
          op: 'shape',
          paint: { color: color4f(p.soft), antiAlias: true },
        },
        {
          op: 'shape',
          geometry: {
            kind: 'RRect',
            rect: { x: 0.5, y: 0.5, width: TRACK_WIDTH - 1, height: TRACK_HEIGHT - 1 },
            radius: TRACK_RADIUS - 0.5,
          },
          paint: {
            style: 'Stroke',
            strokeWidth: 1,
            color: color4f(p.strong),
            antiAlias: true,
          },
        },
      ],
    };
  };

  const trackActiveStyle = fixed<TaffyStyle>({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
    },
    size: {
      width: t.Dimension.length(TRACK_WIDTH),
      height: t.Dimension.length(TRACK_HEIGHT),
    },
  });

  const trackActiveVisual = (): VisualSpec => {
    const p = props.palette();
    return {
      shape: {
        kind: 'RRect',
        rect: { x: 0, y: 0, width: TRACK_WIDTH, height: TRACK_HEIGHT },
        radius: TRACK_RADIUS,
      },
      hit: HitMode.IgnoreSubtree,
      layer: { opacity: progressSlot.handle },
      content: [
        {
          op: 'shape',
          paint: { color: color4f(p.cta), antiAlias: true },
        },
      ],
    };
  };

  const thumbStyle = fixed<TaffyStyle>({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(THUMB_PADDING),
      top: t.LengthPercentageAuto.length(THUMB_PADDING),
    },
    size: {
      width: t.Dimension.length(THUMB_DIAMETER),
      height: t.Dimension.length(THUMB_DIAMETER),
    },
  });

  const thumbBaseVisual = (): VisualSpec => {
    const p = props.palette();
    return {
      shape: {
        kind: 'RRect',
        rect: { x: 0, y: 0, width: THUMB_DIAMETER, height: THUMB_DIAMETER },
        radius: THUMB_RADIUS,
      },
      hit: HitMode.IgnoreSubtree,
      transform: thumbMatrixSlot.handle,
      underlay: [
        {
          op: 'shape',
          paint: { color: color4f('#ffffff'), antiAlias: true },
        },
        {
          op: 'shape',
          geometry: {
            kind: 'RRect',
            rect: { x: 0.5, y: 0.5, width: THUMB_DIAMETER - 1, height: THUMB_DIAMETER - 1 },
            radius: THUMB_RADIUS - 0.5,
          },
          paint: {
            style: 'Stroke',
            strokeWidth: 0.75,
            color: color4f(p.line),
            antiAlias: true,
          },
        },
      ],
    };
  };

  const thumbActiveStyle = fixed<TaffyStyle>({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
    },
    size: {
      width: t.Dimension.length(THUMB_DIAMETER),
      height: t.Dimension.length(THUMB_DIAMETER),
    },
  });

  const thumbActiveVisual = (): VisualSpec => {
    const p = props.palette();
    return {
      shape: {
        kind: 'RRect',
        rect: { x: 0, y: 0, width: THUMB_DIAMETER, height: THUMB_DIAMETER },
        radius: THUMB_RADIUS,
      },
      hit: HitMode.IgnoreSubtree,
      layer: { opacity: progressSlot.handle },
      content: [
        {
          op: 'shape',
          paint: { color: color4f(p.onCta), antiAlias: true },
        },
      ],
    };
  };

  return LimNode(
    {
      style: outerStyle,
      visual: outerVisual,
      attach: interactive.attach,
    },
    LimNode(
      {
        style: trackStyle,
        visual: trackBaseVisual,
      },
      LimNode({
        style: trackActiveStyle,
        visual: trackActiveVisual,
      }),
      LimNode(
        {
          style: thumbStyle,
          visual: thumbBaseVisual,
        },
        LimNode({
          style: thumbActiveStyle,
          visual: thumbActiveVisual,
        }),
      ),
    ),
  );
}
