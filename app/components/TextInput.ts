/**
 * Pure public native `<TextInput>` primitive backed by `createTextInputController`
 * (`__lim_text_input` with UTF-16-safe pure-JS fallback).
 *
 * Renders with Taffy `Row` layout (`leadingIcon` + clipped text viewport + optional `clearable`
 * button), slot-driven horizontal scroll translation (`scrollMatrixSlot`), slot-driven caret
 * blinking (`caretOpacitySlot` with `reducedMotion` steady-on), selection highlight rectangles,
 * and 1.5dp IME composing underlines — with zero layout reflow on caret/selection/scroll changes
 * and zero leaks on `Scope` disposal.
 */

import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  taffy,
  type Color4f,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  Show,
  computed,
  createSlot,
  fixed,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  A11yRole,
  TextAffinity as WidgetTextAffinity,
  useInteractive,
  type InteractionRegistry,
  type LimTextHandle,
  type PointerDetail,
} from '@lim/signals-widgets';
import { observeNodeLayout } from '../native/layoutMeasure';
import { measureAnchorBox } from '../native/measureAnchor';
import {
  EMPTY_TEXT_EDIT_EFFECTS,
  createTextInputController,
  registerTextInputHostListener,
  usesNativeEditor,
  type TextAffinity,
  type TextEditActionName,
  type TextEditEffects,
  type TextEditingSnapshot,
  type TextInputControllerHandle,
  type TextInputHostFocusOptions,
} from '../native/textInput';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../theme/tokens';
import {
  isReactiveAccessor,
  mergeTaffyStyle,
  resolveMaybeProp,
  toTaffyDim,
  type DimensionInput,
  type MaybeProp,
} from './Flex';
import { Icon } from './Icon';
import type { IconName } from './icons/lucide';
import { Text } from './Text';

export type TextInputChangeSource = 'host' | 'programmatic';

export interface TextInputProps {
  readonly value: Accessor<string>;
  readonly onChange: (value: string, source?: TextInputChangeSource) => void;
  readonly placeholder?: MaybeProp<string | undefined> | undefined;
  readonly focused?: Accessor<boolean> | undefined;
  readonly onFocus?: (() => void) | undefined;
  readonly onBlur?: (() => void) | undefined;
  readonly onSubmit?: ((value: string) => void) | undefined;
  readonly onClear?: (() => void) | undefined;
  readonly imeAction?: 'done' | 'search' | undefined;
  readonly multiline?: boolean | undefined;
  readonly suppressSoftKeyboard?: MaybeProp<boolean | undefined> | undefined;
  readonly richEmotes?: MaybeProp<boolean | undefined> | undefined;
  readonly sending?: MaybeProp<boolean | undefined> | undefined;
  readonly onSoftKeyboardRequest?: (() => void) | undefined;
  readonly readOnly?: MaybeProp<boolean | undefined> | undefined;
  readonly disabled?: MaybeProp<boolean | undefined> | undefined;
  readonly obscure?: boolean | undefined;
  readonly maxUtf16Len?: number | undefined;
  readonly clearable?: MaybeProp<boolean | undefined> | undefined;
  readonly leadingIcon?: MaybeProp<IconName | undefined> | undefined;
  readonly fontSize?: MaybeProp<number | undefined> | undefined;
  readonly width?: MaybeProp<DimensionInput | undefined> | undefined;
  readonly height?: MaybeProp<number | undefined> | undefined;
  readonly radius?: number | undefined;
  readonly variant?: 'filled' | 'outlined' | 'ghost' | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly a11yLabel?: MaybeProp<string | undefined> | undefined;
  readonly style?: MaybeProp<TaffyStyle | undefined> | undefined;
  readonly onController?: ((handle: TextInputInstance) => void) | undefined;
}

export interface TextInputInstance {
  readonly controller: TextInputControllerHandle;
  readonly snapshot: Accessor<TextEditingSnapshot>;
  readonly applyIme: (
    text: string,
    base: number,
    extent: number,
    composingStart: number | null,
    composingEnd: number | null,
    affinity?: TextAffinity,
  ) => TextEditEffects;
  readonly applyAction: (action: TextEditActionName, payload?: unknown) => TextEditEffects;
  readonly setCaretVisible: (visible: boolean) => void;
  readonly focus: () => void;
  readonly blur: () => void;
}

const DEFAULT_SINGLE_LINE_HEIGHT = 40;
const DEFAULT_MULTILINE_HEIGHT = 84;
const DEFAULT_RADIUS = 10;
const CARET_WIDTH = 1.5;
const COMPOSING_UNDERLINE_HEIGHT = 1.5;
const BULLET_CHAR = '•';
const FALLBACK_VIEWPORT_WIDTH = 200;

const READ_ONLY_ALLOWED_ACTIONS: ReadonlySet<TextEditActionName> = new Set<TextEditActionName>([
  'moveLeft',
  'moveRight',
  'moveWordLeft',
  'moveWordRight',
  'moveLineStart',
  'moveLineEnd',
  'moveDocStart',
  'moveDocEnd',
  'selectAll',
  'collapseSelection',
  'copy',
]);

interface MeasureRect {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

function maskText(raw: string): string {
  let out = '';
  let i = 0;
  while (i < raw.length) {
    const cp = raw.codePointAt(i) ?? 0;
    const step = cp > 0xffff ? 2 : 1;
    out += cp === 0x0a ? '\n' : BULLET_CHAR;
    i += step;
  }
  return out;
}

function charAdvance(cp: number, fontSize: number): number {
  if (cp === 0x2022) return fontSize * 0.56; // bullet '•'
  if (cp === 0x09) return fontSize * 1.6;
  if (
    cp === 0x20 ||
    cp === 0x21 ||
    cp === 0x27 ||
    cp === 0x2c ||
    cp === 0x2e ||
    cp === 0x3a ||
    cp === 0x3b ||
    cp === 0x49 ||
    cp === 0x69 ||
    cp === 0x6c ||
    cp === 0x7c
  ) {
    return fontSize * 0.34;
  }
  if (cp < 0x80) return fontSize * 0.58;
  if (cp >= 0x2e80 || cp > 0xffff) return fontSize * 1.0;
  return fontSize * 0.62;
}

function measureSliceWidth(
  raw: string,
  startUtf16: number,
  endUtf16: number,
  fontSize: number,
  obscure: boolean,
): number {
  const from = Math.max(0, Math.min(raw.length, Math.trunc(startUtf16)));
  const to = Math.max(from, Math.min(raw.length, Math.trunc(endUtf16)));
  let width = 0;
  let i = from;
  while (i < to) {
    const cp = raw.codePointAt(i) ?? 0;
    const step = cp > 0xffff ? 2 : 1;
    if (cp !== 0x0a && cp !== 0x0d) {
      width += charAdvance(obscure ? 0x2022 : cp, fontSize);
    }
    i += step;
  }
  return width;
}

interface LineSpan {
  readonly index: number;
  readonly start: number;
  readonly end: number;
}

function splitLinesUtf16(raw: string): LineSpan[] {
  const lines: LineSpan[] = [];
  let lineStart = 0;
  let index = 0;
  for (let i = 0; i < raw.length; i++) {
    if (raw.charCodeAt(i) === 0x0a) {
      lines.push({ index, start: lineStart, end: i });
      lineStart = i + 1;
      index++;
    }
  }
  lines.push({ index, start: lineStart, end: raw.length });
  return lines;
}

function caretCoordsForUtf16(
  raw: string,
  utf16Offset: number,
  fontSize: number,
  lineHeight: number,
  topOffsetY: number,
  obscure: boolean,
  multiline: boolean,
): { readonly x: number; readonly y: number } {
  const clamped = Math.max(0, Math.min(raw.length, Math.trunc(utf16Offset)));
  if (!multiline) {
    return {
      x: measureSliceWidth(raw, 0, clamped, fontSize, obscure),
      y: topOffsetY,
    };
  }
  let lineIdx = 0;
  let lineStart = 0;
  for (let i = 0; i < clamped; i++) {
    if (raw.charCodeAt(i) === 0x0a) {
      lineIdx++;
      lineStart = i + 1;
    }
  }
  return {
    x: measureSliceWidth(raw, lineStart, clamped, fontSize, obscure),
    y: topOffsetY + lineIdx * lineHeight,
  };
}

function rangeRectsForUtf16(
  raw: string,
  startUtf16: number,
  endUtf16: number,
  fontSize: number,
  lineHeight: number,
  topOffsetY: number,
  obscure: boolean,
  multiline: boolean,
): MeasureRect[] {
  const lo = Math.max(0, Math.min(raw.length, Math.trunc(Math.min(startUtf16, endUtf16))));
  const hi = Math.max(lo, Math.min(raw.length, Math.trunc(Math.max(startUtf16, endUtf16))));
  if (lo >= hi) return [];

  if (!multiline) {
    const x0 = measureSliceWidth(raw, 0, lo, fontSize, obscure);
    const x1 = measureSliceWidth(raw, 0, hi, fontSize, obscure);
    return [
      {
        x: x0,
        y: topOffsetY,
        width: Math.max(2, x1 - x0),
        height: lineHeight,
      },
    ];
  }

  const lines = splitLinesUtf16(raw);
  const rects: MeasureRect[] = [];
  for (const line of lines) {
    if (hi <= line.start || lo > line.end) continue;
    const segStart = Math.max(lo, line.start);
    const segEnd = Math.min(hi, line.end);
    const x0 = measureSliceWidth(raw, line.start, segStart, fontSize, obscure);
    const x1 = measureSliceWidth(raw, line.start, segEnd, fontSize, obscure);
    const extraLineBreakWidth = hi > line.end ? fontSize * 0.35 : 0;
    rects.push({
      x: x0,
      y: topOffsetY + line.index * lineHeight,
      width: Math.max(2, x1 - x0 + extraLineBreakWidth),
      height: lineHeight,
    });
  }
  return rects;
}

function toWidgetAffinity(affinity: TextAffinity): WidgetTextAffinity {
  return affinity === 'upstream' ? WidgetTextAffinity.Upstream : WidgetTextAffinity.Downstream;
}

function estimateOffsetForPoint(
  raw: string,
  paraX: number,
  paraY: number,
  fontSize: number,
  lineHeight: number,
  obscure: boolean,
  multiline: boolean,
): { readonly offset: number; readonly affinity: TextAffinity } {
  const clampedX = Math.max(0, paraX);
  let start = 0;
  let end = raw.length;
  if (multiline) {
    const lines = splitLinesUtf16(raw);
    const lineIdx = Math.max(
      0,
      Math.min(lines.length - 1, Math.floor(Math.max(0, paraY) / Math.max(1, lineHeight))),
    );
    const line = lines[lineIdx];
    if (line !== undefined) {
      start = line.start;
      end = line.end;
    }
  }
  let x = 0;
  let i = start;
  while (i < end) {
    const cp = raw.codePointAt(i) ?? 0;
    const step = cp > 0xffff ? 2 : 1;
    const advance = cp === 0x0a || cp === 0x0d ? 0 : charAdvance(obscure ? 0x2022 : cp, fontSize);
    if (clampedX < x + advance * 0.5) {
      return { offset: i, affinity: 'downstream' };
    }
    x += advance;
    i += step;
  }
  return { offset: end, affinity: 'downstream' };
}

function buildAbsFillStyle(): TaffyStyleFull {
  const t = taffy();
  const st = t.Style.default();
  st.position = t.Position.Absolute;
  st.inset.left = t.LengthPercentageAuto.length(0);
  st.inset.right = t.LengthPercentageAuto.length(0);
  st.inset.top = t.LengthPercentageAuto.length(0);
  st.inset.bottom = t.LengthPercentageAuto.length(0);
  return st;
}

/**
 * Converts a CSS-style `#RRGGBB` / `#RRGGBBAA` (or `#RGB` / `#RGBA`) hex color
 * into a signed 32-bit ARGB integer (`0xAARRGGBB | 0`) matching Android `Color` / `LimEditText`.
 */
export function hexToArgbInt(hex: string): number {
  const raw = hex.startsWith('#') ? hex.slice(1) : hex;
  if (!/^[0-9a-fA-F]+$/.test(raw)) {
    return 0xff000000 | 0;
  }
  if (raw.length === 6) {
    const rgb = Number.parseInt(raw, 16);
    return 0xff000000 | (rgb & 0xffffff) | 0;
  }
  if (raw.length === 8) {
    const r = Number.parseInt(raw.slice(0, 2), 16);
    const g = Number.parseInt(raw.slice(2, 4), 16);
    const b = Number.parseInt(raw.slice(4, 6), 16);
    const a = Number.parseInt(raw.slice(6, 8), 16);
    return ((a & 0xff) << 24) | ((r & 0xff) << 16) | ((g & 0xff) << 8) | (b & 0xff) | 0;
  }
  if (raw.length === 3 || raw.length === 4) {
    const r = Number.parseInt(raw.charAt(0) + raw.charAt(0), 16);
    const g = Number.parseInt(raw.charAt(1) + raw.charAt(1), 16);
    const b = Number.parseInt(raw.charAt(2) + raw.charAt(2), 16);
    const a = raw.length === 4 ? Number.parseInt(raw.charAt(3) + raw.charAt(3), 16) : 0xff;
    return ((a & 0xff) << 24) | ((r & 0xff) << 16) | ((g & 0xff) << 8) | (b & 0xff) | 0;
  }
  return 0xff000000 | 0;
}

function hostFocusOptionsEqual(
  a: TextInputHostFocusOptions | null,
  b: TextInputHostFocusOptions,
): boolean {
  return (
    a !== null &&
    a.multiline === b.multiline &&
    a.search === b.search &&
    Boolean(a.suppressSoftKeyboard) === Boolean(b.suppressSoftKeyboard) &&
    Boolean(a.richEmotes) === Boolean(b.richEmotes) &&
    Boolean(a.sending) === Boolean(b.sending) &&
    a.placeholder === b.placeholder &&
    a.fontSize === b.fontSize &&
    a.inkArgb === b.inkArgb &&
    a.mutedArgb === b.mutedArgb
  );
}

export function TextInput(scope: Scope, props: TextInputProps): LimChild {
  const t = taffy();
  const variant = props.variant ?? 'filled';
  const multiline = props.multiline ?? false;
  const obscure = props.obscure ?? false;

  const isReadOnly = (): boolean => resolveMaybeProp(props.readOnly) ?? false;
  const isDisabled = (): boolean => resolveMaybeProp(props.disabled) ?? false;
  const isSending = (): boolean => resolveMaybeProp(props.sending) === true;
  const isEditLocked = (): boolean => isReadOnly() || isDisabled() || isSending();
  const staticReadOnly = !isReactiveAccessor(props.readOnly) && untrack(isReadOnly);

  const controller = createTextInputController(scope, {
    multiline,
    readOnly: staticReadOnly,
    obscure,
    ...(props.maxUtf16Len !== undefined ? { maxUtf16Len: props.maxUtf16Len } : {}),
  });

  const initialText = untrack(props.value);
  if (initialText.length > 0) {
    controller.setText(initialText);
  }

  const snapshot = signal<TextEditingSnapshot>(controller.value());
  const internalFocused = signal(false);
  const caretBlinkVisible = signal(true);
  const viewportBox = signal<{ readonly width: number; readonly height: number } | null>(null);

  const scrollMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const caretOpacitySlot = createSlot(scope, SlotKind.Scalar, 0);

  const isFocused = computed<boolean>(
    () => !isDisabled() && (props.focused !== undefined ? props.focused() : internalFocused()),
  );
  const nativeOverlayOwnsText = computed<boolean>(
    () => usesNativeEditor() && isFocused() && !isDisabled(),
  );
  const isSelectionCollapsed = computed<boolean>(() => {
    const snap = snapshot();
    return snap.selectionBase === snap.selectionExtent;
  });

  const resolvedFontSize = computed<number>(
    () => resolveMaybeProp(props.fontSize) ?? TYPOGRAPHY.label,
  );
  const resolvedLineHeight = computed<number>(
    () => resolvedFontSize() * TYPOGRAPHY.lineHeightRatio,
  );
  const resolvedContainerHeight = computed<number>(
    () =>
      resolveMaybeProp(props.height) ??
      (multiline ? DEFAULT_MULTILINE_HEIGHT : DEFAULT_SINGLE_LINE_HEIGHT),
  );

  const effectiveViewportWidth = (): number => {
    const measured = viewportBox();
    if (measured !== null && measured.width > 0) return measured.width;
    const explicitW = resolveMaybeProp(props.width);
    if (typeof explicitW === 'number' && explicitW > 0) {
      return Math.max(24, explicitW - (variant === 'ghost' ? 8 : 24));
    }
    return FALLBACK_VIEWPORT_WIDTH;
  };

  const textTopOffsetY = (): number => {
    if (multiline) return 0;
    const measured = viewportBox();
    const vpH =
      measured !== null && measured.height > 0 ? measured.height : resolvedContainerHeight();
    return Math.max(0, (vpH - resolvedLineHeight()) * 0.5);
  };

  const syncScrollMatrix = (scrollX: number, scrollY = 0): void => {
    const nextMatrix =
      scrollX > 0 || scrollY > 0
        ? skia().Matrix.translate(-scrollX, -scrollY)
        : skia().Matrix.identity();
    scrollMatrixSlot.set(nextMatrix);
  };

  let multilineScrollY = 0;

  const textHandleSig = signal<LimTextHandle | null>(null);
  const paragraphRevision = signal(0);
  let textHandle: LimTextHandle | null = null;
  let viewportHandle: NodeHandle | null = null;
  let hostFocused = false;
  let hostDetached = false;
  let syncSource: 'none' | 'host' | 'programmatic' = 'none';
  let lastHostFocusOpts: TextInputHostFocusOptions | null = null;
  let unregisterHostListener: (() => void) | undefined;

  const computeMultilineScrollY = (cur: TextEditingSnapshot): number => {
    const measured = untrack(viewportBox);
    const vpH =
      measured !== null && measured.height > 0 ? measured.height : untrack(resolvedContainerHeight);
    if (vpH <= 0 || cur.text.length === 0) {
      multilineScrollY = 0;
      return 0;
    }
    const fSize = untrack(resolvedFontSize);
    const lineH = untrack(resolvedLineHeight);
    let caretTop: number;
    let caretBottom: number;
    if (textHandle !== null && !obscure) {
      const cRect = textHandle.caretRect(cur.selectionExtent, toWidgetAffinity(cur.affinity));
      if (cRect !== null && Number.isFinite(cRect[1])) {
        caretTop = cRect[1];
        caretBottom = cRect[1] + (Number.isFinite(cRect[3]) && cRect[3] > 0 ? cRect[3] : lineH);
      } else {
        const pos = caretCoordsForUtf16(
          cur.text,
          cur.selectionExtent,
          fSize,
          lineH,
          0,
          obscure,
          true,
        );
        caretTop = pos.y;
        caretBottom = pos.y + lineH;
      }
    } else {
      const pos = caretCoordsForUtf16(
        cur.text,
        cur.selectionExtent,
        fSize,
        lineH,
        0,
        obscure,
        true,
      );
      caretTop = pos.y;
      caretBottom = pos.y + lineH;
    }
    let nextY = multilineScrollY;
    if (caretBottom + 2 > nextY + vpH) {
      nextY = caretBottom + 2 - vpH;
    } else if (caretTop < nextY) {
      nextY = caretTop;
    }
    multilineScrollY = Math.max(0, nextY);
    return multilineScrollY;
  };

  const refreshSnapshotAndScroll = (clampCaret: boolean): TextEditingSnapshot => {
    let cur = controller.value();
    const prevText = untrack(snapshot).text;
    if (clampCaret && !multiline) {
      const fSize = untrack(resolvedFontSize);
      let contentW: number;
      let caretX: number;
      if (textHandle !== null && !obscure && cur.text === prevText && cur.text.length > 0) {
        const metrics = textHandle.measureMetrics();
        const cRect = textHandle.caretRect(cur.selectionExtent, toWidgetAffinity(cur.affinity));
        contentW =
          metrics !== null && Number.isFinite(metrics.width)
            ? metrics.width
            : measureSliceWidth(cur.text, 0, cur.text.length, fSize, obscure);
        caretX =
          cRect !== null && Number.isFinite(cRect[0])
            ? cRect[0]
            : measureSliceWidth(cur.text, 0, cur.selectionExtent, fSize, obscure);
      } else {
        contentW = measureSliceWidth(cur.text, 0, cur.text.length, fSize, obscure);
        caretX = measureSliceWidth(cur.text, 0, cur.selectionExtent, fSize, obscure);
      }
      const res = controller.clampViewportScroll(
        effectiveViewportWidth(),
        contentW,
        caretX,
        CARET_WIDTH,
      );
      if (res.changed) {
        cur = controller.value();
      }
      syncScrollMatrix(cur.scrollX, 0);
    } else if (multiline) {
      syncScrollMatrix(0, computeMultilineScrollY(cur));
    } else {
      syncScrollMatrix(cur.scrollX, 0);
    }
    snapshot(cur);
    return cur;
  };

  const syncCaretOpacity = (): void => {
    const show =
      !nativeOverlayOwnsText() && isFocused() && !isEditLocked() && isSelectionCollapsed();
    if (!show) {
      caretOpacitySlot.set(0);
      return;
    }
    caretOpacitySlot.set(props.reduced() || caretBlinkVisible() ? 1 : 0);
  };

  const buildHostFocusOptions = (): TextInputHostFocusOptions => {
    const palette = props.palette();
    return {
      multiline,
      search: props.imeAction === 'search',
      suppressSoftKeyboard: resolveMaybeProp(props.suppressSoftKeyboard) === true,
      richEmotes: resolveMaybeProp(props.richEmotes) === true,
      sending: isSending(),
      placeholder: resolveMaybeProp(props.placeholder) ?? '',
      fontSize: resolvedFontSize(),
      inkArgb: hexToArgbInt(palette.ink),
      mutedArgb: hexToArgbInt(palette.tertiary),
    };
  };

  const syncHostFocus = (): void => {
    if (viewportHandle === null || controller.id === null || isDisabled()) return;
    const opts = untrack(buildHostFocusOptions);
    if (hostFocused && hostFocusOptionsEqual(lastHostFocusOpts, opts)) {
      return;
    }
    hostDetached = false;
    hostFocused = true;
    lastHostFocusOpts = opts;
    controller.focusHost(viewportHandle, opts);
  };

  const blurHostNow = (): void => {
    if (!hostFocused) return;
    hostFocused = false;
    lastHostFocusOpts = null;
    controller.blurHost();
  };

  const detachHostNow = (): void => {
    hostFocused = false;
    lastHostFocusOpts = null;
    unregisterHostListener?.();
    unregisterHostListener = undefined;
    if (!hostDetached) {
      hostDetached = true;
      controller.detachHost();
    }
  };

  if (controller.id !== null) {
    unregisterHostListener = registerTextInputHostListener(controller.id, {
      onHostImeSync: () => {
        if (isEditLocked()) {
          const expected = untrack(props.value);
          const live = controller.value();
          if (live.text !== expected) {
            const prevSource = syncSource;
            syncSource = 'programmatic';
            try {
              controller.setText(expected);
              refreshSnapshotAndScroll(true);
              if (hostFocused) {
                controller.notifyProgrammaticSync();
              }
            } finally {
              syncSource = prevSource;
            }
          }
          return;
        }
        const prevSource = syncSource;
        syncSource = 'host';
        try {
          const prevText = untrack(snapshot).text;
          const next = refreshSnapshotAndScroll(true);
          if (next.text !== prevText) {
            props.onChange(next.text, 'host');
          }
        } finally {
          syncSource = prevSource;
        }
      },
      onHostSubmit: () => {
        if (!isEditLocked()) {
          props.onSubmit?.(untrack(snapshot).text);
        }
      },
      onHostBlur: () => {
        const wasFocused = untrack(isFocused);
        hostFocused = false;
        lastHostFocusOpts = null;
        if (props.focused === undefined) {
          internalFocused(false);
        }
        caretBlinkVisible(false);
        syncCaretOpacity();
        if (wasFocused) {
          props.onBlur?.();
        }
      },
      onHostFocus: () => {
        props.onSoftKeyboardRequest?.();
      },
    });
  }

  scope.onCleanup(() => {
    detachHostNow();
  });

  // Keep caretOpacitySlot synced with focus, native overlay ownership, sending, selection, blink, and reducedMotion.
  watch(
    scope,
    () =>
      [
        nativeOverlayOwnsText(),
        isFocused(),
        isReadOnly(),
        isDisabled(),
        isSending(),
        isSelectionCollapsed(),
        caretBlinkVisible(),
        props.reduced(),
      ] as const,
    () => {
      syncCaretOpacity();
    },
    { equals: shallowArrayEqual },
  );

  // Sync caret blink visibility and host focus/blur whenever focus state transitions.
  watch(scope, isFocused, (focused) => {
    caretBlinkVisible(focused);
    if (focused) {
      syncHostFocus();
    } else {
      blurHostNow();
    }
  });

  // Refresh host editor metadata (theme palette / placeholder / fontSize / soft keyboard / richEmotes / sending) while focused.
  watch(
    scope,
    () => {
      const palette = props.palette();
      return [
        resolveMaybeProp(props.suppressSoftKeyboard) === true,
        resolveMaybeProp(props.richEmotes) === true,
        resolveMaybeProp(props.sending) === true,
        resolveMaybeProp(props.placeholder) ?? '',
        resolvedFontSize(),
        palette.ink,
        palette.tertiary,
      ] as const;
    },
    () => {
      if (hostFocused && untrack(isFocused)) {
        syncHostFocus();
      }
    },
    { equals: shallowArrayEqual },
  );

  // Keep scrollMatrixSlot synced if scrollX changes directly on controller snapshot.
  watch(
    scope,
    () => snapshot().scrollX,
    (sx) => {
      syncScrollMatrix(multiline ? 0 : sx);
    },
  );

  // External value -> controller synchronization with zero echo loop.
  watch(scope, props.value, (nextValue) => {
    const liveSnap = controller.value();
    if (nextValue === liveSnap.text) {
      const cur = untrack(snapshot);
      if (
        cur.text !== liveSnap.text ||
        cur.selectionBase !== liveSnap.selectionBase ||
        cur.selectionExtent !== liveSnap.selectionExtent
      ) {
        refreshSnapshotAndScroll(true);
      }
      return;
    }
    const prevSource = syncSource;
    if (prevSource !== 'host') {
      syncSource = 'programmatic';
    }
    try {
      controller.setText(nextValue);
      refreshSnapshotAndScroll(true);
      if (prevSource !== 'host' && hostFocused) {
        controller.notifyProgrammaticSync();
      }
    } finally {
      syncSource = prevSource;
    }
  });

  // Initial caret opacity sync (e.g., if mounted already focused).
  untrack(() => {
    if (isFocused()) {
      caretBlinkVisible(true);
    }
    syncCaretOpacity();
  });

  const focus = (): void => {
    if (isDisabled()) return;
    const wasFocused = untrack(isFocused);
    if (props.focused === undefined) {
      internalFocused(true);
    }
    caretBlinkVisible(true);
    syncCaretOpacity();
    if (untrack(isFocused) && !hostFocused) {
      syncHostFocus();
    }
    if (!wasFocused) {
      props.onFocus?.();
    }
  };

  const blur = (): void => {
    const wasFocused = untrack(isFocused);
    if (props.focused === undefined) {
      internalFocused(false);
    }
    caretBlinkVisible(false);
    syncCaretOpacity();
    if (!untrack(isFocused) && hostFocused) {
      blurHostNow();
    }
    if (wasFocused) {
      props.onBlur?.();
    }
  };

  const applyIme = (
    text: string,
    base: number,
    extent: number,
    composingStart: number | null,
    composingEnd: number | null,
    affinity: TextAffinity = 'downstream',
  ): TextEditEffects => {
    if (isEditLocked()) {
      return EMPTY_TEXT_EDIT_EFFECTS;
    }
    const fx = controller.applyImeValue(text, base, extent, affinity, composingStart, composingEnd);
    const next = refreshSnapshotAndScroll(true);
    if (fx.textChanged) {
      const prevSource = syncSource;
      syncSource = 'host';
      try {
        props.onChange(next.text);
      } finally {
        syncSource = prevSource;
      }
    }
    return fx;
  };

  const applyAction = (action: TextEditActionName, payload?: unknown): TextEditEffects => {
    if (isDisabled()) {
      return EMPTY_TEXT_EDIT_EFFECTS;
    }
    const locked = isReadOnly() || isSending();
    if (
      !multiline &&
      action === 'insertText' &&
      (payload === '\n' || payload === '\r' || payload === '\r\n')
    ) {
      if (!locked) {
        props.onSubmit?.(untrack(snapshot).text);
      }
      return EMPTY_TEXT_EDIT_EFFECTS;
    }
    if (locked && !READ_ONLY_ALLOWED_ACTIONS.has(action)) {
      return EMPTY_TEXT_EDIT_EFFECTS;
    }
    const prev = untrack(snapshot).text;
    const fx = controller.applyAction(action, payload);
    const next = refreshSnapshotAndScroll(true);
    const changed = fx.textChanged || next.text !== prev || (!locked && fx.syncToIme);
    if (!locked && changed && hostFocused && syncSource !== 'host') {
      const prevSource = syncSource;
      syncSource = 'programmatic';
      try {
        controller.notifyProgrammaticSync();
      } finally {
        syncSource = prevSource;
      }
    }
    if (fx.textChanged) {
      props.onChange(next.text, 'programmatic');
    }
    return locked && fx.syncToIme ? { ...fx, syncToIme: false } : fx;
  };

  const setCaretVisible = (visible: boolean): void => {
    caretBlinkVisible(visible);
    syncCaretOpacity();
  };

  const handleClear = (): void => {
    if (isEditLocked()) return;
    const prev = untrack(snapshot).text;
    const fx = controller.setText('');
    const next = refreshSnapshotAndScroll(true);
    const changed =
      fx.textChanged || fx.selectionChanged || fx.composingChanged || next.text !== prev;
    if (changed && hostFocused && syncSource !== 'host') {
      const prevSource = syncSource;
      syncSource = 'programmatic';
      try {
        controller.notifyProgrammaticSync();
      } finally {
        syncSource = prevSource;
      }
    }
    if (props.onClear !== undefined) {
      props.onClear();
    } else if (prev.length > 0) {
      props.onChange('', 'programmatic');
    }
  };

  const instance: TextInputInstance = {
    controller,
    snapshot,
    applyIme,
    applyAction,
    setCaretVisible,
    focus,
    blur,
  };
  props.onController?.(instance);

  const containerInteractive = useInteractive(scope, props.interactions, {
    onClick: (_handle, pointer) => {
      focus();
      if (isDisabled() || pointer == null) return;
      const cur = untrack(snapshot);
      if (cur.text.length === 0) return;

      const lineH = untrack(resolvedLineHeight);
      const ptr = pointer as PointerDetail & {
        readonly windowPos?: readonly [number, number] | undefined;
      };
      const vpPos = ptr.viewportPos ?? ptr.windowPos;
      let paraX: number;
      let paraY: number;
      if (vpPos !== undefined && Number.isFinite(vpPos[0]) && Number.isFinite(vpPos[1])) {
        const vpRect = measureAnchorBox(viewportHandle, null, {
          fallbackWidth: effectiveViewportWidth(),
          fallbackHeight: untrack(resolvedContainerHeight),
        });
        paraX = Math.max(0, vpPos[0] - vpRect[0] + cur.scrollX);
        paraY = multiline ? Math.max(0, vpPos[1] - vpRect[1] + multilineScrollY) : lineH * 0.5;
      } else if (pointer.localPos !== null) {
        const hPad = variant === 'ghost' ? 4 : 12;
        const leadingOffset = resolveMaybeProp(props.leadingIcon) !== undefined ? 24 : 0;
        paraX = Math.max(0, pointer.localPos[0] - hPad - leadingOffset + cur.scrollX);
        paraY = multiline ? Math.max(0, pointer.localPos[1] - 8 + multilineScrollY) : lineH * 0.5;
      } else {
        return;
      }

      let pos: { readonly offset: number; readonly affinity: TextAffinity };
      const hit = textHandle !== null && !obscure ? textHandle.hitTestPosition(paraX, paraY) : null;
      if (hit !== null && Number.isFinite(hit.offset)) {
        pos = {
          offset: Math.max(0, Math.min(cur.text.length, Math.trunc(hit.offset))),
          affinity: hit.affinity === 'upstream' ? 'upstream' : 'downstream',
        };
      } else {
        pos = estimateOffsetForPoint(
          cur.text,
          paraX,
          paraY,
          untrack(resolvedFontSize),
          lineH,
          obscure,
          multiline,
        );
      }
      controller.selectPosition(pos.offset, pos.affinity, false);
      refreshSnapshotAndScroll(true);
      controller.notifyProgrammaticSync();
    },
    trackPress: false,
    trackHover: true,
    a11y: () => {
      const ph = resolveMaybeProp(props.placeholder);
      const label = resolveMaybeProp(props.a11yLabel) ?? ph ?? 'Text input';
      return {
        role: A11yRole.TextInput,
        label,
        value: obscure ? '' : snapshot().text,
        ...(ph !== undefined && ph.length > 0 ? { placeholder: ph } : {}),
        readOnly: isReadOnly(),
        disabled: isDisabled(),
      };
    },
  });

  const containerStyle = (): TaffyStyleFull => {
    const st = t.Style.default();
    const extra = resolveMaybeProp(props.style);
    mergeTaffyStyle(st, extra);

    st.display = t.Display.Flex;
    st.flexDirection = t.FlexDirection.Row;
    st.alignItems = multiline ? t.AlignItems.FlexStart : t.AlignItems.Center;
    if (extra?.gap?.width === undefined) {
      st.gap.width = t.LengthPercentage.length(8);
    }

    const explicitW = resolveMaybeProp(props.width);
    if (explicitW !== undefined) {
      st.size.width = toTaffyDim(explicitW);
    } else if (extra?.size?.width === undefined) {
      st.size.width = t.Dimension.percent(1);
    }

    const explicitH = resolveMaybeProp(props.height);
    if (explicitH !== undefined) {
      st.size.height = t.Dimension.length(Math.max(0, explicitH));
    } else if (extra?.size?.height === undefined) {
      st.size.height = t.Dimension.length(
        multiline ? DEFAULT_MULTILINE_HEIGHT : DEFAULT_SINGLE_LINE_HEIGHT,
      );
    }

    if (extra?.padding === undefined) {
      const hPad = variant === 'ghost' ? 4 : 12;
      const vPad = multiline ? 8 : 0;
      st.padding.left = t.LengthPercentage.length(hPad);
      st.padding.right = t.LengthPercentage.length(variant === 'ghost' ? 4 : 10);
      st.padding.top = t.LengthPercentage.length(vPad);
      st.padding.bottom = t.LengthPercentage.length(vPad);
    }

    return st;
  };

  const containerVisual = (): VisualSpec => {
    const palette = props.palette();
    const disabled = isDisabled();
    const focused = isFocused();
    const radius = Math.max(0, props.radius ?? (variant === 'ghost' ? 0 : DEFAULT_RADIUS));

    const shape: NodeShape =
      variant !== 'ghost' && radius > 0 ? { kind: 'SelfRRect', radius } : { kind: 'SelfBox' };

    const underlay: DrawOp[] = [];
    if (variant === 'filled') {
      underlay.push({
        op: 'shape',
        paint: { color: color4f(palette.soft), antiAlias: true },
      });
    } else if (variant === 'outlined') {
      underlay.push({
        op: 'shape',
        paint: { color: color4f(palette.surface), antiAlias: true },
      });
    }

    if (variant !== 'ghost') {
      const strokeWidth = focused ? 1.5 : 1;
      const strokeColor = color4f(focused ? palette.accent : palette.strong);
      underlay.push({
        op: 'shape',
        geometry: {
          kind: 'SelfRRect',
          radius,
          inset: strokeWidth * 0.5,
        },
        paint: {
          style: 'Stroke',
          strokeWidth,
          color: strokeColor,
          antiAlias: true,
        },
      });
    }

    const spec: VisualSpec = {
      shape,
      hit: HitMode.Auto,
      ...(underlay.length > 0 ? { underlay } : {}),
    };

    if (disabled) {
      spec.layer = { opacity: 0.48 };
    }

    return spec;
  };

  const viewportStyle = fixed<TaffyStyle>(
    (() => {
      const st = t.Style.default();
      st.display = t.Display.Flex;
      st.flexDirection = t.FlexDirection.Row;
      st.alignItems = multiline ? t.AlignItems.FlexStart : t.AlignItems.Center;
      st.position = t.Position.Relative;
      st.flexGrow = 1;
      st.flexShrink = 1;
      st.minSize.width = t.Dimension.length(0);
      st.size.height = t.Dimension.percent(1);
      st.overflow.x = t.Overflow.Hidden;
      st.overflow.y = t.Overflow.Hidden;
      return st;
    })(),
  );

  const absFillStyle = fixed<TaffyStyle>(buildAbsFillStyle());

  const queryRangeRects = (
    text: string,
    startUtf16: number,
    endUtf16: number,
    topY: number,
  ): MeasureRect[] => {
    const th = textHandleSig();
    if (th !== null && !obscure && text.length > 0) {
      paragraphRevision();
      const lo = Math.max(0, Math.min(text.length, Math.trunc(Math.min(startUtf16, endUtf16))));
      const hi = Math.max(lo, Math.min(text.length, Math.trunc(Math.max(startUtf16, endUtf16))));
      if (lo < hi) {
        const nativeRects = th.selectionRects(lo, hi);
        if (nativeRects.length > 0) {
          return nativeRects.map((r) => ({
            x: r[0],
            y: topY + r[1],
            width: Math.max(2, r[2] - r[0]),
            height: Math.max(1, r[3] - r[1]),
          }));
        }
      }
    }
    return rangeRectsForUtf16(
      text,
      startUtf16,
      endUtf16,
      resolvedFontSize(),
      resolvedLineHeight(),
      topY,
      obscure,
      multiline,
    );
  };

  const selectionVisual = computed<VisualSpec>(() => {
    const snap = snapshot();
    if (nativeOverlayOwnsText() || snap.selectionBase === snap.selectionExtent) {
      return {
        hit: HitMode.IgnoreSubtree,
        transform: scrollMatrixSlot.handle,
      };
    }
    const palette = props.palette();
    const rects = queryRangeRects(
      snap.text,
      snap.selectionBase,
      snap.selectionExtent,
      textTopOffsetY(),
    );
    const fillColor: Color4f = color4f(palette.accent, palette.dark ? 0.28 : 0.18);
    const content: DrawOp[] = rects.map((r) => ({
      op: 'shape',
      geometry: {
        kind: 'RRect',
        rect: { x: r.x, y: r.y, width: r.width, height: r.height },
        radius: 2,
      },
      paint: { color: fillColor, antiAlias: true },
    }));
    return {
      hit: HitMode.IgnoreSubtree,
      transform: scrollMatrixSlot.handle,
      ...(content.length > 0 ? { content } : {}),
    };
  });

  const composingVisual = computed<VisualSpec>(() => {
    const snap = snapshot();
    if (
      nativeOverlayOwnsText() ||
      snap.composingStart === null ||
      snap.composingEnd === null ||
      snap.composingEnd <= snap.composingStart
    ) {
      return {
        hit: HitMode.IgnoreSubtree,
        transform: scrollMatrixSlot.handle,
      };
    }
    const palette = props.palette();
    const rects = queryRangeRects(
      snap.text,
      snap.composingStart,
      snap.composingEnd,
      textTopOffsetY(),
    );
    const lineColor: Color4f = color4f(palette.accent, 0.9);
    const content: DrawOp[] = rects.map((r) => ({
      op: 'shape',
      geometry: {
        kind: 'Rect',
        rect: {
          x: r.x,
          y: r.y + Math.max(0, r.height - COMPOSING_UNDERLINE_HEIGHT),
          width: r.width,
          height: COMPOSING_UNDERLINE_HEIGHT,
        },
      },
      paint: { color: lineColor, antiAlias: true },
    }));
    return {
      hit: HitMode.IgnoreSubtree,
      transform: scrollMatrixSlot.handle,
      ...(content.length > 0 ? { content } : {}),
    };
  });

  const caretVisual = computed<VisualSpec>(() => {
    const snap = snapshot();
    const active =
      !nativeOverlayOwnsText() &&
      isFocused() &&
      !isEditLocked() &&
      snap.selectionBase === snap.selectionExtent;
    if (!active) {
      return {
        hit: HitMode.IgnoreSubtree,
        transform: scrollMatrixSlot.handle,
        layer: { opacity: caretOpacitySlot.handle },
      };
    }
    const palette = props.palette();
    const fSize = resolvedFontSize();
    const defaultLineH = resolvedLineHeight();
    const topY = textTopOffsetY();
    const th = textHandleSig();
    let caretX: number;
    let lineY: number;
    let lineH = defaultLineH;
    if (th !== null && !obscure && snap.text.length > 0) {
      paragraphRevision();
      const rect = th.caretRect(snap.selectionExtent, toWidgetAffinity(snap.affinity));
      if (rect !== null && Number.isFinite(rect[0]) && Number.isFinite(rect[1])) {
        caretX = rect[0];
        lineY = topY + rect[1];
        if (Number.isFinite(rect[3]) && rect[3] > 0) {
          lineH = rect[3];
        }
      } else {
        const pos = caretCoordsForUtf16(
          snap.text,
          snap.selectionExtent,
          fSize,
          defaultLineH,
          topY,
          obscure,
          multiline,
        );
        caretX = pos.x;
        lineY = pos.y;
      }
    } else {
      const pos = caretCoordsForUtf16(
        snap.text,
        snap.selectionExtent,
        fSize,
        defaultLineH,
        topY,
        obscure,
        multiline,
      );
      caretX = pos.x;
      lineY = pos.y;
    }
    const caretH = Math.max(fSize * 1.15, 14);
    const caretY = lineY + Math.max(0, (lineH - caretH) * 0.5);
    return {
      hit: HitMode.IgnoreSubtree,
      transform: scrollMatrixSlot.handle,
      layer: { opacity: caretOpacitySlot.handle },
      content: [
        {
          op: 'shape',
          geometry: {
            kind: 'Rect',
            rect: { x: caretX, y: caretY, width: CARET_WIDTH, height: caretH },
          },
          paint: { color: color4f(palette.accent), antiAlias: true },
        },
      ],
    };
  });

  const displayText = computed<string>(() => {
    const raw = snapshot().text;
    return obscure ? maskText(raw) : raw;
  });

  const showPlaceholder = computed<boolean>(() => {
    if (nativeOverlayOwnsText()) return false;
    const ph = resolveMaybeProp(props.placeholder);
    return snapshot().text.length === 0 && ph !== undefined && ph.length > 0;
  });

  const showClearButton = computed<boolean>(
    () =>
      (resolveMaybeProp(props.clearable) ?? false) && snapshot().text.length > 0 && !isEditLocked(),
  );

  const textWrapperStyle = fixed<TaffyStyle>(
    (() => {
      const st = t.Style.default();
      st.display = t.Display.Flex;
      st.flexDirection = t.FlexDirection.Row;
      st.alignItems = multiline ? t.AlignItems.FlexStart : t.AlignItems.Center;
      st.flexShrink = 0;
      if (multiline) {
        st.size.width = t.Dimension.percent(1);
      }
      return st;
    })(),
  );

  const clearButtonStyle = fixed<TaffyStyle>(
    (() => {
      const st = t.Style.default();
      st.display = t.Display.Flex;
      st.alignItems = t.AlignItems.Center;
      st.justifyContent = t.JustifyContent.Center;
      st.flexShrink = 0;
      st.size.width = t.Dimension.length(HIT_TARGET_MIN);
      st.size.height = t.Dimension.length(HIT_TARGET_MIN);
      st.minSize.width = t.Dimension.length(HIT_TARGET_MIN);
      st.minSize.height = t.Dimension.length(HIT_TARGET_MIN);
      return st;
    })(),
  );

  const clearVisualStyle = fixed<TaffyStyle>(
    (() => {
      const st = t.Style.default();
      st.display = t.Display.Flex;
      st.alignItems = t.AlignItems.Center;
      st.justifyContent = t.JustifyContent.Center;
      st.flexShrink = 0;
      st.size.width = t.Dimension.length(24);
      st.size.height = t.Dimension.length(24);
      return st;
    })(),
  );

  let unobserveViewport: (() => void) | undefined;
  const onMountViewport = (handle: NodeHandle): void => {
    viewportHandle = handle;
    hostDetached = false;
    unobserveViewport?.();
    unobserveViewport = observeNodeLayout(handle, (box) => {
      const prev = viewportBox();
      if (
        prev === null ||
        Math.abs(prev.width - box.width) > 0.25 ||
        Math.abs(prev.height - box.height) > 0.25
      ) {
        viewportBox(box);
      }
    });
    if (untrack(isFocused)) {
      syncHostFocus();
    }
  };

  return LimNode(
    {
      style: containerStyle,
      visual: containerVisual,
      attach: containerInteractive.attach,
    },
    Show({
      when: () => resolveMaybeProp(props.leadingIcon) ?? null,
      children: (branchScope, iconName) =>
        Icon(branchScope, {
          name: iconName,
          size: fixed(16),
          color: () => color4f(isFocused() ? props.palette().ink : props.palette().tertiary),
          ...(multiline
            ? {
                style: fixed<TaffyStyle>({
                  margin: { top: t.LengthPercentageAuto.length(3) },
                }),
              }
            : {}),
        }),
    }),
    LimNode(
      {
        style: viewportStyle,
        visual: fixed({
          clip: ClipScope.Children,
          hit: HitMode.PassThroughSelf,
        }),
        onMountNode: onMountViewport,
        onUnmountNode: () => {
          unobserveViewport?.();
          unobserveViewport = undefined;
          viewportBox(null);
          viewportHandle = null;
          detachHostNow();
        },
      },
      // 1. Selection highlight layer (below text, zero reflow).
      LimNode({
        style: absFillStyle,
        visual: selectionVisual,
      }),
      // 2. Placeholder text when empty.
      Show({
        when: showPlaceholder,
        children: (branchScope) =>
          Text(branchScope, {
            text: () => resolveMaybeProp(props.placeholder) ?? '',
            color: () => color4f(props.palette().tertiary),
            fontSize: resolvedFontSize,
            lineHeight: resolvedLineHeight,
            ...(multiline ? {} : { maxLines: fixed(1) }),
            a11yHidden: fixed(true),
          }),
      }),
      // 3. Actual text (or masked bullets when `obscure`) driven by scrollMatrixSlot.
      Show({
        when: () => snapshot().text.length > 0 && !nativeOverlayOwnsText(),
        children: (branchScope) => {
          branchScope.onCleanup(() => {
            textHandle = null;
            textHandleSig(null);
          });
          const textNode = Text(branchScope, {
            text: displayText,
            color: () => color4f(props.palette().ink),
            fontSize: resolvedFontSize,
            lineHeight: resolvedLineHeight,
            ...(multiline ? {} : { maxLines: fixed(1) }),
            a11yHidden: fixed(true),
            onParagraphReady: (ref) => {
              textHandle = ref;
              textHandleSig(ref);
            },
          });
          watch(
            branchScope,
            () => [displayText(), resolvedFontSize(), resolvedLineHeight()] as const,
            () => {
              if (textHandle !== null) {
                paragraphRevision(untrack(paragraphRevision) + 1);
              }
            },
            { equals: shallowArrayEqual },
          );
          return LimNode(
            {
              style: textWrapperStyle,
              visual: fixed({
                hit: HitMode.IgnoreSubtree,
                transform: scrollMatrixSlot.handle,
              }),
            },
            textNode,
          );
        },
      }),
      // 4. IME composing underline (1.5dp below composing range, zero reflow).
      LimNode({
        style: absFillStyle,
        visual: composingVisual,
      }),
      // 5. Caret (1.5dp vertical bar driven by independent caretOpacitySlot).
      LimNode({
        style: absFillStyle,
        visual: caretVisual,
      }),
    ),
    Show({
      when: showClearButton,
      children: (branchScope) => {
        const clearInteractive = useInteractive(branchScope, props.interactions, {
          onClick: handleClear,
          trackPress: true,
          trackHover: true,
          a11y: { role: A11yRole.Button, label: '清除' },
        });
        const clearVisual = (): VisualSpec => {
          const palette = props.palette();
          const hovered = !props.reduced() && clearInteractive.hovered();
          const pressed = clearInteractive.pressed();
          const underlay: DrawOp[] =
            hovered || pressed
              ? [
                  {
                    op: 'shape',
                    paint: { color: color4f(palette.hover), antiAlias: true },
                  },
                ]
              : [];
          return {
            shape: {
              kind: 'RRect',
              rect: { x: 0, y: 0, width: 24, height: 24 },
              radius: 12,
            },
            hit: HitMode.IgnoreSubtree,
            ...(underlay.length > 0 ? { underlay } : {}),
            ...(pressed ? { layer: { opacity: 0.72 } } : {}),
          };
        };
        return LimNode(
          {
            style: clearButtonStyle,
            visual: fixed({ hit: HitMode.Auto }),
            attach: clearInteractive.attach,
          },
          LimNode(
            {
              style: clearVisualStyle,
              visual: clearVisual,
            },
            Icon(branchScope, {
              name: fixed('close'),
              size: fixed(14),
              color: () => color4f(props.palette().tertiary),
            }),
          ),
        );
      },
    }),
  );
}
