import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, test } from 'bun:test';
import type {
  AlignContentValue,
  AlignItemsValue,
  BoxSizingValue,
  DirectionValue,
  DisplayValue,
  FlexDirectionValue,
  FlexWrapValue,
  GridAutoFlowValue,
  JustifyContentValue,
  LimCoreTaffy,
  OverflowValue,
  PositionValue,
} from '@lim/ui-core';
import { createStrictMockLimCore } from './mockLimCore';

const TAFFY_API_RS_PATH = resolve(import.meta.dir, '../../../lim-rquickjs/src/taffy_api.rs');
const UI_CORE_TYPES_PATH = resolve(import.meta.dir, '../../ui-core/src/types.ts');

function parseRustI32Consts(source: string): Map<string, number> {
  const consts = new Map<string, number>();
  const re = /^const\s+([A-Z0-9_]+)\s*:\s*i32\s*=\s*(-?\d+)\s*;/gm;
  for (const match of source.matchAll(re)) {
    const name = match[1];
    const value = match[2];
    if (name !== undefined && value !== undefined) {
      consts.set(name, Number.parseInt(value, 10));
    }
  }
  return consts;
}

function sliceRustBuildNamespace(source: string): string {
  const start = source.indexOf('pub(crate) fn build_taffy_namespace');
  if (start === -1) {
    throw new Error('build_taffy_namespace not found in taffy_api.rs');
  }
  const end = source.indexOf('fn make_tagged_kind', start);
  if (end === -1) {
    throw new Error('end of build_taffy_namespace not found in taffy_api.rs');
  }
  return source.slice(start, end);
}

function parseRustNamespaceEnum(
  namespaceSource: string,
  varName: string,
  consts: ReadonlyMap<string, number>,
): Record<string, number> {
  const out: Record<string, number> = {};
  const re = new RegExp(`\\b${varName}\\.set\\("([^"]+)",\\s*([A-Z0-9_]+)\\)\\?;`, 'g');
  for (const match of namespaceSource.matchAll(re)) {
    const jsKey = match[1];
    const constName = match[2];
    if (jsKey === undefined || constName === undefined) continue;
    const val = consts.get(constName);
    if (val === undefined) {
      throw new Error(`Missing Rust const '${constName}' referenced by ${varName}.set("${jsKey}")`);
    }
    out[jsKey] = val;
  }
  return out;
}

function parseTsInterfaceEnumBlock(
  source: string,
  interfaceName: string,
  propName: string,
): Record<string, number> {
  const ifaceIdx = source.indexOf(`export interface ${interfaceName}`);
  if (ifaceIdx === -1) {
    throw new Error(`Interface '${interfaceName}' not found in types.ts`);
  }
  const ifaceSlice = source.slice(ifaceIdx);
  const propRe = new RegExp(`\\b${propName}:\\s*\\{([^}]*)\\};`);
  const propMatch = propRe.exec(ifaceSlice);
  if (!propMatch || propMatch[1] === undefined) {
    throw new Error(`Property '${propName}' not found on interface '${interfaceName}'`);
  }
  const out: Record<string, number> = {};
  const entryRe = /readonly\s+([A-Za-z0-9_]+)\s*:\s*(-?\d+)\s*;?/g;
  for (const entry of propMatch[1].matchAll(entryRe)) {
    const key = entry[1];
    const val = entry[2];
    if (key !== undefined && val !== undefined) {
      out[key] = Number.parseInt(val, 10);
    }
  }
  return out;
}

describe('Taffy 0.16 cross-language ABI contract (taffy_api.rs <-> @lim/ui-core <-> mockLimCore)', () => {
  const rustSource = readFileSync(TAFFY_API_RS_PATH, 'utf8');
  const rustNamespace = sliceRustBuildNamespace(rustSource);
  const tsSource = readFileSync(UI_CORE_TYPES_PATH, 'utf8');
  const rustConsts = parseRustI32Consts(rustSource);
  const mockTaffy = createStrictMockLimCore().core.taffy;

  const expectedEnums: ReadonlyArray<{
    readonly jsName:
      | 'Display'
      | 'Position'
      | 'BoxSizing'
      | 'Direction'
      | 'Overflow'
      | 'FlexDirection'
      | 'FlexWrap'
      | 'AlignItems'
      | 'AlignContent'
      | 'JustifyContent'
      | 'GridAutoFlow';
    readonly rustVar: string;
  }> = [
    { jsName: 'Display', rustVar: 'display' },
    { jsName: 'Position', rustVar: 'position' },
    { jsName: 'BoxSizing', rustVar: 'box_sizing' },
    { jsName: 'Direction', rustVar: 'direction' },
    { jsName: 'Overflow', rustVar: 'overflow' },
    { jsName: 'FlexDirection', rustVar: 'flex_dir' },
    { jsName: 'FlexWrap', rustVar: 'flex_wrap' },
    { jsName: 'AlignItems', rustVar: 'align_items' },
    { jsName: 'AlignContent', rustVar: 'obj' },
    { jsName: 'JustifyContent', rustVar: 'obj' },
    { jsName: 'GridAutoFlow', rustVar: 'grid_auto_flow' },
  ];

  test('every Taffy enum constant in mockLimCore and ui-core/src/types.ts matches taffy_api.rs 1:1', () => {
    for (const { jsName, rustVar } of expectedEnums) {
      const rustEnum = parseRustNamespaceEnum(rustNamespace, rustVar, rustConsts);
      expect(Object.keys(rustEnum).length).toBeGreaterThan(0);

      const tsEnum = parseTsInterfaceEnumBlock(tsSource, 'LimCoreTaffy', jsName);
      expect(tsEnum).toEqual(rustEnum);
      const mockEnum: Record<string, number> = { ...mockTaffy[jsName] };
      expect(mockEnum).toEqual(rustEnum);
    }

    // TrackSizing repeat sentinels
    expect(rustConsts.get('REPEAT_AUTO_FILL')).toBe(mockTaffy.TrackSizing.AutoFill);
    expect(rustConsts.get('REPEAT_AUTO_FIT')).toBe(mockTaffy.TrackSizing.AutoFit);
  });

  test('default Taffy style preserves Block + Relative and matches make_default_style_object', () => {
    const def = mockTaffy.Style.default();
    expect(def.display).toBe(mockTaffy.Display.Block);
    expect(def.display).toBe(0);
    expect(def.position).toBe(mockTaffy.Position.Relative);
    expect(def.position).toBe(1);
    expect(def.boxSizing).toBe(mockTaffy.BoxSizing.BorderBox);
    expect(def.direction).toBe(mockTaffy.Direction.Ltr);
    expect(def.alignItems).toBe(mockTaffy.AlignItems.Normal);
    expect(def.alignSelf).toBeNull();
    expect(def.alignContent).toBe(mockTaffy.AlignContent.Normal);
    expect(def.justifyContent).toBe(mockTaffy.JustifyContent.Normal);
    expect(def.justifyItems).toBe(mockTaffy.AlignItems.Normal);
    expect(def.justifySelf).toBeNull();
    expect(def.gridAutoFlow).toBe(mockTaffy.GridAutoFlow.Row);
  });

  test('compile-time literal value unions cover every LimCoreTaffy enum value', () => {
    const displayValues: readonly DisplayValue[] = [
      mockTaffy.Display.Block,
      mockTaffy.Display.FlowRoot,
      mockTaffy.Display.Flex,
      mockTaffy.Display.Grid,
      mockTaffy.Display.None,
    ];
    const positionValues: readonly PositionValue[] = [
      mockTaffy.Position.Static,
      mockTaffy.Position.Relative,
      mockTaffy.Position.Absolute,
      mockTaffy.Position.Fixed,
      mockTaffy.Position.Sticky,
    ];
    const boxSizingValues: readonly BoxSizingValue[] = [
      mockTaffy.BoxSizing.BorderBox,
      mockTaffy.BoxSizing.ContentBox,
    ];
    const directionValues: readonly DirectionValue[] = [
      mockTaffy.Direction.Ltr,
      mockTaffy.Direction.Rtl,
    ];
    const overflowValues: readonly OverflowValue[] = [
      mockTaffy.Overflow.Visible,
      mockTaffy.Overflow.Clip,
      mockTaffy.Overflow.Hidden,
      mockTaffy.Overflow.Scroll,
    ];
    const flexDirValues: readonly FlexDirectionValue[] = [
      mockTaffy.FlexDirection.Row,
      mockTaffy.FlexDirection.Column,
      mockTaffy.FlexDirection.RowReverse,
      mockTaffy.FlexDirection.ColumnReverse,
    ];
    const flexWrapValues: readonly FlexWrapValue[] = [
      mockTaffy.FlexWrap.NoWrap,
      mockTaffy.FlexWrap.Wrap,
      mockTaffy.FlexWrap.WrapReverse,
      mockTaffy.FlexWrap.Balance,
      mockTaffy.FlexWrap.BalanceReverse,
    ];
    const alignItemsValues: readonly AlignItemsValue[] = [
      mockTaffy.AlignItems.Normal,
      mockTaffy.AlignItems.Start,
      mockTaffy.AlignItems.End,
      mockTaffy.AlignItems.FlexStart,
      mockTaffy.AlignItems.FlexEnd,
      mockTaffy.AlignItems.SelfStart,
      mockTaffy.AlignItems.SelfEnd,
      mockTaffy.AlignItems.Center,
      mockTaffy.AlignItems.Baseline,
      mockTaffy.AlignItems.Stretch,
    ];
    const alignContentValues: readonly AlignContentValue[] = [
      mockTaffy.AlignContent.Normal,
      mockTaffy.AlignContent.Start,
      mockTaffy.AlignContent.End,
      mockTaffy.AlignContent.FlexStart,
      mockTaffy.AlignContent.FlexEnd,
      mockTaffy.AlignContent.Center,
      mockTaffy.AlignContent.Stretch,
      mockTaffy.AlignContent.SpaceBetween,
      mockTaffy.AlignContent.SpaceEvenly,
      mockTaffy.AlignContent.SpaceAround,
    ];
    const justifyContentValues: readonly JustifyContentValue[] = [
      mockTaffy.JustifyContent.Normal,
      mockTaffy.JustifyContent.Start,
      mockTaffy.JustifyContent.End,
      mockTaffy.JustifyContent.FlexStart,
      mockTaffy.JustifyContent.FlexEnd,
      mockTaffy.JustifyContent.Center,
      mockTaffy.JustifyContent.Stretch,
      mockTaffy.JustifyContent.SpaceBetween,
      mockTaffy.JustifyContent.SpaceEvenly,
      mockTaffy.JustifyContent.SpaceAround,
    ];
    const gridAutoFlowValues: readonly GridAutoFlowValue[] = [
      mockTaffy.GridAutoFlow.Row,
      mockTaffy.GridAutoFlow.Column,
      mockTaffy.GridAutoFlow.RowDense,
      mockTaffy.GridAutoFlow.ColumnDense,
    ];

    const typedTaffy: LimCoreTaffy = mockTaffy;
    expect(typedTaffy.Dimension.ZERO).toBeDefined();
    expect(typedTaffy.Dimension.AUTO).toBeDefined();
    expect(typedTaffy.LengthPercentage.ZERO).toBeDefined();
    expect(typedTaffy.LengthPercentageAuto.ZERO).toBeDefined();
    expect(typedTaffy.LengthPercentageAuto.AUTO).toBeDefined();
    expect(displayValues).toEqual([0, 1, 2, 3, 4]);
    expect(positionValues).toEqual([0, 1, 2, 3, 4]);
    expect(boxSizingValues).toEqual([0, 1]);
    expect(directionValues).toEqual([0, 1]);
    expect(overflowValues).toEqual([0, 1, 2, 3]);
    expect(flexDirValues).toEqual([0, 1, 2, 3]);
    expect(flexWrapValues).toEqual([0, 1, 2, 3, 4]);
    expect(alignItemsValues).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    expect(alignContentValues).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    expect(justifyContentValues).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    expect(gridAutoFlowValues).toEqual([0, 1, 2, 3]);
  });
});
