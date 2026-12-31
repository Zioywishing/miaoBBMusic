import { LimNode, signal, type Accessor, type LimChild, type Scope } from '@lim/signals-runtime';
import {
  HitMode,
  taffy,
  type ClipScopeValue,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import {
  A11yRole,
  useInteractive,
  type InteractionRegistry,
  type LimA11yNodeSpec,
} from '@lim/signals-widgets';
import { observeNodeLayout } from '../native/layoutMeasure';
import { RADIUS, color4f, type ThemePalette } from '../theme/tokens';
import {
  applyPadding,
  mergeTaffyStyle,
  resolveMaybeProp,
  type MaybeProp,
  type SpacingInput,
} from './Flex';

export interface CardProps {
  readonly palette: Accessor<ThemePalette>;
  readonly width?: MaybeProp<number | undefined> | undefined;
  readonly height?: MaybeProp<number | undefined> | undefined;
  readonly radius?: MaybeProp<number | undefined> | undefined;
  readonly background?: MaybeProp<string | undefined> | undefined;
  readonly outlined?: MaybeProp<boolean | undefined> | undefined;
  readonly padding?: MaybeProp<SpacingInput | undefined> | undefined;
  readonly clip?: MaybeProp<ClipScopeValue | undefined> | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
  readonly interactions?: InteractionRegistry | undefined;
  readonly onClick?: (() => void) | undefined;
  readonly pressInScroll?: boolean | undefined;
  readonly a11y?: LimA11yNodeSpec | (() => LimA11yNodeSpec | null) | undefined;
}

export function Card(scope: Scope, props: CardProps, ...children: readonly LimChild[]): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);

  const interactive =
    props.interactions !== undefined && props.onClick !== undefined
      ? useInteractive(scope, props.interactions, {
          onClick: () => props.onClick?.(),
          trackPress: true,
          trackHover: true,
          pressInScroll: props.pressInScroll,
          a11y: props.a11y ?? { role: A11yRole.Button },
        })
      : undefined;

  const style = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = resolveMaybeProp(props.style);
    mergeTaffyStyle(st, extra);

    st.display = t.Display.Flex;
    if (extra?.flexDirection === undefined) {
      st.flexDirection = t.FlexDirection.Column;
    }

    const width = resolveMaybeProp(props.width);
    if (width !== undefined) {
      st.size.width = t.Dimension.length(Math.max(0, width));
    }

    const height = resolveMaybeProp(props.height);
    if (height !== undefined) {
      st.size.height = t.Dimension.length(Math.max(0, height));
    }

    const pad = resolveMaybeProp(props.padding);
    if (pad !== undefined) {
      applyPadding(st, pad);
    }

    return st;
  };

  const visual = (): VisualSpec => {
    const palette = props.palette();
    const radius = Math.max(0, resolveMaybeProp(props.radius) ?? RADIUS.card);
    const bgHex = resolveMaybeProp(props.background) ?? palette.surface;
    const outlined = resolveMaybeProp(props.outlined) ?? false;
    const clip = resolveMaybeProp(props.clip);

    const explicitW = resolveMaybeProp(props.width);
    const explicitH = resolveMaybeProp(props.height);
    const box = measured();
    const resolvedW = explicitW ?? box?.width ?? 0;
    const resolvedH = explicitH ?? box?.height ?? 0;
    const hasBounds = resolvedW > 0 && resolvedH > 0;

    const shape: NodeShape =
      radius > 0 && hasBounds
        ? {
            kind: 'RRect',
            rect: { x: 0, y: 0, width: resolvedW, height: resolvedH },
            radius,
          }
        : { kind: 'SelfBox' };

    const underlay: DrawOp[] = [
      {
        op: 'shape',
        paint: {
          color: color4f(bgHex),
          antiAlias: true,
        },
      },
    ];

    if (outlined) {
      const strokePaint = {
        style: 'Stroke' as const,
        strokeWidth: 1,
        color: color4f(palette.line),
        antiAlias: true,
      };
      if (hasBounds && resolvedW > 1 && resolvedH > 1) {
        const strokeGeometry: NodeShape =
          radius > 0
            ? {
                kind: 'RRect',
                rect: { x: 0.5, y: 0.5, width: resolvedW - 1, height: resolvedH - 1 },
                radius: Math.max(0, radius - 0.5),
              }
            : {
                kind: 'Rect',
                rect: { x: 0.5, y: 0.5, width: resolvedW - 1, height: resolvedH - 1 },
              };
        underlay.push({
          op: 'shape',
          geometry: strokeGeometry,
          paint: strokePaint,
        });
      } else {
        underlay.push({
          op: 'shape',
          paint: strokePaint,
        });
      }
    }

    const spec: VisualSpec = {
      shape,
      hit: interactive !== undefined ? HitMode.Auto : HitMode.PassThroughSelf,
      underlay,
    };

    if (clip !== undefined) {
      spec.clip = clip;
    }

    if (interactive !== undefined && interactive.pressed()) {
      spec.layer = { opacity: 0.92 };
    }

    return spec;
  };

  let unobserveLayout: (() => void) | undefined;
  const onMountNode = (handle: NodeHandle): void => {
    const explicitW = resolveMaybeProp(props.width);
    const explicitH = resolveMaybeProp(props.height);
    if (explicitW !== undefined && explicitH !== undefined) return;
    unobserveLayout?.();
    unobserveLayout = observeNodeLayout(handle, (box) => {
      const prev = measured();
      if (
        prev === null ||
        Math.abs(prev.width - box.width) > 0.25 ||
        Math.abs(prev.height - box.height) > 0.25
      ) {
        measured(box);
      }
    });
  };

  return LimNode(
    {
      style,
      visual,
      onMountNode,
      onUnmountNode: () => {
        unobserveLayout?.();
        unobserveLayout = undefined;
        measured(null);
      },
      ...(interactive !== undefined ? { attach: interactive.attach } : {}),
    },
    ...children,
  );
}
