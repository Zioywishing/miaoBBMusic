/**
 * Strict native TypeScript contract for `globalThis.__lim_core` (`@lim/ui-core`).
 *
 * Mirrors `lim-ui-core` (Taffy 0.16 + Skia) and the exact `bindings/lim-rquickjs` runtime
 * parsers with zero H5/DOM/CSSOM abstractions and zero unsupported legacy forms.
 */

// ---------------------------------------------------------------------------
// 1. Strongly-typed Slots & Opaque Engine Handles
// ---------------------------------------------------------------------------

export enum SlotKind {
  Scalar = 'scalar',
  Vec2 = 'vec2',
  Vec4 = 'vec4',
  Matrix = 'matrix',
  Image = 'image',
}

/** Wire string union matching `SlotKind` enum values for native FFI boundary compatibility. */
export type SlotKindValue = `${SlotKind}`;

export enum RuntimeEffectKind {
  Shader = 'shader',
  Blender = 'blender',
}

export enum LimHandleBrand {
  Image = 'ImageHandle',
  Node = 'NodeHandle',
  Slot = 'SlotHandle',
  RuntimeEffect = 'RuntimeEffectHandle',
  ReactivePaint = 'ReactivePaintHandle',
  ReactiveImageFilter = 'ReactiveImageFilterHandle',
  Picture = 'PictureHandle',
  ReactivePicture = 'ReactivePictureHandle',
}

export type Vec2 = readonly [number, number];
export type Vec4 = readonly [number, number, number, number];
/** 3x3 row-major affine/perspective Skia matrix (9 floats). */
export type Matrix3 = readonly [
  number,
  number,
  number,
  number,
  number,
  number,
  number,
  number,
  number,
];
/** Linear or sRGB RGBA float color tuple `[r, g, b, a]` in `0..1`. */
export type Color4f = [number, number, number, number];
/** Object color form returned by `skia.Color4f(r, g, b, a)`. */
export interface Color4fObject {
  readonly r: number;
  readonly g: number;
  readonly b: number;
  readonly a?: number;
}
/** Accepted Skia color input for native paints and picture draw commands. */
export type Color4fInput = Color4f | readonly [number, number, number, number] | Color4fObject;

export interface ImageHandle {
  readonly __limBrand: 'ImageHandle';
}

export interface SlotTypes {
  scalar: number;
  vec2: readonly [number, number];
  vec4: readonly [number, number, number, number];
  matrix: Matrix3;
  image: ImageHandle | null;
}

export interface NodeHandle {
  readonly __limBrand: 'NodeHandle';
}

export interface SlotHandle<K extends SlotKindValue = SlotKindValue> {
  readonly __limBrand: 'SlotHandle';
  readonly kind: K;
}

export interface RuntimeEffectHandle {
  readonly __limBrand: 'RuntimeEffectHandle';
}

export interface ReactivePaintHandle {
  readonly __limBrand: 'ReactivePaintHandle';
}

export interface ReactiveImageFilterHandle {
  readonly __limBrand: 'ReactiveImageFilterHandle';
}

export interface PictureHandle {
  readonly __limBrand: 'PictureHandle';
}

export interface ReactivePictureHandle {
  readonly __limBrand: 'ReactivePictureHandle';
}

export type AnyPictureHandle = PictureHandle | ReactivePictureHandle;

// ---------------------------------------------------------------------------
// 2. Geometry, Layout & Spatial Types
// ---------------------------------------------------------------------------

export interface Point {
  x: number;
  y: number;
}

export interface Size {
  width: number;
  height: number;
}

export interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface IRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export type RectTuple = readonly [number, number, number, number];

export interface LayoutRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export type RectInput = Rect | LayoutRect | RectTuple;

export type RRectRadii = readonly [number, number, number, number, number, number, number, number];
export type ScalarOrSlot = number | SlotHandle<'scalar'>;
export type SelfRRectRadii = readonly [
  ScalarOrSlot,
  ScalarOrSlot,
  ScalarOrSlot,
  ScalarOrSlot,
  ScalarOrSlot,
  ScalarOrSlot,
  ScalarOrSlot,
  ScalarOrSlot,
];

export interface UniformRRect {
  rect: RectInput;
  rx?: number;
  ry?: number;
  radius?: number;
}

export interface ComplexRRect {
  rect: RectInput;
  /** Corner radii in Skia order: `[tlx, tly, trx, try, brx, bry, blx, bly]`. */
  radii: RRectRadii;
}

export type RRect = UniformRRect | ComplexRRect;

export interface UniformSelfRRect {
  rx?: ScalarOrSlot | undefined;
  ry?: ScalarOrSlot | undefined;
  radius?: ScalarOrSlot | undefined;
  inset?: number | undefined;
}

export interface ComplexSelfRRect {
  /** Corner radii in Skia order: `[tlx, tly, trx, try, brx, bry, blx, bly]`. */
  radii: SelfRRectRadii;
  inset?: number | undefined;
}

export type SelfRRect = UniformSelfRRect | ComplexSelfRRect;

export interface ViewportStats {
  totalLayoutPasses: number;
  totalPlanCompiles: number;
}

export interface EngineResourceStats {
  readonly slots: number;
  readonly jsSlots: number;
  readonly runtimeEffects: number;
  readonly pictures: number;
  readonly reactivePictures: number;
  readonly reactivePaints: number;
  readonly reactiveFilters: number;
}

export interface Hit {
  node: NodeHandle;
  localPosition: Point;
}

/**
 * Scoped spatial query snapshot (`SpatialSnapshot<'_>`).
 * MUST NOT escape the `engine.withSpatial(...)` callback; accessing after return throws `ExpiredScope`.
 */
export interface SpatialSnapshot {
  viewport(): number;
  version(): number;
  spatialVersion(): number;
  contains(node: NodeHandle): boolean;
  visualPath(node: NodeHandle): NodeHandle[];
  visualParent(node: NodeHandle): NodeHandle | null;
  worldMatrix(node: NodeHandle): Matrix3;
  worldRect(node: NodeHandle): LayoutRect;
  mapPoint(from: NodeHandle | null, to: NodeHandle | null, point: Point | Vec2): Vec2;
  mapPoint(from: NodeHandle | null, to: NodeHandle | null, x: number, y: number): Vec2;
  mapRect(from: NodeHandle | null, to: NodeHandle | null, rect: RectInput): LayoutRect;
  hitTestTop(point: Point | Vec2): NodeHandle | null;
  hitTestTop(x: number, y: number): NodeHandle | null;
  hitTest(point: Point | Vec2): Hit[];
  hitTest(x: number, y: number): Hit[];
}

// ---------------------------------------------------------------------------
// 3. Native Taffy 0.16 Types (Zero CSS Strings!)
// ---------------------------------------------------------------------------

export type DisplayValue = 0 | 1 | 2 | 3 | 4;
export type PositionValue = 0 | 1 | 2 | 3 | 4;
export type BoxSizingValue = 0 | 1;
export type DirectionValue = 0 | 1;
export type OverflowValue = 0 | 1 | 2 | 3;
export type FlexDirectionValue = 0 | 1 | 2 | 3;
export type FlexWrapValue = 0 | 1 | 2 | 3 | 4;
export type AlignItemsValue = 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9;
export type AlignContentValue = 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9;
export type JustifyContentValue = 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9;
export type GridAutoFlowValue = 0 | 1 | 2 | 3;

/** Branded Taffy Dimension created via `taffy.Dimension.*`. */
export interface Dim {
  readonly __limTaffyKind?: 'Dim';
}

/** Branded Taffy LengthPercentage created via `taffy.LengthPercentage.*`. */
export interface LP {
  readonly __limTaffyKind?: 'LP';
}

/** Branded Taffy LengthPercentageAuto created via `taffy.LengthPercentageAuto.*`. */
export interface LPA {
  readonly __limTaffyKind?: 'LPA';
}

/** Branded Taffy TrackSizingFunction created via `taffy.TrackSizing.*`. */
export interface Track {
  readonly __limTaffyKind?: 'Track';
}

export type GridPlacement =
  | { kind: 'auto' }
  | { kind: 'line'; value: number }
  | { kind: 'span'; value: number };

export interface TaffyRect<T> {
  left: T;
  right: T;
  top: T;
  bottom: T;
}

export interface TaffySize<T> {
  width: T;
  height: T;
}

export interface TaffyPoint<T> {
  x: T;
  y: T;
}

export interface TaffyLine<T> {
  start: T;
  end: T;
}

/**
 * Full Taffy `Style` object returned by `taffy.Style.default()`.
 * All nested geometric structs (`size`, `inset`, `margin`, `padding`, `border`, `gap`, `overflow`)
 * are guaranteed initialized so direct mutation (`style.size.width = taffy.Dimension.percent(1)`)
 * is statically type-safe under `strict: true`.
 */
export interface TaffyStyleFull {
  display: DisplayValue;
  boxSizing: BoxSizingValue;
  position: PositionValue;
  direction: DirectionValue;
  overflow: TaffyPoint<OverflowValue>;
  scrollbarWidth: number;
  inset: TaffyRect<LPA>;
  size: TaffySize<Dim>;
  minSize: TaffySize<Dim>;
  maxSize: TaffySize<Dim>;
  aspectRatio: number | null;
  margin: TaffyRect<LPA>;
  padding: TaffyRect<LP>;
  border: TaffyRect<LP>;
  alignItems: AlignItemsValue | null;
  alignSelf: AlignItemsValue | null;
  justifyItems: AlignItemsValue | null;
  justifySelf: AlignItemsValue | null;
  alignContent: AlignContentValue | null;
  justifyContent: JustifyContentValue | null;
  gap: TaffySize<LP>;
  flexDirection: FlexDirectionValue;
  flexWrap: FlexWrapValue;
  flexBasis: Dim;
  flexGrow: number;
  flexShrink: number;
  gridAutoFlow: GridAutoFlowValue;
  gridTemplateRows: Track[];
  gridTemplateColumns: Track[];
  gridAutoRows: Track[];
  gridAutoColumns: Track[];
  gridRow: TaffyLine<GridPlacement>;
  gridColumn: TaffyLine<GridPlacement>;
}

/**
 * Native Taffy `Style` accepted by `engine.createNode`, `engine.setStyle`, and `<LimNode :style>`.
 * Accepts either a full object from `taffy.Style.default()` or a partial native Taffy struct.
 */
export interface TaffyStyle {
  display?: DisplayValue | undefined;
  boxSizing?: BoxSizingValue | undefined;
  position?: PositionValue | undefined;
  direction?: DirectionValue | undefined;
  overflow?: Partial<TaffyPoint<OverflowValue>> | undefined;
  scrollbarWidth?: number | undefined;
  inset?: Partial<TaffyRect<LPA>> | undefined;
  size?: Partial<TaffySize<Dim>> | undefined;
  minSize?: Partial<TaffySize<Dim>> | undefined;
  maxSize?: Partial<TaffySize<Dim>> | undefined;
  aspectRatio?: number | null | undefined;
  margin?: Partial<TaffyRect<LPA>> | undefined;
  padding?: Partial<TaffyRect<LP>> | undefined;
  border?: Partial<TaffyRect<LP>> | undefined;
  alignItems?: AlignItemsValue | null | undefined;
  alignSelf?: AlignItemsValue | null | undefined;
  justifyItems?: AlignItemsValue | null | undefined;
  justifySelf?: AlignItemsValue | null | undefined;
  alignContent?: AlignContentValue | null | undefined;
  justifyContent?: JustifyContentValue | null | undefined;
  gap?: Partial<TaffySize<LP>> | undefined;
  flexDirection?: FlexDirectionValue | undefined;
  flexWrap?: FlexWrapValue | undefined;
  flexBasis?: Dim | undefined;
  flexGrow?: number | undefined;
  flexShrink?: number | undefined;
  gridAutoFlow?: GridAutoFlowValue | undefined;
  gridTemplateRows?: readonly Track[] | undefined;
  gridTemplateColumns?: readonly Track[] | undefined;
  gridAutoRows?: readonly Track[] | undefined;
  gridAutoColumns?: readonly Track[] | undefined;
  gridRow?: Partial<TaffyLine<GridPlacement>> | undefined;
  gridColumn?: Partial<TaffyLine<GridPlacement>> | undefined;
}

// ---------------------------------------------------------------------------
// 4. Native Skia VisualSpec, DrawOp, SaveLayerSpec & Reactive Binding Specs
// ---------------------------------------------------------------------------

export enum PathFillType {
  Winding = 'winding',
  EvenOdd = 'evenOdd',
  InverseWinding = 'inverseWinding',
  InverseEvenOdd = 'inverseEvenOdd',
}

export type PathFillTypeValue = `${PathFillType}`;

export enum PathCmdOp {
  MoveTo = 'moveTo',
  LineTo = 'lineTo',
  QuadTo = 'quadTo',
  CubicTo = 'cubicTo',
  Close = 'close',
  AddRect = 'addRect',
  AddCircle = 'addCircle',
  AddOval = 'addOval',
  AddRRect = 'addRRect',
}

export type PathCommand =
  | { op: 'moveTo'; x: number; y: number }
  | { op: 'lineTo'; x: number; y: number }
  | { op: 'quadTo'; cx: number; cy: number; x: number; y: number }
  | { op: 'cubicTo'; c1x: number; c1y: number; c2x: number; c2y: number; x: number; y: number }
  | { op: 'close' }
  | { op: 'addRect'; rect: RectInput }
  | { op: 'addCircle'; cx: number; cy: number; radius: number }
  | { op: 'addOval'; rect: RectInput }
  | ({ op: 'addRRect' } & RRect);

export interface CommandPathSpec {
  fillType?: PathFillTypeValue | undefined;
  commands: readonly PathCommand[];
  matrix?: Matrix3 | undefined;
}

export interface SvgPathSpec {
  svg: string;
  fillType?: PathFillTypeValue | undefined;
  matrix?: Matrix3 | undefined;
}

export type PathSpec = CommandPathSpec | SvgPathSpec;

export enum NodeShapeKind {
  SelfBox = 'SelfBox',
  SelfRRect = 'SelfRRect',
  Rect = 'Rect',
  RRect = 'RRect',
  Path = 'Path',
  SlotRRect = 'SlotRRect',
}

export type NodeShape =
  | { kind: 'SelfBox' }
  | ({ kind: 'SelfRRect' } & SelfRRect)
  | { kind: 'Rect'; rect: RectInput }
  | ({ kind: 'RRect' } & RRect)
  | ({ kind: 'Path' } & PathSpec)
  | { kind: 'Path'; path: PathSpec }
  | {
      readonly kind: 'SlotRRect';
      readonly rect: SlotHandle<'vec4'>;
      readonly radius?: SlotHandle<'scalar'> | number | undefined;
      readonly inset?: number | undefined;
    };

export enum ClipScope {
  None = 'None',
  Self = 'Self',
  Content = 'Content',
  Children = 'Children',
  All = 'All',
  ContentAndChildren = 'ContentAndChildren',
}

export type ClipScopeValue = `${ClipScope}`;

export enum HitMode {
  Auto = 'Auto',
  SelfOnly = 'SelfOnly',
  Opaque = 'Opaque',
  PassThrough = 'PassThrough',
  PassThroughSelf = 'PassThroughSelf',
  None = 'None',
  IgnoreSubtree = 'IgnoreSubtree',
}

export type HitModeValue = `${HitMode}`;

export enum BoundsPolicyKind {
  Auto = 'Auto',
  Envelope = 'Envelope',
  Unbounded = 'Unbounded',
}

export type BoundsPolicy =
  | { kind: 'Auto' }
  | { kind: 'Envelope'; rect: RectInput }
  | { kind: 'Unbounded' };

export enum TileMode {
  Clamp = 'Clamp',
  Repeat = 'Repeat',
  Mirror = 'Mirror',
  Decal = 'Decal',
}

export type TileModeValue = 'clamp' | 'repeat' | 'mirror' | 'decal' | `${TileMode}`;

export enum PaintStyle {
  Fill = 'fill',
  Stroke = 'stroke',
  StrokeAndFill = 'strokeAndFill',
}

export type PaintStyleValue = `${PaintStyle}` | 'Fill' | 'Stroke' | 'StrokeAndFill';

export enum StrokeCap {
  Butt = 'butt',
  Round = 'round',
  Square = 'square',
}

export type StrokeCapValue = `${StrokeCap}` | 'Butt' | 'Round' | 'Square';

export enum StrokeJoin {
  Miter = 'miter',
  Round = 'round',
  Bevel = 'bevel',
}

export type StrokeJoinValue = `${StrokeJoin}` | 'Miter' | 'Round' | 'Bevel';

export enum BlendMode {
  Clear = 'clear',
  Src = 'src',
  Dst = 'dst',
  SrcOver = 'srcOver',
  DstOver = 'dstOver',
  SrcIn = 'srcIn',
  DstIn = 'dstIn',
  SrcOut = 'srcOut',
  DstOut = 'dstOut',
  SrcATop = 'srcATop',
  DstATop = 'dstATop',
  Xor = 'xor',
  Plus = 'plus',
  Modulate = 'modulate',
  Screen = 'screen',
  Overlay = 'overlay',
  Darken = 'darken',
  Lighten = 'lighten',
  ColorDodge = 'colorDodge',
  ColorBurn = 'colorBurn',
  HardLight = 'hardLight',
  SoftLight = 'softLight',
  Difference = 'difference',
  Exclusion = 'exclusion',
  Multiply = 'multiply',
  Hue = 'hue',
  Saturation = 'saturation',
  Color = 'color',
  Luminosity = 'luminosity',
}

export type BlendModeValue =
  | `${BlendMode}`
  | 'Clear'
  | 'Src'
  | 'Dst'
  | 'SrcOver'
  | 'DstOver'
  | 'SrcIn'
  | 'DstIn'
  | 'SrcOut'
  | 'DstOut'
  | 'SrcATop'
  | 'DstATop'
  | 'Xor'
  | 'Plus'
  | 'Modulate'
  | 'Screen'
  | 'Overlay'
  | 'Darken'
  | 'Lighten'
  | 'ColorDodge'
  | 'ColorBurn'
  | 'HardLight'
  | 'SoftLight'
  | 'Difference'
  | 'Exclusion'
  | 'Multiply'
  | 'Hue'
  | 'Saturation'
  | 'Color'
  | 'Luminosity';

export enum SrcRectConstraint {
  Strict = 'strict',
  Fast = 'fast',
}

export type SrcRectConstraintValue = `${SrcRectConstraint}` | 'Strict' | 'Fast';

export enum FilterMode {
  Nearest = 'nearest',
  Linear = 'linear',
}

export type FilterModeValue = `${FilterMode}` | 'Nearest' | 'Linear';

export enum MipmapMode {
  None = 'none',
  Nearest = 'nearest',
  Linear = 'linear',
}

export type MipmapModeValue = `${MipmapMode}` | 'None' | 'Nearest' | 'Linear';

export enum SamplingPreset {
  Nearest = 'nearest',
  Linear = 'linear',
  LinearMipmap = 'linearMipmap',
  Cubic = 'cubic',
}

export type SamplingOptions =
  | `${SamplingPreset}`
  | 'Nearest'
  | 'Linear'
  | 'Cubic'
  | { filter?: FilterModeValue; mipmap?: MipmapModeValue };

export interface LinearGradientSpec {
  readonly kind: 'linear';
  readonly start: Vec2;
  readonly end: Vec2;
  readonly colors: readonly Color4fInput[];
  readonly positions?: readonly number[] | undefined;
  readonly tileMode?: TileModeValue | undefined;
}

export interface PaintSpec {
  color?: Color4fInput;
  style?: PaintStyleValue;
  strokeWidth?: number;
  strokeMiter?: number;
  strokeCap?: StrokeCapValue;
  strokeJoin?: StrokeJoinValue;
  antiAlias?: boolean;
  blendMode?: BlendModeValue;
  gradient?: LinearGradientSpec | undefined;
}

export type PaintInput = PaintSpec | ReactivePaintHandle;

export interface Portal {
  target: NodeHandle;
  anchor?: NodeHandle | null;
}

export interface SaveLayerSpec {
  opacity?: number | SlotHandle<'scalar'>;
  paint?: PaintInput | null;
  backdrop?: ReactiveImageFilterHandle | null;
  backdropTileMode?: TileModeValue;
  tileMode?: TileModeValue;
  boundsHint?: RectInput | null;
  bounds?: BoundsPolicy;
}

export enum DrawOpKind {
  Shape = 'shape',
  Image = 'image',
  Picture = 'picture',
  Backdrop = 'backdrop',
}

export interface ShapeDrawOp {
  op: 'shape';
  geometry?: NodeShape | null;
  paint: PaintInput;
  bounds?: BoundsPolicy;
}

export interface ImageDrawOp {
  op: 'image';
  source: SlotHandle<'image'> | ImageHandle;
  src?: RectInput | { rect: RectInput; constraint?: SrcRectConstraintValue } | null;
  dst?: RectInput | null;
  sampling?: SamplingOptions;
  paint?: PaintInput | null;
  bounds?: BoundsPolicy;
}

export interface PictureDrawOp {
  op: 'picture';
  handle: AnyPictureHandle;
  matrix?: Matrix3 | SlotHandle<'matrix'> | null;
  paint?: PaintInput | null;
  bounds?: BoundsPolicy;
}

export interface BackdropDrawOp {
  op: 'backdrop';
  filter: ReactiveImageFilterHandle;
  tileMode?: TileModeValue;
  bounds?: BoundsPolicy;
}

export type DrawOp = ShapeDrawOp | ImageDrawOp | PictureDrawOp | BackdropDrawOp;

export interface VisualSpec {
  shape?: NodeShape;
  clip?: ClipScopeValue;
  hit?: HitModeValue;
  transform?: Matrix3 | SlotHandle<'matrix'> | null;
  transformBounds?: BoundsPolicy;
  scroll?: SlotHandle<'vec2'> | null;
  layer?: SaveLayerSpec | null;
  zIndex?: number;
  portal?: Portal | null;
  underlay?: readonly DrawOp[];
  content?: readonly DrawOp[];
  overlay?: readonly DrawOp[];
}

// ---------------------------------------------------------------------------
// 5. Native Rust-side Reactive Binding Specs (Zero JS Hot-Path Re-entry!)
// ---------------------------------------------------------------------------

export enum UniformBuiltin {
  SelfSize = 'selfSize',
}

export type UniformBinding =
  | number
  | readonly number[]
  | SlotHandle<'scalar'>
  | SlotHandle<'vec2'>
  | SlotHandle<'vec4'>
  | SlotHandle<'matrix'>
  | { readonly builtin: 'selfSize' };

export interface ShaderPaintBindingSpec {
  effect: RuntimeEffectHandle;
  uniforms?: Readonly<Record<string, UniformBinding>>;
  children?: Readonly<Record<string, SlotHandle<'image'>>>;
  paint?: PaintSpec;
}

export enum CropPreset {
  SelfBox = 'selfBox',
}

export type CropSpec =
  | 'selfBox'
  | { readonly outset: number }
  | { readonly outsetX: number; readonly outsetY?: number }
  | { readonly outsetX?: number; readonly outsetY: number }
  | RectInput;

export enum FilterNodeKind {
  Blur = 'blur',
  Crop = 'crop',
  MatrixTransform = 'matrixTransform',
  RuntimeShader = 'runtimeShader',
  Blend = 'blend',
  Shader = 'shader',
}

export type MatrixTransformFilterNodeSpec =
  | {
      kind: 'matrixTransform';
      matrix: Matrix3 | SlotHandle<'matrix'>;
      sampling?: SamplingOptions;
      input?: FilterNodeSpec | null;
    }
  | {
      kind: 'matrixTransform';
      scaleX: number;
      scaleY: number;
      sampling?: SamplingOptions;
      input?: FilterNodeSpec | null;
    };

export type FilterNodeSpec =
  | {
      kind: 'blur';
      sigmaX: number;
      sigmaY: number;
      tileMode?: TileModeValue;
      crop?: CropSpec | null;
      input?: FilterNodeSpec | null;
    }
  | {
      kind: 'crop';
      rect: CropSpec;
      tileMode?: TileModeValue;
      input?: FilterNodeSpec | null;
    }
  | MatrixTransformFilterNodeSpec
  | {
      kind: 'runtimeShader';
      effect: RuntimeEffectHandle;
      sampleRadius: number;
      childShaderName: string;
      restrictOutputToInputBounds?: boolean;
      uniforms?: Readonly<Record<string, UniformBinding>>;
      input?: FilterNodeSpec | null;
    }
  | {
      kind: 'blend';
      blender: RuntimeEffectHandle;
      uniforms?: Readonly<Record<string, UniformBinding>>;
      background?: FilterNodeSpec | null;
      foreground?: FilterNodeSpec | null;
      crop?: CropSpec | null;
    }
  | {
      kind: 'shader';
      effect: RuntimeEffectHandle;
      uniforms?: Readonly<Record<string, UniformBinding>>;
      crop?: CropSpec | null;
    };

/** Native recursive Skia ImageFilter DAG accepted by `skia.bindBackdropFilter`. */
export type BackdropFilterBindingSpec = FilterNodeSpec;

export enum PictureCmdOp {
  DrawRect = 'drawRect',
  DrawRRect = 'drawRRect',
  DrawCircle = 'drawCircle',
  DrawLine = 'drawLine',
  DrawPath = 'drawPath',
  DrawText = 'drawText',
}

export type NativePictureCmd =
  | { op: 'drawRect'; rect: RectInput; paint: PaintSpec }
  | ({ op: 'drawRRect'; paint: PaintSpec } & RRect)
  | { op: 'drawCircle'; cx: number; cy: number; radius: number; paint: PaintSpec }
  | { op: 'drawLine'; x0: number; y0: number; x1: number; y1: number; paint: PaintSpec }
  | { op: 'drawPath'; path: PathSpec; paint: PaintSpec }
  /** Requires `lim-rquickjs` Cargo feature `textlayout`. */
  | {
      op: 'drawText';
      text: string;
      x?: number;
      y?: number;
      fontSize?: number;
      color?: Color4fInput;
      paint?: PaintSpec;
      maxWidth?: number;
      fontFamily?: string;
    };

// ---------------------------------------------------------------------------
// 6. Locked `globalThis.__lim_core` Global Interface
// ---------------------------------------------------------------------------

export interface LimCoreEngine {
  createViewport(id: number, size: Size, dpr: number, rootStyle?: TaffyStyle): NodeHandle;
  destroyViewport(id: number): NodeHandle[];
  viewportRoot(id: number): NodeHandle;
  setViewportRoot(id: number, root: NodeHandle): NodeHandle[];
  setViewportSize(id: number, size: Size, dpr: number): void;
  setViewportRoundPixels(id: number, round: boolean): void;
  viewportStats(id: number): ViewportStats;

  createNode(viewport: number, style?: TaffyStyle, visual?: VisualSpec): NodeHandle;
  appendChild(parent: NodeHandle, child: NodeHandle): void;
  insertChild(parent: NodeHandle, index: number, child: NodeHandle): void;
  insertBefore(parent: NodeHandle, child: NodeHandle, anchor: NodeHandle | null): void;
  detachNode(node: NodeHandle): void;
  removeNode(node: NodeHandle): NodeHandle[];
  parent(node: NodeHandle): NodeHandle | null;
  children(node: NodeHandle): NodeHandle[];
  containsNode(node: NodeHandle): boolean;
  nodeViewport(node: NodeHandle): number;
  moveSubtreeToViewport(node: NodeHandle, viewport: number): void;
  nodeKey(node: NodeHandle): string;
  sameNode(a: NodeHandle, b: NodeHandle): boolean;

  setStyle(node: NodeHandle, style: TaffyStyle): void;
  setVisual(node: NodeHandle, visual: VisualSpec): void;
  layout(node: NodeHandle): LayoutRect;
  invalidateNodeLayout(node: NodeHandle): void;
  invalidateNodeVisual(node: NodeHandle, boundsChanged: boolean): void;

  createSlot<K extends SlotKindValue>(kind: K, value: SlotTypes[K]): SlotHandle<K>;
  getSlot<K extends SlotKindValue>(slot: SlotHandle<K>): SlotTypes[K];
  setSlot<K extends SlotKindValue>(slot: SlotHandle<K>, value: SlotTypes[K]): boolean;
  destroySlot<K extends SlotKindValue>(slot: SlotHandle<K>): void;
  slotCount(): number;
  resourceStats(): EngineResourceStats;

  withSpatial<T>(viewport: number, cb: (snapshot: SpatialSnapshot) => T): T;
}

export interface LimCoreTaffy {
  Display: {
    readonly Block: 0;
    readonly FlowRoot: 1;
    readonly Flex: 2;
    readonly Grid: 3;
    readonly None: 4;
  };
  Position: {
    readonly Static: 0;
    readonly Relative: 1;
    readonly Absolute: 2;
    readonly Fixed: 3;
    readonly Sticky: 4;
  };
  BoxSizing: { readonly BorderBox: 0; readonly ContentBox: 1 };
  Direction: { readonly Ltr: 0; readonly Rtl: 1 };
  Overflow: { readonly Visible: 0; readonly Clip: 1; readonly Hidden: 2; readonly Scroll: 3 };
  FlexDirection: {
    readonly Row: 0;
    readonly Column: 1;
    readonly RowReverse: 2;
    readonly ColumnReverse: 3;
  };
  FlexWrap: {
    readonly NoWrap: 0;
    readonly Wrap: 1;
    readonly WrapReverse: 2;
    readonly Balance: 3;
    readonly BalanceReverse: 4;
  };
  AlignItems: {
    readonly Normal: 0;
    readonly Start: 1;
    readonly End: 2;
    readonly FlexStart: 3;
    readonly FlexEnd: 4;
    readonly SelfStart: 5;
    readonly SelfEnd: 6;
    readonly Center: 7;
    readonly Baseline: 8;
    readonly Stretch: 9;
  };
  AlignContent: {
    readonly Normal: 0;
    readonly Start: 1;
    readonly End: 2;
    readonly FlexStart: 3;
    readonly FlexEnd: 4;
    readonly Center: 5;
    readonly Stretch: 6;
    readonly SpaceBetween: 7;
    readonly SpaceEvenly: 8;
    readonly SpaceAround: 9;
  };
  JustifyContent: {
    readonly Normal: 0;
    readonly Start: 1;
    readonly End: 2;
    readonly FlexStart: 3;
    readonly FlexEnd: 4;
    readonly Center: 5;
    readonly Stretch: 6;
    readonly SpaceBetween: 7;
    readonly SpaceEvenly: 8;
    readonly SpaceAround: 9;
  };
  GridAutoFlow: {
    readonly Row: 0;
    readonly Column: 1;
    readonly RowDense: 2;
    readonly ColumnDense: 3;
  };
  Dimension: {
    length(v: number): Dim;
    percent(v: number): Dim;
    auto(): Dim;
    readonly ZERO: Dim;
    readonly AUTO: Dim;
  };
  LengthPercentage: {
    length(v: number): LP;
    percent(v: number): LP;
    readonly ZERO: LP;
  };
  LengthPercentageAuto: {
    length(v: number): LPA;
    percent(v: number): LPA;
    auto(): LPA;
    readonly ZERO: LPA;
    readonly AUTO: LPA;
  };
  TrackSizing: {
    readonly AutoFill: -1;
    readonly AutoFit: -2;
    length(v: number): Track;
    percent(v: number): Track;
    fr(v: number): Track;
    auto(): Track;
    minContent(): Track;
    maxContent(): Track;
    fitContentLength(v: number): Track;
    fitContentPercent(v: number): Track;
    minmax(min: Track, max: Track): Track;
    repeat(count: number, tracks: readonly Track[]): Track;
  };
  GridPlacement: {
    auto(): GridPlacement;
    line(v: number): GridPlacement;
    span(v: number): GridPlacement;
  };
  Style: {
    default(): TaffyStyleFull;
  };
}

export interface LimCoreSkia {
  Color4f(r: number, g: number, b: number, a: number): Color4fObject;
  Matrix: {
    identity(): Matrix3;
    translate(dx: number, dy: number): Matrix3;
    scale(sx: number, sy: number): Matrix3;
    rotate(degrees: number, px?: number, py?: number): Matrix3;
  };
  compileRuntimeShader(sksl: string): RuntimeEffectHandle;
  compileRuntimeBlender(sksl: string): RuntimeEffectHandle;
  destroyRuntimeEffect(handle: RuntimeEffectHandle): void;
  bindShaderPaint(spec: ShaderPaintBindingSpec): ReactivePaintHandle;
  bindBackdropFilter(spec: BackdropFilterBindingSpec): ReactiveImageFilterHandle;
  destroyReactive(
    handle: ReactivePaintHandle | ReactiveImageFilterHandle | ReactivePictureHandle,
  ): void;
  recordPicture(commands: readonly NativePictureCmd[], cullRect?: RectInput): PictureHandle;
  destroyPicture(handle: AnyPictureHandle): void;
}

export interface LimCoreGlobal {
  engine: LimCoreEngine;
  taffy: LimCoreTaffy;
  skia: LimCoreSkia;
}
