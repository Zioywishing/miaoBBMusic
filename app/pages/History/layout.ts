import type { M4PageFrame } from '../../contracts/m4';
import type { PageInput } from '../../contracts/sections';
import {
  DEFAULT_HISTORY_GROUP_LABELS,
  HISTORY_CLOUD_MAX_WIDTH,
  HISTORY_GRID_COLUMN_GAP,
  HISTORY_GRID_MIN_CARD_WIDTH,
  HISTORY_LOCAL_MAX_WIDTH,
  HISTORY_MOBILE_BREAKPOINT,
  buildHistoryVirtualRows,
  computeHistoryColumns,
  type HistoryVirtualRow,
} from '../../stores/history';
import { NARROW_BREAKPOINT, RADIUS, edgeMargin } from '../../theme/tokens';

export {
  DEFAULT_HISTORY_GROUP_LABELS,
  HISTORY_CLOUD_MAX_WIDTH,
  HISTORY_GRID_COLUMN_GAP,
  HISTORY_GRID_MIN_CARD_WIDTH,
  HISTORY_LOCAL_MAX_WIDTH,
  HISTORY_MOBILE_BREAKPOINT,
  buildHistoryVirtualRows,
  computeHistoryColumns,
};

export const HISTORY_TABS_HEIGHT = 44;
export const HISTORY_LOCAL_STACK_BREAKPOINT = 480;
export const HISTORY_CLOUD_STACK_BREAKPOINT = NARROW_BREAKPOINT;
export const HISTORY_SMALL_MOBILE_BREAKPOINT = 360;
export const HISTORY_DISCLOSURE_SLIDE_Y = -6;
export const HISTORY_GROUP_HEADER_HEIGHT = 34;
export const HISTORY_GROUP_TOP_GAP = 28;
export const HISTORY_DESKTOP_ROW_GAP = 28;
export const HISTORY_MOBILE_ROW_GAP = 18;

export const HISTORY_COVER_ASPECT_RATIO = 9 / 16;
export const HISTORY_DESKTOP_COVER_RADIUS = RADIUS.thumb;
export const HISTORY_MOBILE_COVER_RADIUS = 8;
export const HISTORY_MOBILE_COVER_WIDTH = 120;
export const HISTORY_SMALL_MOBILE_COVER_WIDTH = 104;

export interface HistoryLayoutMetrics {
  readonly frameY: number;
  readonly contentWidth: number;
  readonly leftPad: number;
  readonly rightPad: number;
  readonly bottomPad: number;
  readonly bodyViewportHeight: number;
}

export function computeHistoryLayoutMetrics(
  frame: M4PageFrame,
  width: number,
  viewportHeight: number,
  maxContentWidth: number,
): HistoryLayoutMetrics {
  const contentWidth = Math.max(1, Math.min(maxContentWidth, frame.width));
  const leftPad = Math.max(0, frame.x + (frame.width - contentWidth) * 0.5);
  const rightPad = Math.max(0, width - leftPad - contentWidth);
  const bottomPad = frame.bottom + 20;
  const bodyViewportHeight = Math.max(1, viewportHeight - frame.y - HISTORY_TABS_HEIGHT - 1);
  return {
    frameY: frame.y,
    contentWidth,
    leftPad,
    rightPad,
    bottomPad,
    bodyViewportHeight,
  };
}

export function estimateHistoryVirtualRowHeight(
  row: HistoryVirtualRow,
  contentWidth: number,
  viewportWidth: number,
): number {
  if (row.kind === 'groupHeader') {
    return row.isFirst
      ? HISTORY_GROUP_HEADER_HEIGHT
      : HISTORY_GROUP_HEADER_HEIGHT + HISTORY_GROUP_TOP_GAP;
  }

  if (viewportWidth <= HISTORY_MOBILE_BREAKPOINT) {
    const coverW =
      viewportWidth <= HISTORY_SMALL_MOBILE_BREAKPOINT
        ? HISTORY_SMALL_MOBILE_COVER_WIDTH
        : HISTORY_MOBILE_COVER_WIDTH;
    const coverH = coverW * HISTORY_COVER_ASPECT_RATIO;
    return Math.ceil(Math.max(coverH, 86) + HISTORY_MOBILE_ROW_GAP);
  }

  const cols = computeHistoryColumns(viewportWidth, contentWidth);
  const cardW = Math.max(1, (contentWidth - HISTORY_GRID_COLUMN_GAP * (cols - 1)) / cols);
  const coverH = cardW * HISTORY_COVER_ASPECT_RATIO;
  return Math.ceil(coverH + 95 + HISTORY_DESKTOP_ROW_GAP);
}

export function readHistoryFrame(address: PageInput): M4PageFrame {
  const f = address.snapshot?.frame;
  if (f !== undefined) {
    return {
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      top: f.top,
      bottom: f.bottom,
    };
  }
  const margin = edgeMargin(address.w);
  const left = margin + (address.safeLeft ?? 0);
  const right = margin + (address.safeRight ?? 0);
  const width = Math.max(1, address.w - left - right);
  const y = address.top;
  return {
    x: left,
    y,
    width,
    height: Math.max(1, address.h - y),
    top: address.top,
    bottom: address.bottom + address.mini,
  };
}
