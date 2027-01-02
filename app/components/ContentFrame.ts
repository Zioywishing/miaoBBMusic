import type { PageInput } from '../contracts/sections';
import type { PageFrame } from '../contracts/page';
import { resolveWindowSafeInsets } from '../contracts/window';
import { NARROW_BREAKPOINT, WIDE_BREAKPOINT, edgeMargin } from '../theme/tokens';
import { sanitizeNonNegative } from '../utils/collections';
import type { Accessor, LimChild, Scope } from '@lim/signals-runtime';
import { Column } from './Flex';

/** Intersect projected edges with the window insets once. Taffy centers the capped column. */
export function contentFrame(
  viewportWidth: number,
  frame: { readonly x: number; readonly width: number },
  maxWidth = Infinity,
  safe?: { readonly left: number; readonly right: number },
) {
  const width = Math.max(1, viewportWidth);
  const leftPad = Math.min(width - 1, Math.max(0, frame.x, safe?.left ?? 0));
  const rightPad = Math.min(
    width - 1 - leftPad,
    Math.max(0, width - frame.x - frame.width, safe?.right ?? 0),
  );
  return {
    leftPad,
    rightPad,
    contentWidth: Math.max(1, Math.min(maxWidth, width - leftPad - rightPad)),
  };
}

// The address fallback describes the full safe rail. The virtual content
// owns the width cap so that the native scroll surface stays full width.
export function feedPageFrame(address: Omit<PageInput, 'snapshot'>, ranked = false): PageFrame {
  const w = Math.max(1, sanitizeNonNegative(address.w, 1));
  const h = Math.max(1, sanitizeNonNegative(address.h, 1));
  const safe = resolveWindowSafeInsets(address);
  const edge = edgeMargin(w);
  const rail = !ranked && w > NARROW_BREAKPOINT && !address.fullscreen ? 60 + edge : 0;
  const left = edge + rail + safe.left;
  const right = edge + safe.right;
  const top = Math.max(safe.top, sanitizeNonNegative(address.top));
  const y = Math.min(h, top + edge);
  return {
    x: left,
    y,
    width: Math.max(1, w - left - right),
    height: Math.max(1, h - y),
    top,
    bottom: Math.min(
      Math.max(0, h - y),
      Math.max(sanitizeNonNegative(address.bottom), safe.bottom) +
        sanitizeNonNegative(address.mini),
    ),
  };
}

export function feedContentFrame(width: number, frame: PageFrame) {
  return contentFrame(width, frame, width < WIDE_BREAKPOINT ? 1032 : 1248);
}

export function ContentFrame(
  scope: Scope,
  width: Accessor<number>,
  ...children: LimChild[]
): LimChild {
  return Column(scope, { width, alignSelf: 'center', shrink: 0 }, ...children);
}
