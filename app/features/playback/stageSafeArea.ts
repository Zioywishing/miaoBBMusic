import { isLiveOptions } from './LiveOptions';
import type { PlayerStageProjection } from '../../contracts/player';
/**
 * Pure window-to-stage local safe-area projection shared by `VideoDetail` and `Live`.
 *
 * Computes the portion of each window edge safe-area inset that actually overlaps the
 * given `stageRect`, clamped to `[0, stageWidth]` / `[0, stageHeight]`.
 */

import type { PlayerControlsStore, PlayerRectKey } from '../../stores/player/controls';
import { observeWorldRect } from '../../native/layoutMeasure';
import { taffy, type NodeHandle, type TaffyStyle } from '@lim/ui-core';
import type { WindowSafeInsets } from '../../contracts/window';
import { WIDE_BREAKPOINT } from '../../theme/tokens';

export const DRAWER_SPLIT_WIDTH = 360;
export const WATCH_RAIL_MEDIUM_WIDTH = 368;
export const WATCH_RAIL_WIDE_WIDTH = 416;
export const LIVE_COLUMN_GAP = 1;

export function splitDrawerReserve(width: number, requested: boolean) {
  return requested && width >= 960 ? DRAWER_SPLIT_WIDTH : 0;
}

export function readingRailWidth(width: number) {
  return width >= WIDE_BREAKPOINT ? WATCH_RAIL_WIDE_WIDTH : WATCH_RAIL_MEDIUM_WIDTH;
}

export function narrowStageHeight(width: number, availableHeight: number) {
  return Math.max(1, Math.min((width * 9) / 16, availableHeight * 0.52));
}

export interface StageRect {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

function sanitizeCoord(value: number): number {
  return Number.isFinite(value) ? value : 0;
}

function sanitizeNonNegative(value: number): number {
  return Number.isFinite(value) && value > 0 ? value : 0;
}

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  if (value < min) return min;
  if (value > max) return max;
  return value;
}

export function computeLocalStageSafeArea(
  stageRect: StageRect,
  windowWidth: number,
  windowHeight: number,
  windowSafe: WindowSafeInsets,
): WindowSafeInsets {
  const sx = sanitizeCoord(stageRect.x);
  const sy = sanitizeCoord(stageRect.y);
  const sw = sanitizeNonNegative(stageRect.width);
  const sh = sanitizeNonNegative(stageRect.height);
  const ww = sanitizeNonNegative(windowWidth);
  const wh = sanitizeNonNegative(windowHeight);

  const safeTop = sanitizeNonNegative(windowSafe.top);
  const safeRight = sanitizeNonNegative(windowSafe.right);
  const safeBottom = sanitizeNonNegative(windowSafe.bottom);
  const safeLeft = sanitizeNonNegative(windowSafe.left);

  return {
    top: clamp(safeTop - sy, 0, sh),
    left: clamp(safeLeft - sx, 0, sw),
    bottom: clamp(sy + sh - (wh - safeBottom), 0, sh),
    right: clamp(sx + sw - (ww - safeRight), 0, sw),
  };
}

/** Stable paint order is independent of row order so a flying stage stays above the reader. */
export function narrowStageGrid(safeTop: number, stageHeight: number): TaffyStyle {
  const t = taffy();
  return {
    display: t.Display.Grid,
    gridTemplateColumns: [t.TrackSizing.fr(1)],
    gridTemplateRows: [
      t.TrackSizing.length(safeTop),
      t.TrackSizing.length(stageHeight),
      t.TrackSizing.fr(1),
    ],
  };
}

export function stageGridRow(line: 1 | 2 | 3): TaffyStyle {
  const t = taffy();
  return {
    gridColumn: { start: t.GridPlacement.line(1), end: t.GridPlacement.auto() },
    gridRow: { start: t.GridPlacement.line(line), end: t.GridPlacement.auto() },
  };
}

export function observePlayerRect(controls: PlayerControlsStore, key: PlayerRectKey) {
  let stop: (() => void) | undefined;
  return {
    onMountNode(node: NodeHandle) {
      stop?.();
      const lease = controls.registerRect(key);
      const detach = observeWorldRect(node, (r) => lease.update([r.x, r.y, r.width, r.height]));
      stop = () => {
        detach();
        lease.release();
      };
    },
    onUnmountNode() {
      stop?.();
      stop = undefined;
    },
  };
}

export function stageHasSplitDrawer(stage?: PlayerStageProjection | null) {
  return (
    !!stage?.drawerOpen &&
    stage.fullscreen &&
    !stage.pip &&
    !isLiveOptions(stage.live, stage.drawerSection ?? '')
  );
}

export function drawerLayout(
  live: boolean,
  section: string,
  fullscreen: boolean,
  width: number,
  anchor?: readonly number[] | null,
) {
  const selector = isLiveOptions(live, section);
  const split = fullscreen && !selector && splitDrawerReserve(width, true) > 0;
  const embedded = !fullscreen && !selector && width > 750;
  return {
    split,
    embedded,
    dockedRight: !selector && (fullscreen || embedded),
    livePopup:
      selector && !!anchor && anchor.every(Number.isFinite) && anchor[2]! > 0 && anchor[3]! > 0,
  };
}
