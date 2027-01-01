/**
 * Shared LIM Widget Host Contracts & Pure `VisualSpec`/Geometry Helpers.
 *
 * Bridges directly to the independent Rust plugin adapters installed at the app entrypoint:
 * - `__lim_text` (`lim-text-rquickjs`)
 * - `__lim_text_input` (`lim-text-input-rquickjs`)
 * - `__lim_a11y` (`lim-a11y-rquickjs`)
 * - `__lim_host_io` (`lim-host-rquickjs`, `lim-app-interaction-rquickjs`,
 *   `lim-clipboard-rquickjs`, `lim-haptics-rquickjs`)
 *
 * Zero DOM/HTML shims. Zero app-specific couplings.
 */

import {
  BoundsPolicyKind,
  DrawOpKind,
  NodeShapeKind,
  SamplingPreset,
  TileMode,
  taffy,
} from '@lim/ui-core';
import type {
  AnyPictureHandle,
  BackdropDrawOp,
  BackdropFilterBindingSpec,
  BoundsPolicy,
  Color4f,
  CropSpec,
  DrawOp,
  FilterNodeSpec,
  ImageDrawOp,
  Matrix3,
  NativePictureCmd,
  NodeHandle,
  NodeShape,
  PaintInput,
  PaintSpec,
  PathCommand,
  PictureDrawOp,
  ReactiveImageFilterHandle,
  ReactivePictureHandle,
  RectTuple,
  SamplingOptions,
  ShaderPaintBindingSpec,
  ShapeDrawOp,
  SlotHandle,
  SlotKind,
  TaffyStyle,
  TileModeValue,
  UniformBinding,
  VisualSpec,
} from '@lim/ui-core';

export type {
  AnyPictureHandle,
  BackdropFilterBindingSpec,
  CropSpec,
  FilterNodeSpec,
  NativePictureCmd,
  PathCommand,
  RectTuple,
  ShaderPaintBindingSpec,
};

export type RuntimeCropSpec = CropSpec;
export type RuntimeFilterNodeSpec = FilterNodeSpec;
export type RuntimePathCmd = PathCommand;
export type RuntimePictureCmd = NativePictureCmd;
export type RuntimeShapeDrawOp = ShapeDrawOp;
export type RuntimeImageDrawOp = ImageDrawOp;
export type RuntimePictureDrawOp = PictureDrawOp;
export type RuntimeBackdropDrawOp = BackdropDrawOp;
export type RuntimeUniformValue = UniformBinding;
export type RuntimePaintSpec = PaintSpec;
export type RuntimeNodeShape = NodeShape;

// ---------------------------------------------------------------------------
// 1. Pure `lim-rquickjs` Geometry, Layout & DrawOp Helpers
// ---------------------------------------------------------------------------

export function rectXYWH(x: number, y: number, w: number, h: number): RectTuple {
  return [x, y, x + w, y + h];
}

export function rectWH(w: number, h: number): RectTuple {
  return [0, 0, w, h];
}

export function envelopeBounds(rect: RectTuple): {
  kind: BoundsPolicyKind.Envelope;
  rect: RectTuple;
} {
  return { kind: BoundsPolicyKind.Envelope, rect };
}

export function autoBounds(): { kind: BoundsPolicyKind.Auto } {
  return { kind: BoundsPolicyKind.Auto };
}

export function rrectShape(
  w: number,
  h: number,
  r: number,
): { kind: NodeShapeKind.RRect; rect: RectTuple; rx: number; ry: number } {
  return { kind: NodeShapeKind.RRect, rect: [0, 0, w, h], rx: r, ry: r };
}

export function rectShape(
  x: number,
  y: number,
  w: number,
  h: number,
): { kind: NodeShapeKind.Rect; rect: RectTuple } {
  return { kind: NodeShapeKind.Rect, rect: [x, y, x + w, y + h] };
}

export function shapeOp(
  paint: PaintInput,
  opts?: {
    readonly geometry?: NodeShape | null | undefined;
    readonly bounds?: BoundsPolicy | undefined;
  },
): RuntimeShapeDrawOp {
  return {
    op: DrawOpKind.Shape,
    paint,
    ...(opts?.geometry !== undefined ? { geometry: opts.geometry } : {}),
    ...(opts?.bounds !== undefined ? { bounds: opts.bounds } : {}),
  };
}

export function imageOp(
  source: SlotHandle<SlotKind.Image>,
  opts?: {
    readonly dst?: RectTuple | null | undefined;
    readonly sampling?: SamplingOptions | undefined;
    readonly paint?: PaintInput | null | undefined;
    readonly bounds?: BoundsPolicy | undefined;
  },
): RuntimeImageDrawOp {
  return {
    op: DrawOpKind.Image,
    source,
    sampling: opts?.sampling ?? SamplingPreset.Linear,
    ...(opts?.dst !== undefined ? { dst: opts.dst } : {}),
    ...(opts?.paint !== undefined ? { paint: opts.paint } : {}),
    ...(opts?.bounds !== undefined ? { bounds: opts.bounds } : {}),
  };
}

export function pictureOp(
  handle: AnyPictureHandle,
  opts?: {
    readonly matrix?: Matrix3 | SlotHandle<SlotKind.Matrix> | null | undefined;
    readonly paint?: PaintInput | null | undefined;
    readonly bounds?: BoundsPolicy | undefined;
  },
): PictureDrawOp {
  return {
    op: DrawOpKind.Picture,
    handle,
    ...(opts?.matrix !== undefined ? { matrix: opts.matrix } : {}),
    ...(opts?.paint !== undefined ? { paint: opts.paint } : {}),
    ...(opts?.bounds !== undefined ? { bounds: opts.bounds } : {}),
  };
}

export function backdropOp(
  filter: ReactiveImageFilterHandle,
  bounds: { kind: BoundsPolicyKind.Envelope; rect: RectTuple },
  tileMode: TileModeValue = TileMode.Clamp,
): RuntimeBackdropDrawOp {
  return {
    op: DrawOpKind.Backdrop,
    filter,
    tileMode,
    bounds,
  };
}

export function makeVisual(spec: {
  readonly shape?: NodeShape | undefined;
  readonly clip?: VisualSpec['clip'] | undefined;
  readonly hit?: VisualSpec['hit'] | undefined;
  readonly transform?: Matrix3 | SlotHandle<SlotKind.Matrix> | undefined;
  readonly transformBounds?: BoundsPolicy | undefined;
  readonly scroll?: SlotHandle<SlotKind.Vec2> | null | undefined;
  readonly layer?:
    | {
        readonly opacity?: number | SlotHandle<SlotKind.Scalar> | undefined;
        readonly bounds?: BoundsPolicy | undefined;
      }
    | null
    | undefined;
  readonly zIndex?: number | undefined;
  readonly portal?: VisualSpec['portal'] | undefined;
  readonly underlay?: readonly DrawOp[] | undefined;
  readonly content?: readonly DrawOp[] | undefined;
  readonly overlay?: readonly DrawOp[] | undefined;
}): VisualSpec {
  const out: {
    shape?: NodeShape;
    clip?: NonNullable<VisualSpec['clip']>;
    hit?: NonNullable<VisualSpec['hit']>;
    transform?: Matrix3 | SlotHandle<SlotKind.Matrix>;
    transformBounds?: BoundsPolicy;
    scroll?: SlotHandle<SlotKind.Vec2> | null;
    layer?: NonNullable<VisualSpec['layer']> | null;
    zIndex?: number;
    portal?: NonNullable<VisualSpec['portal']> | null;
    underlay?: readonly DrawOp[];
    content?: readonly DrawOp[];
    overlay?: readonly DrawOp[];
  } = {};
  if (spec.shape !== undefined) out.shape = spec.shape;
  if (spec.clip !== undefined) out.clip = spec.clip;
  if (spec.hit !== undefined) out.hit = spec.hit;
  if (spec.transform !== undefined) out.transform = spec.transform;
  if (spec.transformBounds !== undefined) out.transformBounds = spec.transformBounds;
  if (spec.scroll !== undefined) out.scroll = spec.scroll;
  if (spec.layer === null) {
    out.layer = null;
  } else if (spec.layer !== undefined) {
    const layerOut: { opacity?: number | SlotHandle<SlotKind.Scalar>; bounds?: BoundsPolicy } = {};
    if (spec.layer.opacity !== undefined) layerOut.opacity = spec.layer.opacity;
    if (spec.layer.bounds !== undefined) layerOut.bounds = spec.layer.bounds;
    out.layer = layerOut;
  }
  if (spec.zIndex !== undefined) out.zIndex = spec.zIndex;
  if (spec.portal !== undefined) out.portal = spec.portal;
  if (spec.underlay !== undefined) out.underlay = spec.underlay;
  if (spec.content !== undefined) out.content = spec.content;
  if (spec.overlay !== undefined) out.overlay = spec.overlay;
  return out;
}

export function widgetAbsFill(): TaffyStyle {
  const t = taffy();
  const st = t.Style.default();
  st.position = t.Position.Absolute;
  st.inset.left = t.LengthPercentageAuto.length(0);
  st.inset.top = t.LengthPercentageAuto.length(0);
  st.inset.right = t.LengthPercentageAuto.length(0);
  st.inset.bottom = t.LengthPercentageAuto.length(0);
  return st;
}

export function widgetAbsBox(left: number, top: number, width: number, height: number): TaffyStyle {
  const t = taffy();
  const st = t.Style.default();
  st.position = t.Position.Absolute;
  st.inset.left = t.LengthPercentageAuto.length(left);
  st.inset.top = t.LengthPercentageAuto.length(top);
  st.size.width = t.Dimension.length(width);
  st.size.height = t.Dimension.length(height);
  return st;
}

export function widgetFixedBox(width: number, height: number): TaffyStyle {
  const t = taffy();
  const st = t.Style.default();
  st.flexShrink = 0;
  st.size.width = t.Dimension.length(width);
  st.size.height = t.Dimension.length(height);
  return st;
}

// ---------------------------------------------------------------------------
// 2. Text, TextInput, Host I/O & A11y Adapter Globals
// ---------------------------------------------------------------------------

export enum TextAlign {
  Left = 'left',
  Center = 'center',
  Right = 'right',
  Justify = 'justify',
}

export type ParagraphAlign = Exclude<TextAlign, TextAlign.Justify>;

export type ParagraphRunSpec =
  | {
      readonly kind: 'text';
      readonly text: string;
      readonly color?: Color4f | undefined;
      readonly weight?: number | undefined;
      readonly fontSize?: number | undefined;
      readonly fontFamily?: string | undefined;
      readonly underline?: boolean | undefined;
    }
  | {
      readonly kind: 'placeholder';
      readonly width: number;
      readonly height: number;
      readonly baselineOffset?: number | undefined;
    };

export interface ParagraphSpec {
  text: string;
  runs?: readonly ParagraphRunSpec[] | undefined;
  fontSize: number;
  color: Color4f;
  fontFamily?: string | undefined;
  weight?: number | undefined;
  lineHeight?: number | undefined;
  letterSpacing?: number | undefined;
  maxLines?: number | undefined;
  /**
   * Native SkParagraph overflow ellipsis string (`ParagraphStyle::set_ellipsis`), e.g. `'\u2026'`
   * or `'...'`. Takes effect when `maxLines` constrains the paragraph.
   */
  ellipsis?: string | undefined;
  align?: ParagraphAlign | undefined;
  maxWidth?: number | undefined;
  singleLine?: boolean | undefined;
}

export interface TextMetrics {
  readonly width: number;
  readonly height: number;
  readonly maxIntrinsicWidth: number;
  readonly minIntrinsicWidth: number;
  readonly alphabeticBaseline: number;
  readonly lineCount: number;
  readonly didExceedMaxLines?: boolean | undefined;
}

export interface BoundParagraphResult {
  id: number;
  picture: ReactivePictureHandle;
  width: number;
  height: number;
}

export interface UpdatedParagraphResult {
  picture: ReactivePictureHandle;
  width: number;
  height: number;
}

export enum TextAffinity {
  Upstream = 'upstream',
  Downstream = 'downstream',
}

export interface TextPosition {
  readonly offset: number;
  readonly affinity: TextAffinity;
}

export interface LimTextGlobal {
  registerFontData?(bytes: Uint8Array): void;
  bindParagraph(
    node: NodeHandle,
    spec: ParagraphSpec,
    revisionSlot?: SlotHandle<SlotKind.Scalar>,
  ): BoundParagraphResult;
  updateParagraph(
    id: number,
    node: NodeHandle,
    spec: ParagraphSpec,
    revisionSlot?: SlotHandle<SlotKind.Scalar>,
  ): UpdatedParagraphResult;
  destroyParagraph(id: number, node?: NodeHandle): void;
  hitTestPosition?(id: number, x: number, y: number): TextPosition;
  hitTest?(id: number, x: number, y: number): number;
  selectionRects?(id: number, startUtf16: number, endUtf16: number): readonly RectTuple[];
  selectionEndpoints?(
    id: number,
    startUtf16: number,
    endUtf16: number,
  ): readonly [RectTuple, RectTuple] | null;
  caretRect?(
    id: number,
    offsetUtf16: number,
    affinity?: TextAffinity,
  ): readonly [number, number, number, number];
  wordBoundary?(id: number, offsetUtf16: number): readonly [number, number];
  measureWidth?(id: number): number;
  measureMetrics?(id: number): TextMetrics;
  lineCount?(id: number): number;
  didExceedMaxLines?(id: number): boolean;
  placeholderRects?(id: number): readonly RectTuple[];
}

export enum TextInputDevice {
  Mouse = 'mouse',
  Touch = 'touch',
  Stylus = 'stylus',
}

export enum TextInputHandleKind {
  Caret = 'caret',
  Start = 'start',
  End = 'end',
}

export enum TextInputHandleVisibility {
  None = 'none',
  CaretOnly = 'caretOnly',
  Range = 'range',
}

export interface TextInputConfigSpec {
  multiline?: boolean | undefined;
  readOnly?: boolean | undefined;
  obscure?: boolean | undefined;
  maxUtf16Len?: number | undefined;
  maxUndoSteps?: number | undefined;
}

export interface TextEditingValueSnapshot {
  readonly text: string;
  readonly selectionBase: number;
  readonly selectionExtent: number;
  readonly affinity: TextAffinity;
  readonly composingStart: number | null;
  readonly composingEnd: number | null;
  readonly scrollX: number;
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  readonly revision: number;
}

export interface TextEditEffects {
  readonly textChanged: boolean;
  readonly selectionChanged: boolean;
  readonly composingChanged: boolean;
  readonly syncToIme: boolean;
  readonly clipboardWrite: string | null;
  readonly requestPaste: boolean;
}

export interface TextInputScrollResult {
  readonly changed: boolean;
  readonly scrollX: number;
}

export interface LimTextInputGlobal {
  create(config?: TextInputConfigSpec): number;
  destroy(id: number): boolean;
  value(id: number): TextEditingValueSnapshot;
  setText(id: number, text: string): TextEditEffects;
  setValue(
    id: number,
    text: string,
    base: number,
    extent: number,
    affinity?: TextAffinity,
    compStart?: number | null,
    compEnd?: number | null,
  ): TextEditEffects;
  applyImeValue(
    id: number,
    text: string,
    base: number,
    extent: number,
    affinity?: TextAffinity,
    compStart?: number | null,
    compEnd?: number | null,
  ): TextEditEffects;
  applyAction(id: number, actionName: string, payload?: unknown): TextEditEffects;
  selectPosition(
    id: number,
    offset: number,
    affinity?: TextAffinity,
    extend?: boolean,
  ): TextEditEffects;
  selectWord(id: number, start: number, end: number): TextEditEffects;
  beginSelectionDrag(id: number, offset: number, affinity?: TextAffinity): TextEditEffects;
  beginWordSelectionDrag(id: number, start: number, end: number): TextEditEffects;
  updateSelectionDrag(
    id: number,
    offset: number,
    affinity?: TextAffinity,
    wordStart?: number | null,
    wordEnd?: number | null,
  ): TextEditEffects;
  endSelectionDrag(id: number): TextEditEffects;
  beginHandleDrag(id: number, handle: TextInputHandleKind): TextEditEffects;
  updateHandleDrag(id: number, offset: number, affinity?: TextAffinity): TextEditEffects;
  endHandleDrag(id: number): TextEditEffects;
  clampViewportScroll(
    id: number,
    viewportW: number,
    contentW: number,
    caretX: number,
    caretW: number,
  ): TextInputScrollResult;
  panViewportScroll(
    id: number,
    deltaX: number,
    viewportW: number,
    contentW: number,
  ): TextInputScrollResult;
  autoScrollVelocity(localX: number, viewportW: number): number;
  stepAutoScroll(
    id: number,
    dtSecs: number,
    velocity: number,
    viewportW: number,
    contentW: number,
  ): TextInputScrollResult;
}

export enum ImeActionKind {
  Done = 'done',
  Go = 'go',
  Search = 'search',
  Send = 'send',
  Next = 'next',
  Newline = 'newline',
}

export enum HapticStyle {
  Selection = 'selection',
  Light = 'light',
  Medium = 'medium',
  Heavy = 'heavy',
}

export enum HostCursorKind {
  Default = 'default',
  IBeam = 'ibeam',
  Pointer = 'pointer',
}

export interface ImeOpenConfig {
  readonly action?: ImeActionKind | undefined;
  readonly multiline?: boolean | undefined;
  readonly obscure?: boolean | undefined;
}

export interface TextMenuRequestSpec {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly selectedText: string;
  readonly editable: boolean;
  readonly canCut: boolean;
  readonly canCopy: boolean;
  readonly canPaste: boolean;
  readonly canSelectAll: boolean;
  readonly canShare?: boolean | undefined;
  readonly canProcessText?: boolean | undefined;
}

export interface LimHostIoGlobal {
  readClipboard?(): string | null;
  writeClipboard?(text: string): boolean;
  hapticImpact?(style: HapticStyle): boolean | void;
  openIme?(
    text: string,
    base: number,
    extent: number,
    compStart: number | null,
    compEnd: number | null,
    config?: ImeOpenConfig,
  ): number;
  syncIme?(
    text: string,
    base: number,
    extent: number,
    compStart: number | null,
    compEnd: number | null,
  ): void;
  closeIme?(): void;
  setImeCaretRect?(
    x: number,
    y: number,
    w: number,
    h: number,
    transform4x4?: readonly number[],
  ): void;
  registerTextSelectionTarget?(node: NodeHandle, editable: boolean): void;
  unregisterTextSelectionTarget?(node: NodeHandle): void;
  registerDragTarget?(node: NodeHandle): void;
  unregisterDragTarget?(node: NodeHandle): void;
  setNodeDragAxis?(node: NodeHandle, axis: 'any' | 'horizontal' | 'vertical'): void;
  setNodeCapabilities?(node: NodeHandle, bits: number): void;
  clearNodeCapabilities?(node: NodeHandle): void;
  setPointerObservation?(maskBits: number): void;
  setPointerSlot?(slot: SlotHandle<SlotKind.Vec4> | null): void;
  setFocusRingSlot?(slot: SlotHandle<SlotKind.Vec4> | null): void;
  registerLocalPointerSlot?(node: NodeHandle, slot: SlotHandle<SlotKind.Vec4>): void;
  unregisterLocalPointerSlot?(node: NodeHandle): void;
  setAutoScrollVelocity?(node: NodeHandle, velocityPxPerSec: number): void;
  setCursor?(kind: HostCursorKind): void;
  showTextMenu?(spec: TextMenuRequestSpec): number;
  updateTextMenuAnchor?(token: number, x: number, y: number, width: number, height: number): void;
  hideTextMenu?(token?: number): void;
}

export enum A11yRole {
  Button = 'button',
  Tab = 'tab',
  Switch = 'switch',
  Label = 'label',
  Heading = 'heading',
  Paragraph = 'paragraph',
  Navigation = 'navigation',
  TabList = 'tabList',
  Dialog = 'dialog',
  Region = 'region',
  Slider = 'slider',
  ScrollView = 'scrollView',
  TextInput = 'textInput',
  SearchInput = 'searchInput',
  Image = 'image',
}

export enum A11yAction {
  Click = 'click',
  Focus = 'focus',
  Blur = 'blur',
  Increment = 'increment',
  Decrement = 'decrement',
  SetValue = 'setValue',
  SetTextSelection = 'setTextSelection',
  ScrollUp = 'scrollUp',
  ScrollDown = 'scrollDown',
  ScrollLeft = 'scrollLeft',
  ScrollRight = 'scrollRight',
}

export enum A11yLive {
  Off = 'off',
  Polite = 'polite',
  Assertive = 'assertive',
}

export enum A11yToggled {
  False = 'false',
  True = 'true',
  Mixed = 'mixed',
}

export interface LimA11yTextRunSpec {
  readonly text: string;
  readonly bounds?: readonly [number, number, number, number] | undefined;
  readonly characterPositions?: readonly number[] | undefined;
  readonly characterWidths?: readonly number[] | undefined;
}

export interface LimA11yTextSelectionSpec {
  readonly anchorRun: number;
  readonly anchorOffset: number;
  readonly focusRun: number;
  readonly focusOffset: number;
}

export interface LimA11yNodeSpec {
  readonly role: A11yRole;
  readonly label?: string | undefined;
  readonly value?: string | undefined;
  readonly description?: string | undefined;
  readonly placeholder?: string | undefined;
  readonly roleDescription?: string | undefined;
  readonly toggled?: boolean | A11yToggled | undefined;
  readonly selected?: boolean | undefined;
  readonly expanded?: boolean | undefined;
  readonly disabled?: boolean | undefined;
  readonly readOnly?: boolean | undefined;
  readonly hidden?: boolean | undefined;
  readonly modal?: boolean | undefined;
  readonly clipsChildren?: boolean | undefined;
  readonly mergeDescendants?: boolean | undefined;
  readonly level?: number | undefined;
  readonly live?: A11yLive | undefined;
  readonly numericValue?: number | undefined;
  readonly minNumericValue?: number | undefined;
  readonly maxNumericValue?: number | undefined;
  readonly numericValueStep?: number | undefined;
  readonly scrollX?: number | undefined;
  readonly scrollXMin?: number | undefined;
  readonly scrollXMax?: number | undefined;
  readonly scrollY?: number | undefined;
  readonly scrollYMin?: number | undefined;
  readonly scrollYMax?: number | undefined;
  readonly actions?: readonly A11yAction[] | undefined;
  readonly textRuns?: readonly LimA11yTextRunSpec[] | undefined;
  readonly textSelection?: LimA11yTextSelectionSpec | undefined;
}

export type LimA11yActionHandler = (
  node: NodeHandle | null,
  action: string,
  payload: unknown,
) => boolean;

export interface LimA11yFocusMoveResult {
  readonly node: NodeHandle;
  readonly rect: readonly [number, number, number, number];
}

export interface LimA11yScrollIntoViewPlan {
  readonly scrollNode: NodeHandle;
  readonly dx: number;
  readonly dy: number;
}

export enum LimA11yFocusDirection {
  Next = 'next',
  Forward = 'forward',
  Prev = 'prev',
  Previous = 'previous',
  Backward = 'backward',
}

export interface LimA11yGlobal {
  setNode(node: NodeHandle, spec: LimA11yNodeSpec): void;
  removeNode(node: NodeHandle): void;
  setScrollBounds?(node: NodeHandle, maxX: number, maxY: number): void;
  setFocus(node: NodeHandle | null): void;
  moveFocus?(direction?: LimA11yFocusDirection): LimA11yFocusMoveResult | null;
  focusedRect?(): readonly [number, number, number, number] | null;
  scrollIntoViewDelta?(node: NodeHandle, padding?: number): LimA11yScrollIntoViewPlan | null;
  setTitle(title: string): void;
  announce(message: string, polite?: boolean): void;
  isActive(): boolean;
  nodeCount(): number;
  setActionHandler(handler: LimA11yActionHandler | null): void;
}

interface WidgetGlobalScope {
  __lim_text?: LimTextGlobal | undefined;
  __lim_text_input?: LimTextInputGlobal | undefined;
  __lim_host_io?: LimHostIoGlobal | undefined;
  __lim_a11y?: LimA11yGlobal | undefined;
}

const g = globalThis as unknown as WidgetGlobalScope;

export function hostText(): LimTextGlobal | null {
  return g.__lim_text ?? null;
}

export function hostTextInput(): LimTextInputGlobal | null {
  return g.__lim_text_input ?? null;
}

export function hostIo(): LimHostIoGlobal | null {
  return g.__lim_host_io ?? null;
}

export function hostA11y(): LimA11yGlobal | null {
  return g.__lim_a11y ?? null;
}
