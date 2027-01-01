/**
 * Native Taffy Grid layout primitive (`Grid`).
 *
 * Uses Taffy `Display.Grid` exclusively. Numeric `columns` automatically generates equal-width
 * tracks using `minmax(0, 1fr)` when supported by the native Taffy binding (falling back to
 * `fr(1)` in minimal mocks) so wide children never blow out equal-column grids.
 */

import { taffy } from '@lim/ui-core';
import type { TaffyStyle, TaffyStyleFull, Track, VisualSpec } from '@lim/ui-core';
import { LimNode, computed, fixed } from '@lim/signals-runtime';
import type { AttachInput, LimChild, Prop, Scope } from '@lim/signals-runtime';
import {
  applyPadding,
  isReactiveAccessor,
  mapAlignItems,
  mapJustifyContent,
  mergeTaffyStyle,
  resolveMaybeProp,
  toOptionalSignalProp,
  toTaffyDim,
} from './Flex';
import type { DimensionInput, FlexAlign, FlexJustify, MaybeProp, SpacingInput } from './Flex';

export interface GridProps {
  readonly columns?: MaybeProp<number | readonly Track[] | undefined> | undefined;
  readonly rows?: MaybeProp<number | readonly Track[] | undefined> | undefined;
  readonly gap?: MaybeProp<number | undefined> | undefined;
  readonly columnGap?: MaybeProp<number | undefined> | undefined;
  readonly rowGap?: MaybeProp<number | undefined> | undefined;
  readonly padding?: MaybeProp<SpacingInput | undefined> | undefined;
  readonly align?: MaybeProp<FlexAlign | undefined> | undefined;
  readonly justify?: MaybeProp<FlexJustify | undefined> | undefined;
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

interface TrackSizingWithMinmax {
  minmax?(min: Track, max: Track): Track;
}

function makeEqualColumnTrack(): Track {
  const t = taffy();
  const ts = t.TrackSizing as typeof t.TrackSizing & TrackSizingWithMinmax;
  if (typeof ts.minmax === 'function') {
    return ts.minmax(t.TrackSizing.length(0), t.TrackSizing.fr(1));
  }
  return t.TrackSizing.fr(1);
}

function buildGridStyle(props: GridProps): TaffyStyleFull {
  const t = taffy();
  const st = t.Style.default();
  const extra = resolveMaybeProp(props.style);
  mergeTaffyStyle(st, extra);

  st.display = t.Display.Grid;

  const columns = resolveMaybeProp(props.columns);
  if (columns !== undefined) {
    if (typeof columns === 'number') {
      const count = Math.max(0, Math.floor(columns));
      st.gridTemplateColumns = Array.from({ length: count }, () => makeEqualColumnTrack());
    } else {
      st.gridTemplateColumns = [...columns];
    }
  }

  const rows = resolveMaybeProp(props.rows);
  if (rows !== undefined) {
    if (typeof rows === 'number') {
      const count = Math.max(0, Math.floor(rows));
      st.gridTemplateRows = Array.from({ length: count }, () => t.TrackSizing.auto());
    } else {
      st.gridTemplateRows = [...rows];
    }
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

  const padding = resolveMaybeProp(props.padding);
  if (padding !== undefined) applyPadding(st, padding);

  const align = resolveMaybeProp(props.align);
  if (align !== undefined) st.alignItems = mapAlignItems(align);

  const justify = resolveMaybeProp(props.justify);
  if (justify !== undefined) st.justifyContent = mapJustifyContent(justify);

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

function hasReactiveGridStyle(props: GridProps): boolean {
  return (
    isReactiveAccessor(props.columns) ||
    isReactiveAccessor(props.rows) ||
    isReactiveAccessor(props.gap) ||
    isReactiveAccessor(props.columnGap) ||
    isReactiveAccessor(props.rowGap) ||
    isReactiveAccessor(props.padding) ||
    isReactiveAccessor(props.align) ||
    isReactiveAccessor(props.justify) ||
    isReactiveAccessor(props.width) ||
    isReactiveAccessor(props.height) ||
    isReactiveAccessor(props.minWidth) ||
    isReactiveAccessor(props.minHeight) ||
    isReactiveAccessor(props.maxWidth) ||
    isReactiveAccessor(props.maxHeight) ||
    isReactiveAccessor(props.style)
  );
}

export function Grid(_scope: Scope, props: GridProps = {}, ...children: LimChild[]): LimChild {
  const styleProp: Prop<TaffyStyle> = hasReactiveGridStyle(props)
    ? computed(() => buildGridStyle(props))
    : fixed(buildGridStyle(props));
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
