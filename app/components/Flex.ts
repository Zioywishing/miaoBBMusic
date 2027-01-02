/**
 * Native Taffy Flex layout primitives (`Flex`, `Row`, `Column`, `Spacer`).
 *
 * Uses Taffy `Display.Flex` exclusively with zero CSS strings and zero manual document-flow
 * coordinates. Pure static invocations take the zero-effect fast path via `fixed(...)`.
 */

import { HitMode, taffy } from '@lim/ui-core';
import type {
  AlignItemsValue,
  Dim,
  FlexDirectionValue,
  FlexWrapValue,
  JustifyContentValue,
  TaffyStyle,
  TaffyStyleFull,
  VisualSpec,
} from '@lim/ui-core';
import { LimNode, computed, fixed, readProp } from '@lim/signals-runtime';
import type { Accessor, AttachInput, LimChild, Prop, Scope, Static } from '@lim/signals-runtime';

export type SpacingInput =
  | number
  | {
      readonly top?: number | undefined;
      readonly right?: number | undefined;
      readonly bottom?: number | undefined;
      readonly left?: number | undefined;
    };

export type DimensionInput = number | '100%' | 'auto';
export type FlexDirection = 'row' | 'column' | 'row-reverse' | 'column-reverse';
export type FlexAlign = 'start' | 'center' | 'end' | 'stretch';
export type FlexJustify = 'start' | 'center' | 'end' | 'between' | 'around' | 'evenly';
export type FlexWrap = boolean | 'nowrap' | 'wrap' | 'wrap-reverse';

/** Accepts either a bare value `T` or a `@lim/signals-runtime` `Prop<T>` (`Accessor<T> | Static<T>`). */
export type MaybeProp<T> = T | Prop<T>;

export interface FlexProps {
  readonly direction?: MaybeProp<FlexDirection | undefined> | undefined;
  readonly gap?: MaybeProp<number | undefined> | undefined;
  readonly rowGap?: MaybeProp<number | undefined> | undefined;
  readonly columnGap?: MaybeProp<number | undefined> | undefined;
  readonly alignSelf?: MaybeProp<FlexAlign | undefined> | undefined;
  readonly align?: MaybeProp<FlexAlign | undefined> | undefined;
  readonly justify?: MaybeProp<FlexJustify | undefined> | undefined;
  readonly wrap?: MaybeProp<FlexWrap | undefined> | undefined;
  readonly padding?: MaybeProp<SpacingInput | undefined> | undefined;
  readonly grow?: MaybeProp<number | undefined> | undefined;
  readonly shrink?: MaybeProp<number | undefined> | undefined;
  readonly width?: MaybeProp<DimensionInput | undefined> | undefined;
  readonly height?: MaybeProp<DimensionInput | undefined> | undefined;
  readonly minWidth?: MaybeProp<DimensionInput | undefined> | undefined;
  readonly minHeight?: MaybeProp<DimensionInput | undefined> | undefined;
  readonly maxWidth?: MaybeProp<DimensionInput | undefined> | undefined;
  readonly maxHeight?: MaybeProp<DimensionInput | undefined> | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
  readonly visual?: MaybeProp<VisualSpec | undefined> | undefined;
  readonly zIndex?: MaybeProp<number | undefined> | undefined;
  readonly attach?: AttachInput | undefined;
}

export interface SpacerProps {
  readonly grow?: MaybeProp<number | undefined> | undefined;
  readonly width?: MaybeProp<number | undefined> | undefined;
  readonly height?: MaybeProp<number | undefined> | undefined;
}

const STATIC_BOX_SYMBOL: symbol | undefined = Object.getOwnPropertySymbols(fixed(0))[0];

export function isStaticBox<T>(value: unknown): value is Static<T> {
  return (
    typeof value === 'object' &&
    value !== null &&
    STATIC_BOX_SYMBOL !== undefined &&
    STATIC_BOX_SYMBOL in value
  );
}

export function isReactiveAccessor(value: unknown): boolean {
  return typeof value === 'function';
}

export function resolveMaybeProp<T>(value: MaybeProp<T> | undefined): T | undefined {
  if (value === undefined) return undefined;
  if (typeof value === 'function') return (value as Accessor<T>)();
  if (isStaticBox<T>(value)) return readProp(value);
  return value as T;
}

export function toSignalProp<T>(value: MaybeProp<T>): Prop<T> {
  if (typeof value === 'function' || isStaticBox<T>(value)) {
    return value as Prop<T>;
  }
  return fixed(value as T);
}

export function toOptionalSignalProp<T>(
  value: MaybeProp<T | undefined> | undefined,
): Prop<T | undefined> | undefined {
  if (value === undefined) return undefined;
  return toSignalProp(value);
}

export function toTaffyDim(value: DimensionInput): Dim {
  const t = taffy();
  if (value === '100%') return t.Dimension.percent(1);
  if (value === 'auto') return t.Dimension.auto();
  return t.Dimension.length(value);
}

export function applyPadding(st: TaffyStyleFull, padding: SpacingInput): void {
  const t = taffy();
  if (typeof padding === 'number') {
    const lp = t.LengthPercentage.length(padding);
    st.padding.top = lp;
    st.padding.right = lp;
    st.padding.bottom = lp;
    st.padding.left = lp;
    return;
  }
  if (padding.top !== undefined) st.padding.top = t.LengthPercentage.length(padding.top);
  if (padding.right !== undefined) st.padding.right = t.LengthPercentage.length(padding.right);
  if (padding.bottom !== undefined) st.padding.bottom = t.LengthPercentage.length(padding.bottom);
  if (padding.left !== undefined) st.padding.left = t.LengthPercentage.length(padding.left);
}

export function mergeTaffyStyle(target: TaffyStyleFull, extra: TaffyStyle | undefined): void {
  if (extra === undefined) return;
  if (extra.display !== undefined) target.display = extra.display;
  if (extra.boxSizing !== undefined) target.boxSizing = extra.boxSizing;
  if (extra.position !== undefined) target.position = extra.position;
  if (extra.overflow !== undefined) {
    if (extra.overflow.x !== undefined) target.overflow.x = extra.overflow.x;
    if (extra.overflow.y !== undefined) target.overflow.y = extra.overflow.y;
  }
  if (extra.scrollbarWidth !== undefined) target.scrollbarWidth = extra.scrollbarWidth;
  if (extra.inset !== undefined) {
    if (extra.inset.left !== undefined) target.inset.left = extra.inset.left;
    if (extra.inset.right !== undefined) target.inset.right = extra.inset.right;
    if (extra.inset.top !== undefined) target.inset.top = extra.inset.top;
    if (extra.inset.bottom !== undefined) target.inset.bottom = extra.inset.bottom;
  }
  if (extra.size !== undefined) {
    if (extra.size.width !== undefined) target.size.width = extra.size.width;
    if (extra.size.height !== undefined) target.size.height = extra.size.height;
  }
  if (extra.minSize !== undefined) {
    if (extra.minSize.width !== undefined) target.minSize.width = extra.minSize.width;
    if (extra.minSize.height !== undefined) target.minSize.height = extra.minSize.height;
  }
  if (extra.maxSize !== undefined) {
    if (extra.maxSize.width !== undefined) target.maxSize.width = extra.maxSize.width;
    if (extra.maxSize.height !== undefined) target.maxSize.height = extra.maxSize.height;
  }
  if (extra.aspectRatio !== undefined) target.aspectRatio = extra.aspectRatio;
  if (extra.margin !== undefined) {
    if (extra.margin.left !== undefined) target.margin.left = extra.margin.left;
    if (extra.margin.right !== undefined) target.margin.right = extra.margin.right;
    if (extra.margin.top !== undefined) target.margin.top = extra.margin.top;
    if (extra.margin.bottom !== undefined) target.margin.bottom = extra.margin.bottom;
  }
  if (extra.padding !== undefined) {
    if (extra.padding.left !== undefined) target.padding.left = extra.padding.left;
    if (extra.padding.right !== undefined) target.padding.right = extra.padding.right;
    if (extra.padding.top !== undefined) target.padding.top = extra.padding.top;
    if (extra.padding.bottom !== undefined) target.padding.bottom = extra.padding.bottom;
  }
  if (extra.border !== undefined) {
    if (extra.border.left !== undefined) target.border.left = extra.border.left;
    if (extra.border.right !== undefined) target.border.right = extra.border.right;
    if (extra.border.top !== undefined) target.border.top = extra.border.top;
    if (extra.border.bottom !== undefined) target.border.bottom = extra.border.bottom;
  }
  if (extra.alignItems !== undefined) target.alignItems = extra.alignItems;
  if (extra.alignSelf !== undefined) target.alignSelf = extra.alignSelf;
  if (extra.justifyItems !== undefined) target.justifyItems = extra.justifyItems;
  if (extra.justifySelf !== undefined) target.justifySelf = extra.justifySelf;
  if (extra.alignContent !== undefined) target.alignContent = extra.alignContent;
  if (extra.justifyContent !== undefined) target.justifyContent = extra.justifyContent;
  if (extra.gap !== undefined) {
    if (extra.gap.width !== undefined) target.gap.width = extra.gap.width;
    if (extra.gap.height !== undefined) target.gap.height = extra.gap.height;
  }
  if (extra.flexDirection !== undefined) target.flexDirection = extra.flexDirection;
  if (extra.flexWrap !== undefined) target.flexWrap = extra.flexWrap;
  if (extra.flexBasis !== undefined) target.flexBasis = extra.flexBasis;
  if (extra.flexGrow !== undefined) target.flexGrow = extra.flexGrow;
  if (extra.flexShrink !== undefined) target.flexShrink = extra.flexShrink;
  if (extra.gridTemplateRows !== undefined) target.gridTemplateRows = [...extra.gridTemplateRows];
  if (extra.gridTemplateColumns !== undefined) {
    target.gridTemplateColumns = [...extra.gridTemplateColumns];
  }
  if (extra.gridAutoRows !== undefined) target.gridAutoRows = [...extra.gridAutoRows];
  if (extra.gridAutoColumns !== undefined) target.gridAutoColumns = [...extra.gridAutoColumns];
  if (extra.gridRow !== undefined) {
    if (extra.gridRow.start !== undefined) target.gridRow.start = extra.gridRow.start;
    if (extra.gridRow.end !== undefined) target.gridRow.end = extra.gridRow.end;
  }
  if (extra.gridColumn !== undefined) {
    if (extra.gridColumn.start !== undefined) target.gridColumn.start = extra.gridColumn.start;
    if (extra.gridColumn.end !== undefined) target.gridColumn.end = extra.gridColumn.end;
  }
}

export function mapAlignItems(align: FlexAlign): AlignItemsValue {
  const t = taffy();
  switch (align) {
    case 'start':
      return t.AlignItems.FlexStart;
    case 'center':
      return t.AlignItems.Center;
    case 'end':
      return t.AlignItems.FlexEnd;
    case 'stretch':
      return t.AlignItems.Stretch;
  }
}

export function mapJustifyContent(justify: FlexJustify): JustifyContentValue {
  const t = taffy();
  switch (justify) {
    case 'start':
      return t.JustifyContent.FlexStart;
    case 'center':
      return t.JustifyContent.Center;
    case 'end':
      return t.JustifyContent.FlexEnd;
    case 'between':
      return t.JustifyContent.SpaceBetween;
    case 'around':
      return t.JustifyContent.SpaceAround;
    case 'evenly':
      return t.JustifyContent.SpaceEvenly;
  }
}

function mapDirection(direction: FlexDirection): FlexDirectionValue {
  const t = taffy();
  switch (direction) {
    case 'row':
      return t.FlexDirection.Row;
    case 'column':
      return t.FlexDirection.Column;
    case 'row-reverse':
      return t.FlexDirection.RowReverse;
    case 'column-reverse':
      return t.FlexDirection.ColumnReverse;
  }
}

function mapWrap(wrap: FlexWrap): FlexWrapValue {
  const t = taffy();
  if (wrap === true || wrap === 'wrap') return t.FlexWrap.Wrap;
  if (wrap === 'wrap-reverse') return t.FlexWrap.WrapReverse;
  return t.FlexWrap.NoWrap;
}

function buildFlexStyle(props: FlexProps, forcedDirection?: FlexDirection): TaffyStyleFull {
  const t = taffy();
  const st = t.Style.default();
  const extra = resolveMaybeProp(props.style);
  mergeTaffyStyle(st, extra);

  st.display = t.Display.Flex;

  const dir = forcedDirection ?? resolveMaybeProp(props.direction);
  if (dir !== undefined) {
    st.flexDirection = mapDirection(dir);
  } else if (extra?.flexDirection === undefined) {
    st.flexDirection = t.FlexDirection.Row;
  }

  const gap = resolveMaybeProp(props.gap);
  if (gap !== undefined) {
    const lp = t.LengthPercentage.length(gap);
    st.gap.width = lp;
    st.gap.height = lp;
  }
  const colGap = resolveMaybeProp(props.columnGap);
  if (colGap !== undefined) st.gap.width = t.LengthPercentage.length(colGap);
  const rowGap = resolveMaybeProp(props.rowGap);
  if (rowGap !== undefined) st.gap.height = t.LengthPercentage.length(rowGap);

  const self = resolveMaybeProp(props.alignSelf);
  if (self !== undefined) st.alignSelf = mapAlignItems(self);
  const align = resolveMaybeProp(props.align);
  if (align !== undefined) st.alignItems = mapAlignItems(align);

  const justify = resolveMaybeProp(props.justify);
  if (justify !== undefined) st.justifyContent = mapJustifyContent(justify);

  const wrap = resolveMaybeProp(props.wrap);
  if (wrap !== undefined) st.flexWrap = mapWrap(wrap);

  const padding = resolveMaybeProp(props.padding);
  if (padding !== undefined) applyPadding(st, padding);

  const grow = resolveMaybeProp(props.grow);
  if (grow !== undefined) st.flexGrow = grow;

  const shrink = resolveMaybeProp(props.shrink);
  if (shrink !== undefined) st.flexShrink = shrink;

  const width = resolveMaybeProp(props.width);
  if (width !== undefined) st.size.width = toTaffyDim(width);

  const height = resolveMaybeProp(props.height);
  if (height !== undefined) st.size.height = toTaffyDim(height);

  const minWidth = resolveMaybeProp(props.minWidth);
  if (minWidth !== undefined) st.minSize.width = toTaffyDim(minWidth);

  const minHeight = resolveMaybeProp(props.minHeight);
  if (minHeight !== undefined) st.minSize.height = toTaffyDim(minHeight);

  const maxWidth = resolveMaybeProp(props.maxWidth);
  if (maxWidth !== undefined) st.maxSize.width = toTaffyDim(maxWidth);

  const maxHeight = resolveMaybeProp(props.maxHeight);
  if (maxHeight !== undefined) st.maxSize.height = toTaffyDim(maxHeight);

  return st;
}

function hasReactiveFlexStyle(props: FlexProps): boolean {
  return (
    isReactiveAccessor(props.direction) ||
    isReactiveAccessor(props.gap) ||
    isReactiveAccessor(props.rowGap) ||
    isReactiveAccessor(props.columnGap) ||
    isReactiveAccessor(props.alignSelf) ||
    isReactiveAccessor(props.align) ||
    isReactiveAccessor(props.justify) ||
    isReactiveAccessor(props.wrap) ||
    isReactiveAccessor(props.padding) ||
    isReactiveAccessor(props.grow) ||
    isReactiveAccessor(props.shrink) ||
    isReactiveAccessor(props.width) ||
    isReactiveAccessor(props.height) ||
    isReactiveAccessor(props.minWidth) ||
    isReactiveAccessor(props.minHeight) ||
    isReactiveAccessor(props.maxWidth) ||
    isReactiveAccessor(props.maxHeight) ||
    isReactiveAccessor(props.style)
  );
}

function createFlexNode(
  props: FlexProps,
  forcedDirection: FlexDirection | undefined,
  children: readonly LimChild[],
): LimChild {
  const styleProp: Prop<TaffyStyle> = hasReactiveFlexStyle(props)
    ? computed(() => buildFlexStyle(props, forcedDirection))
    : fixed(buildFlexStyle(props, forcedDirection));
  const visualProp = toOptionalSignalProp(props.visual);
  const zIndexProp = toOptionalSignalProp(props.zIndex);

  return LimNode(
    {
      style: styleProp,
      ...(visualProp !== undefined ? { visual: visualProp } : {}),
      ...(zIndexProp !== undefined ? { zIndex: zIndexProp } : {}),
      ...(props.attach !== undefined ? { attach: props.attach } : {}),
    },
    ...children,
  );
}

export function Flex(_scope: Scope, props: FlexProps = {}, ...children: LimChild[]): LimChild {
  return createFlexNode(props, undefined, children);
}

export function Row(
  _scope: Scope,
  props: Omit<FlexProps, 'direction'> = {},
  ...children: LimChild[]
): LimChild {
  return createFlexNode(props, 'row', children);
}

export function Column(
  _scope: Scope,
  props: Omit<FlexProps, 'direction'> = {},
  ...children: LimChild[]
): LimChild {
  return createFlexNode(props, 'column', children);
}

export function Spacer(props?: SpacerProps): LimChild {
  const buildSpacerStyle = (): TaffyStyleFull => {
    const t = taffy();
    const st = t.Style.default();
    const width = resolveMaybeProp(props?.width);
    const height = resolveMaybeProp(props?.height);
    const grow = resolveMaybeProp(props?.grow);
    const fixedSize = width !== undefined || height !== undefined;

    st.flexGrow = grow ?? (fixedSize ? 0 : 1);
    st.flexShrink = fixedSize ? 0 : 1;
    if (width !== undefined) st.size.width = t.Dimension.length(width);
    if (height !== undefined) st.size.height = t.Dimension.length(height);
    return st;
  };

  const reactive =
    props !== undefined &&
    (isReactiveAccessor(props.grow) ||
      isReactiveAccessor(props.width) ||
      isReactiveAccessor(props.height));

  return LimNode({
    style: reactive ? computed(buildSpacerStyle) : fixed(buildSpacerStyle()),
    visual: fixed({ hit: HitMode.IgnoreSubtree }),
  });
}
