/**
 * Reusable Selection Overlay Chrome (`@lim/signals-widgets`).
 *
 * Flutter-aligned separation of concerns — reusable for BOTH single-line `LimTextInput` and
 * multi-line read-only `LimSelectableText`:
 * - Owns selection handles and the Mobile Drag Magnifier inside a configurable `LimPortal`.
 * - Seamless 14dp teardrop handles (`caretOnly` OR `range` Start/End) inside 36×36dp hit targets
 *   with spatial crossover drag via `useInteractive`.
 * - 96×34dp Mobile Drag Magnifier (Loupe Pill) anchored above/below active finger.
 */

import {
  ClipScope,
  HitMode,
  NodeShapeKind,
  PaintStyle,
  PathCmdOp,
  PictureCmdOp,
  StrokeJoin,
  engine,
  taffy,
} from '@lim/ui-core';
import type { Color4f, NodeHandle, NodeShape, TaffyStyle } from '@lim/ui-core';
import {
  Fragment,
  LimNode,
  LimPortal,
  Show,
  computed,
  createPictureGroup,
  fixed,
  readProp,
  readPropOr,
} from '@lim/signals-runtime';
import type {
  Accessor,
  LimChild,
  NodeAttachment,
  PictureGroupSpec,
  Prop,
  Scope,
} from '@lim/signals-runtime';
import { LimColorScheme, resolveWidgetPalette, useLimWidgetsContext } from './context';
import type { LimWidgetPalette } from './context';
import {
  TextInputHandleKind,
  TextInputHandleVisibility,
  envelopeBounds,
  makeVisual,
  pictureOp,
  rrectShape,
  shapeOp,
  widgetAbsBox,
  widgetAbsFill,
  widgetFixedBox,
} from './host';
import type { RuntimePathCmd, RuntimePictureCmd } from './host';
import { DragPhase } from './interactionRegistry';
import { LimText } from './LimText';
import { useInteractive } from './useInteractive';

function extractSpatialPoint(pt: unknown): { x: number; y: number } | null {
  if (
    Array.isArray(pt) &&
    typeof pt[0] === 'number' &&
    typeof pt[1] === 'number' &&
    Number.isFinite(pt[0]) &&
    Number.isFinite(pt[1])
  ) {
    return { x: pt[0], y: pt[1] };
  }
  if (
    pt !== null &&
    typeof pt === 'object' &&
    typeof (pt as { x?: unknown }).x === 'number' &&
    typeof (pt as { y?: unknown }).y === 'number'
  ) {
    const x = (pt as { x: number }).x;
    const y = (pt as { y: number }).y;
    if (Number.isFinite(x) && Number.isFinite(y)) {
      return { x, y };
    }
  }
  return null;
}

/**
 * Maps a point from `anchorNode`'s local coordinate space to viewport logical screen coordinates
 * via live `SpatialSnapshot::mapPoint`.
 */
export function mapNodeLocalPointToScreen(
  anchorNode: NodeHandle | null,
  viewportId: number,
  localX: number,
  localY: number,
  fallbackOriginX = 0,
  fallbackOriginY = 0,
): { x: number; y: number } {
  if (anchorNode) {
    try {
      const eng = engine();
      if (eng.containsNode(anchorNode) && typeof eng.withSpatial === 'function') {
        const mapped = eng.withSpatial(viewportId, (s) => {
          if (typeof s.mapPoint !== 'function') return null;
          return s.mapPoint(anchorNode, null, { x: localX, y: localY });
        });
        const pt = extractSpatialPoint(mapped);
        if (pt) return pt;
      }
    } catch {
      // Fall back gracefully in headless mock tests lacking a spatial layout snapshot.
    }
  }
  return {
    x: fallbackOriginX + localX,
    y: fallbackOriginY + localY,
  };
}

export interface SelectionAnchorPoint {
  readonly x: number;
  readonly y: number;
  readonly height: number;
}

export interface HandleDragMovePayload {
  readonly kind: TextInputHandleKind;
  readonly localX: number;
  readonly localY: number;
  readonly worldX: number;
  readonly worldY: number;
}

export interface LimSelectionOverlayProps {
  readonly anchorNode: Accessor<NodeHandle | null>;
  readonly fallbackOriginX?: Prop<number | undefined> | undefined;
  readonly fallbackOriginY?: Prop<number | undefined> | undefined;
  readonly caretAnchor: Accessor<SelectionAnchorPoint>;
  readonly startAnchor: Accessor<SelectionAnchorPoint>;
  readonly endAnchor: Accessor<SelectionAnchorPoint>;
  readonly handles: Accessor<TextInputHandleVisibility>;
  readonly magnifierVisible: Accessor<boolean>;
  readonly magnifierLocalX: Accessor<number>;
  readonly magnifierLocalY: Accessor<number>;
  readonly magnifierText: Accessor<string>;
  readonly magnifierOffset: Accessor<number>;
  readonly fontSize: Prop<number>;
  readonly fontFamily?: Prop<string | undefined> | undefined;
  readonly colorScheme?: Accessor<LimColorScheme> | undefined;
  readonly palette?: Accessor<LimWidgetPalette> | undefined;
  readonly zIndex?: Prop<number | undefined> | undefined;
  readonly revision: Accessor<number>;
  readonly onHandleDragStart?: ((kind: TextInputHandleKind) => void) | undefined;
  readonly onHandleDragMove?: ((payload: HandleDragMovePayload) => void) | undefined;
  readonly onHandleDragEnd?: ((kind: TextInputHandleKind) => void) | undefined;
  readonly onHandleDragCancel?: ((kind: TextInputHandleKind) => void) | undefined;
}

const MAG_W = 96;
const MAG_H = 34;
const MAG_R = 17;
const MAG_OFFSET_ABOVE_DP = 56;
const MAG_OFFSET_BELOW_DP = 44;
const MAG_SIDE_W = 44;

function isHighSurrogate(code: number): boolean {
  return code >= 0xd800 && code <= 0xdbff;
}

function isLowSurrogate(code: number): boolean {
  return code >= 0xdc00 && code <= 0xdfff;
}

function buildTeardropCmds(
  kind: TextInputHandleKind,
  accent: Color4f,
  rim: Color4f,
): readonly RuntimePictureCmd[] {
  const r = 7;
  let cx = 18;
  let cy = 14;
  let tipX = 18;
  const tipY = 2;
  let pathCmds: RuntimePathCmd[];

  if (kind === TextInputHandleKind.Caret) {
    cx = 18;
    cy = 14;
    tipX = 18;
    pathCmds = [
      { op: PathCmdOp.MoveTo, x: tipX, y: tipY },
      { op: PathCmdOp.LineTo, x: cx + 5.8, y: cy - 3.5 },
      { op: PathCmdOp.LineTo, x: cx - 5.8, y: cy - 3.5 },
      { op: PathCmdOp.Close },
    ];
  } else if (kind === TextInputHandleKind.Start) {
    cx = 16.5;
    cy = 13.5;
    tipX = 24;
    pathCmds = [
      { op: PathCmdOp.MoveTo, x: tipX, y: tipY },
      { op: PathCmdOp.LineTo, x: cx + 6.4, y: cy - 2.2 },
      { op: PathCmdOp.LineTo, x: cx - 2.8, y: cy - 6.2 },
      { op: PathCmdOp.Close },
    ];
  } else {
    cx = 19.5;
    cy = 13.5;
    tipX = 12;
    pathCmds = [
      { op: PathCmdOp.MoveTo, x: tipX, y: tipY },
      { op: PathCmdOp.LineTo, x: cx + 2.8, y: cy - 6.2 },
      { op: PathCmdOp.LineTo, x: cx - 6.4, y: cy - 2.2 },
      { op: PathCmdOp.Close },
    ];
  }

  return [
    {
      op: PictureCmdOp.DrawPath,
      path: { commands: pathCmds },
      paint: {
        color: rim,
        style: PaintStyle.Stroke,
        strokeWidth: 1.4,
        strokeJoin: StrokeJoin.Round,
        antiAlias: true,
      },
    },
    {
      op: PictureCmdOp.DrawCircle,
      cx,
      cy,
      radius: r + 0.6,
      paint: { color: rim, style: PaintStyle.Fill, antiAlias: true },
    },
    {
      op: PictureCmdOp.DrawPath,
      path: { commands: pathCmds },
      paint: { color: accent, style: PaintStyle.Fill, antiAlias: true },
    },
    {
      op: PictureCmdOp.DrawCircle,
      cx,
      cy,
      radius: r,
      paint: { color: accent, style: PaintStyle.Fill, antiAlias: true },
    },
  ];
}

function magnifierSideStyle(alignRight: boolean): TaffyStyle {
  const t = taffy();
  const st = t.Style.default();
  st.display = t.Display.Flex;
  st.flexDirection = t.FlexDirection.Row;
  st.alignItems = t.AlignItems.Center;
  st.justifyContent = alignRight ? t.JustifyContent.FlexEnd : t.JustifyContent.FlexStart;
  st.flexShrink = 0;
  st.size.width = t.Dimension.length(MAG_SIDE_W);
  st.size.height = t.Dimension.length(MAG_H);
  st.overflow.x = t.Overflow.Hidden;
  st.overflow.y = t.Overflow.Hidden;
  return st;
}

function magnifierRowBox(left: number, top: number): TaffyStyle {
  const t = taffy();
  const st = t.Style.default();
  st.position = t.Position.Absolute;
  st.inset.left = t.LengthPercentageAuto.length(left);
  st.inset.top = t.LengthPercentageAuto.length(top);
  st.size.width = t.Dimension.length(MAG_W);
  st.size.height = t.Dimension.length(MAG_H);
  st.display = t.Display.Flex;
  st.flexDirection = t.FlexDirection.Row;
  st.alignItems = t.AlignItems.Center;
  st.justifyContent = t.JustifyContent.Center;
  st.gap.width = t.LengthPercentage.length(2);
  st.gap.height = t.LengthPercentage.length(2);
  return st;
}

export function LimSelectionOverlay(s: Scope, props: LimSelectionOverlayProps): LimChild {
  const ctx = useLimWidgetsContext();
  const viewport = ctx.viewport;
  const defaultFont = ctx.defaultFontFamily ?? 'sans-serif';

  const anchorNodeVal = props.anchorNode;
  const fallbackOriginXVal = () => readPropOr(props.fallbackOriginX, 0);
  const fallbackOriginYVal = () => readPropOr(props.fallbackOriginY, 0);
  const caretAnchorVal = props.caretAnchor;
  const startAnchorVal = props.startAnchor;
  const endAnchorVal = props.endAnchor;
  const handlesVal = props.handles;
  const magnifierVisibleVal = props.magnifierVisible;
  const magnifierLocalXVal = props.magnifierLocalX;
  const magnifierLocalYVal = props.magnifierLocalY;
  const magnifierTextVal = props.magnifierText;
  const magnifierOffsetVal = props.magnifierOffset;
  const fontSizeVal = () => readProp(props.fontSize);
  const fontFamilyVal = () => readPropOr(props.fontFamily, defaultFont);
  const schemeVal = () => props.colorScheme?.() ?? ctx.colorScheme?.() ?? LimColorScheme.Dark;
  const zIndexVal = () => readPropOr(props.zIndex, ctx.selectionOverlayZIndex ?? 525);
  const revisionVal = props.revision;

  const pal = computed(() =>
    props.palette
      ? props.palette()
      : resolveWidgetPalette(ctx, schemeVal(), ctx.highContrast?.() ?? false),
  );

  function mapAnchorLocalToScreen(localX: number, localY: number): { x: number; y: number } {
    return mapNodeLocalPointToScreen(
      anchorNodeVal(),
      ctx.viewportId,
      localX,
      localY,
      fallbackOriginXVal(),
      fallbackOriginYVal(),
    );
  }

  function mapScreenToAnchorLocal(worldX: number, worldY: number): { x: number; y: number } {
    const anchor = anchorNodeVal();
    if (anchor) {
      try {
        const eng = engine();
        if (eng.containsNode(anchor) && typeof eng.withSpatial === 'function') {
          const mapped = eng.withSpatial(ctx.viewportId, (sp) => {
            if (typeof sp.mapPoint !== 'function') return null;
            return sp.mapPoint(null, anchor, { x: worldX, y: worldY });
          });
          const pt = extractSpatialPoint(mapped);
          if (pt) return pt;
        }
      } catch {
        // Fall back below.
      }
    }
    const origin = mapAnchorLocalToScreen(0, 0);
    return {
      x: worldX - origin.x,
      y: worldY - origin.y,
    };
  }

  function mapHandleLocalToScreen(
    handleNode: NodeHandle | null,
    fallbackBoxLeft: number,
    fallbackBoxTop: number,
    localX: number,
    localY: number,
  ): { x: number; y: number } {
    return mapNodeLocalPointToScreen(
      handleNode,
      ctx.viewportId,
      localX,
      localY,
      fallbackBoxLeft,
      fallbackBoxTop,
    );
  }

  const handlePics = createPictureGroup(
    s,
    () => [handlesVal() !== TextInputHandleVisibility.None, schemeVal(), pal().accent] as const,
    ([active, scheme, accent]): PictureGroupSpec<TextInputHandleKind> | null => {
      if (!active) {
        return null;
      }
      const rim: Color4f =
        scheme === LimColorScheme.Dark ? [1.0, 1.0, 1.0, 0.28] : [1.0, 1.0, 1.0, 0.62];
      return {
        [TextInputHandleKind.Caret]: buildTeardropCmds(TextInputHandleKind.Caret, accent, rim),
        [TextInputHandleKind.Start]: buildTeardropCmds(TextInputHandleKind.Start, accent, rim),
        [TextInputHandleKind.End]: buildTeardropCmds(TextInputHandleKind.End, accent, rim),
      };
    },
  );

  const overlayGeometry = computed(() => {
    void revisionVal();
    void viewport.width();
    void viewport.height();

    const ca = caretAnchorVal();
    const sa = startAnchorVal();
    const ea = endAnchorVal();

    const caretScreen = mapAnchorLocalToScreen(ca.x, ca.y + ca.height);
    const startScreen = mapAnchorLocalToScreen(sa.x, sa.y + sa.height);
    const endScreen = mapAnchorLocalToScreen(ea.x, ea.y + ea.height);

    return {
      caretLeft: Math.round(caretScreen.x - 18),
      caretTop: Math.round(caretScreen.y - 2),
      startLeft: Math.round(startScreen.x - 24),
      startTop: Math.round(startScreen.y - 2),
      endLeft: Math.round(endScreen.x - 12),
      endTop: Math.round(endScreen.y - 2),
    };
  });

  const magnifierBox = computed(() => {
    void revisionVal();
    const screenPt = mapAnchorLocalToScreen(magnifierLocalXVal(), magnifierLocalYVal());
    const minLeft = viewport.safeAreaLeft() + 8;
    const maxLeft = Math.max(minLeft, viewport.width() - viewport.safeAreaRight() - MAG_W - 8);
    const left = Math.round(Math.max(minLeft, Math.min(maxLeft, screenPt.x - MAG_W * 0.5)));

    const minTop = viewport.safeAreaTop() + 8;
    const maxTop = Math.max(minTop, viewport.height() - viewport.safeAreaBottom() - MAG_H - 8);
    const preferredAbove = screenPt.y - MAG_OFFSET_ABOVE_DP;
    const top =
      preferredAbove >= minTop
        ? Math.round(Math.min(maxTop, preferredAbove))
        : Math.round(Math.max(minTop, Math.min(maxTop, screenPt.y + MAG_OFFSET_BELOW_DP)));

    return { left, top };
  });

  const magnifierSnippets = computed(() => {
    const txt = magnifierTextVal();
    let off = Math.max(0, Math.min(txt.length, Math.trunc(magnifierOffsetVal())));
    if (off > 0 && off < txt.length && isLowSurrogate(txt.charCodeAt(off))) {
      off--;
    }
    let start = Math.max(0, off - 3);
    if (start > 0 && isLowSurrogate(txt.charCodeAt(start))) {
      start++;
    }
    let end = Math.min(txt.length, off + 4);
    if (end > off && end < txt.length && isHighSurrogate(txt.charCodeAt(end - 1))) {
      end--;
    }
    return {
      before: txt
        .slice(start, off)
        .replace(/[\r\n]+/g, ' ')
        .replace(/ /g, '\u00A0'),
      after: txt
        .slice(off, end)
        .replace(/[\r\n]+/g, ' ')
        .replace(/ /g, '\u00A0'),
    };
  });

  const magnifierFontSize = computed(() =>
    Math.min(20, Math.max(15, Math.round(fontSizeVal() * 1.25))),
  );

  const magLeftSideStyle = magnifierSideStyle(true);
  const magRightSideStyle = magnifierSideStyle(false);

  const magnifierVisual = computed(() => {
    const isDark = schemeVal() === LimColorScheme.Dark;
    const fill: Color4f = isDark ? [0.098, 0.106, 0.129, 0.94] : [0.988, 0.984, 0.973, 0.96];
    const specRim: Color4f = isDark ? [1.0, 0.992, 0.976, 0.24] : [1.0, 1.0, 1.0, 0.85];
    const hairline: Color4f = pal().hairlineFocus;
    const env = envelopeBounds([-2, -2, MAG_W + 2, MAG_H + 2]);
    const pillShape = rrectShape(MAG_W, MAG_H, MAG_R);
    const innerShape: NodeShape = {
      kind: NodeShapeKind.RRect,
      rect: [1, 1, MAG_W - 1, MAG_H - 1] as const,
      rx: MAG_R - 1,
      ry: MAG_R - 1,
    };

    return makeVisual({
      shape: pillShape,
      clip: ClipScope.ContentAndChildren,
      hit: HitMode.IgnoreSubtree,
      underlay: [
        shapeOp(
          { color: fill, style: PaintStyle.Fill, antiAlias: true },
          { geometry: pillShape, bounds: env },
        ),
        shapeOp(
          { color: specRim, style: PaintStyle.Stroke, strokeWidth: 1.0, antiAlias: true },
          { geometry: innerShape, bounds: env },
        ),
      ],
      overlay: [
        shapeOp(
          { color: pal().accent, style: PaintStyle.Fill, antiAlias: true },
          {
            geometry: {
              kind: NodeShapeKind.RRect,
              rect: [MAG_W * 0.5 - 1, 6, MAG_W * 0.5 + 1, MAG_H - 6],
              rx: 1,
              ry: 1,
            },
            bounds: env,
          },
        ),
        shapeOp(
          { color: hairline, style: PaintStyle.Stroke, strokeWidth: 1.0, antiAlias: true },
          { geometry: pillShape, bounds: env },
        ),
      ],
    });
  });

  const magnifierShadowVisual = computed(() => {
    const isDark = schemeVal() === LimColorScheme.Dark;
    const shadowColor: Color4f = isDark ? [0.0, 0.0, 0.0, 0.44] : [0.078, 0.082, 0.094, 0.16];
    return makeVisual({
      hit: HitMode.IgnoreSubtree,
      underlay: [
        shapeOp(
          { color: shadowColor, style: PaintStyle.Fill, antiAlias: true },
          {
            geometry: rrectShape(MAG_W + 4, MAG_H + 4, MAG_R + 2),
            bounds: envelopeBounds([0, 0, MAG_W + 4, MAG_H + 4]),
          },
        ),
      ],
    });
  });

  const handleNodes: Record<TextInputHandleKind, NodeHandle | null> = {
    [TextInputHandleKind.Caret]: null,
    [TextInputHandleKind.Start]: null,
    [TextInputHandleKind.End]: null,
  };

  function makeHandleAttach(kind: TextInputHandleKind): readonly NodeAttachment[] {
    const inter = useInteractive(s, ctx.interactions, {
      trackPress: false,
      trackHover: false,
      onDrag(_nx: number, _ny: number, phase: DragPhase, localX: number, localY: number) {
        if (phase === DragPhase.Down) {
          props.onHandleDragStart?.(kind);
        } else if (phase === DragPhase.Move) {
          const g = overlayGeometry();
          const boxLeft =
            kind === TextInputHandleKind.Caret
              ? g.caretLeft
              : kind === TextInputHandleKind.Start
                ? g.startLeft
                : g.endLeft;
          const boxTop =
            kind === TextInputHandleKind.Caret
              ? g.caretTop
              : kind === TextInputHandleKind.Start
                ? g.startTop
                : g.endTop;
          const worldPt = mapHandleLocalToScreen(
            handleNodes[kind],
            boxLeft,
            boxTop,
            localX,
            localY,
          );
          const anchorLocal = mapScreenToAnchorLocal(worldPt.x, worldPt.y);
          props.onHandleDragMove?.({
            kind,
            localX: anchorLocal.x,
            localY: anchorLocal.y,
            worldX: worldPt.x,
            worldY: worldPt.y,
          });
        } else if (phase === DragPhase.Up) {
          props.onHandleDragEnd?.(kind);
        } else {
          props.onHandleDragCancel?.(kind);
        }
      },
    });

    const trackNode: NodeAttachment = (h: NodeHandle) => {
      handleNodes[kind] = h;
      return () => {
        if (handleNodes[kind] === h) {
          handleNodes[kind] = null;
        }
      };
    };

    return [trackNode, inter.attach];
  }

  const caretHandleAttach = makeHandleAttach(TextInputHandleKind.Caret);
  const startHandleAttach = makeHandleAttach(TextInputHandleKind.Start);
  const endHandleAttach = makeHandleAttach(TextInputHandleKind.End);

  const overlayPortalVisual = makeVisual({ hit: HitMode.PassThroughSelf });
  const showOverlayPortal = computed(
    () => handlesVal() !== TextInputHandleVisibility.None || magnifierVisibleVal(),
  );
  const fillStyle = widgetAbsFill();
  const magClipVisual = makeVisual({
    clip: ClipScope.ContentAndChildren,
    hit: HitMode.IgnoreSubtree,
  });
  const magDividerVisual = makeVisual({ hit: HitMode.IgnoreSubtree });
  const magDividerStyle = widgetFixedBox(2, MAG_H);

  return Show({
    when: showOverlayPortal,
    children: () =>
      LimPortal(
        {
          target: fixed(ctx.rootNode),
          zIndex: () => zIndexVal(),
          style: fixed(fillStyle),
          visual: fixed(overlayPortalVisual),
        },
        Show({
          when: () =>
            handlesVal() === TextInputHandleVisibility.CaretOnly &&
            handlePics()?.[TextInputHandleKind.Caret] !== undefined,
          children: () =>
            LimNode({
              style: () =>
                widgetAbsBox(overlayGeometry().caretLeft, overlayGeometry().caretTop, 36, 36),
              visual: () => {
                const pic = handlePics()?.[TextInputHandleKind.Caret];
                return makeVisual({
                  hit: HitMode.Auto,
                  content:
                    pic !== undefined
                      ? [pictureOp(pic, { bounds: envelopeBounds([0, 0, 36, 36]) })]
                      : [],
                });
              },
              attach: caretHandleAttach,
            }),
        }),
        Show({
          when: () =>
            handlesVal() === TextInputHandleVisibility.Range &&
            handlePics()?.[TextInputHandleKind.Start] !== undefined,
          children: () =>
            LimNode({
              style: () =>
                widgetAbsBox(overlayGeometry().startLeft, overlayGeometry().startTop, 36, 36),
              visual: () => {
                const pic = handlePics()?.[TextInputHandleKind.Start];
                return makeVisual({
                  hit: HitMode.Auto,
                  content:
                    pic !== undefined
                      ? [pictureOp(pic, { bounds: envelopeBounds([0, 0, 36, 36]) })]
                      : [],
                });
              },
              attach: startHandleAttach,
            }),
        }),
        Show({
          when: () =>
            handlesVal() === TextInputHandleVisibility.Range &&
            handlePics()?.[TextInputHandleKind.End] !== undefined,
          children: () =>
            LimNode({
              style: () =>
                widgetAbsBox(overlayGeometry().endLeft, overlayGeometry().endTop, 36, 36),
              visual: () => {
                const pic = handlePics()?.[TextInputHandleKind.End];
                return makeVisual({
                  hit: HitMode.Auto,
                  content:
                    pic !== undefined
                      ? [pictureOp(pic, { bounds: envelopeBounds([0, 0, 36, 36]) })]
                      : [],
                });
              },
              attach: endHandleAttach,
            }),
        }),
        Show({
          when: magnifierVisibleVal,
          children: () =>
            Fragment(
              LimNode({
                style: () =>
                  widgetAbsBox(
                    magnifierBox().left - 2,
                    magnifierBox().top + 1,
                    MAG_W + 4,
                    MAG_H + 4,
                  ),
                visual: magnifierShadowVisual,
              }),
              LimNode(
                {
                  style: () => magnifierRowBox(magnifierBox().left, magnifierBox().top),
                  visual: magnifierVisual,
                },
                LimNode(
                  { style: fixed(magLeftSideStyle), visual: fixed(magClipVisual) },
                  Show({
                    when: () => magnifierSnippets().before.length > 0,
                    children: (branchScope) =>
                      LimText(branchScope, {
                        text: () => magnifierSnippets().before,
                        fontFamily: fontFamilyVal,
                        fontSize: magnifierFontSize,
                        color: () => pal().inkPrimary,
                        maxLines: fixed(1),
                        maxWidth: fixed(240),
                      }),
                  }),
                ),
                LimNode({ style: fixed(magDividerStyle), visual: fixed(magDividerVisual) }),
                LimNode(
                  { style: fixed(magRightSideStyle), visual: fixed(magClipVisual) },
                  Show({
                    when: () => magnifierSnippets().after.length > 0,
                    children: (branchScope) =>
                      LimText(branchScope, {
                        text: () => magnifierSnippets().after,
                        fontFamily: fontFamilyVal,
                        fontSize: magnifierFontSize,
                        color: () => pal().inkPrimary,
                        maxLines: fixed(1),
                        maxWidth: fixed(240),
                      }),
                  }),
                ),
              ),
            ),
        }),
      ),
  });
}
