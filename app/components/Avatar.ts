/**
 * Circular avatar primitive (`Avatar`) aligned with `src/components.rs::avatar`.
 *
 * Variants:
 * - `'profile'`: `palette.surface` circular background, centered `login` icon at `size * 0.5`,
 *   full-bleed overlaid `Image` (`role: 'avatar'`, `radius: size / 2`) when `assetKey` is set,
 *   and no outer stroke.
 * - `'initial' | 'creator'`: `palette.soft` circular background, centered uppercase initial
 *   (or `login` icon when `variant === 'creator'` and `name` is empty), overlaid `Image` inset
 *   by `1dp`, and a `1dp` outer stroke in `palette.line`.
 */

import { HitMode, NodeShapeKind, PaintStyle, taffy } from '@lim/ui-core';
import type { DrawOp, TaffyStyle, TaffyStyleFull, VisualSpec } from '@lim/ui-core';
import { LimNode, Show, computed, fixed, readProp, readPropOr } from '@lim/signals-runtime';
import type { Accessor, LimChild, Prop, Scope } from '@lim/signals-runtime';
import { autoBounds, makeVisual, rrectShape, shapeOp } from '@lim/signals-widgets';
import { color4f } from '../theme/tokens';
import type { ThemePalette } from '../theme/tokens';
import { mergeTaffyStyle } from './Flex';
import { Icon } from './Icon';
import { Image } from './Image';
import { Text } from './Text';

export type AvatarVariant = 'profile' | 'initial' | 'creator';

export interface AvatarProps {
  readonly size: Prop<number>;
  readonly assetKey?: Prop<string | undefined> | undefined;
  readonly variant?: Prop<AvatarVariant | undefined> | undefined;
  readonly name?: Prop<string | undefined> | undefined;
  readonly background?: Prop<string | undefined> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

function firstUppercaseChar(raw: string): string {
  const trimmed = raw.trim();
  if (trimmed.length === 0) return 'U';
  const first = Array.from(trimmed)[0];
  return first ? first.toUpperCase() : 'U';
}

export function Avatar(_scope: Scope, props: AvatarProps): LimChild {
  const sizeVal = () => Math.max(0, readProp(props.size));
  const variantVal = (): AvatarVariant => readPropOr(props.variant, 'profile');
  const nameVal = () => readPropOr(props.name, '');
  const assetKeyVal = () => {
    const raw = readProp(props.assetKey);
    if (raw === undefined) return '';
    return raw.trim();
  };

  const isProfile = computed(() => variantVal() === 'profile');
  const insetPad = computed(() => (isProfile() ? 0 : 1));
  const showInitialText = computed(() => {
    const v = variantVal();
    if (v === 'profile') return false;
    if (v === 'creator' && nameVal().trim().length === 0) return false;
    return true;
  });

  const containerStyle = computed<TaffyStyleFull>(() => {
    const t = taffy();
    const st = t.Style.default();
    mergeTaffyStyle(st, readProp(props.style));
    const d = sizeVal();
    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = t.AlignItems.Center;
    st.justifyContent = t.JustifyContent.Center;
    st.flexShrink = 0;
    st.size.width = t.Dimension.length(d);
    st.size.height = t.Dimension.length(d);
    return st;
  });

  const containerVisual = computed<VisualSpec>(() => {
    const d = sizeVal();
    const r = d * 0.5;
    const p = props.palette();
    const profile = isProfile();
    const customBg = props.background !== undefined ? readProp(props.background) : undefined;
    const bgHex = customBg && customBg.length > 0 ? customBg : profile ? p.surface : p.soft;

    const underlay: DrawOp[] = [
      shapeOp({ color: color4f(bgHex), antiAlias: true }, { bounds: autoBounds() }),
    ];

    let overlay: DrawOp[] | undefined;
    if (!profile && d > 1) {
      const innerR = Math.max(0, r - 0.5);
      overlay = [
        shapeOp(
          {
            color: color4f(p.line),
            style: PaintStyle.Stroke,
            strokeWidth: 1,
            antiAlias: true,
          },
          {
            geometry: {
              kind: NodeShapeKind.RRect,
              rect: [0.5, 0.5, d - 0.5, d - 0.5],
              rx: innerR,
              ry: innerR,
            },
            bounds: autoBounds(),
          },
        ),
      ];
    }

    return makeVisual({
      shape: r > 0 ? rrectShape(d, d, r) : { kind: NodeShapeKind.SelfBox },
      hit: HitMode.IgnoreSubtree,
      underlay,
      ...(overlay !== undefined ? { overlay } : {}),
    });
  });

  const fallbackContent = Show({
    when: showInitialText,
    fallback: (iconScope) =>
      Icon(iconScope, {
        name: fixed('login'),
        size: () => (variantVal() === 'creator' ? 17.6 : sizeVal() * 0.5),
        color: () => color4f(props.palette().muted),
      }),
    children: (textScope) =>
      Text(textScope, {
        text: () => firstUppercaseChar(nameVal()),
        fontSize: () => Math.max(10, Math.round(sizeVal() * 0.42)),
        fontWeight: 700,
        align: 'center',
        maxLines: 1,
        color: () => color4f(props.palette().muted),
      }),
  });

  const imageOverlay = Show({
    when: () => {
      const key = assetKeyVal();
      return key.length > 0 ? key : false;
    },
    children: (imgScope, keyAccessor) =>
      Image(imgScope, {
        assetKey: keyAccessor,
        role: fixed('avatar'),
        width: () => Math.max(0, sizeVal() - insetPad() * 2),
        height: () => Math.max(0, sizeVal() - insetPad() * 2),
        radius: () => Math.max(0, sizeVal() * 0.5 - insetPad()),
        fit: fixed('cover'),
        style: () => {
          const t = taffy();
          const pad = insetPad();
          const st = t.Style.default();
          st.position = t.Position.Absolute;
          st.inset.left = t.LengthPercentageAuto.length(pad);
          st.inset.top = t.LengthPercentageAuto.length(pad);
          return st;
        },
      }),
  });

  return LimNode(
    {
      style: containerStyle,
      visual: containerVisual,
    },
    fallbackContent,
    imageOverlay,
  );
}
