import type { PopoverPlacement } from '../../components/Popover';
import type { StageRectTuple } from '../../contracts/player';

export function isLiveOptions(live: boolean, section: string) {
  return live && (section === 'quality' || section === 'line');
}

export function formatLiveLineLabel(lines: readonly string[], index: number): string {
  const raw = lines[index]?.trim() ?? '';
  return !raw || raw === '线路' ? `线路 ${index + 1}` : raw;
}

/** Reserve at least three choices while the stream metadata loads. */
export function liveOptionsLayout(
  width: number,
  height: number,
  safe: readonly [number, number, number, number],
  anchor: StageRectTuple | null | undefined,
  count: number,
  coarse: boolean,
) {
  const [top, right, bottom, left] = safe;
  const extent = (row: number) => Math.max(count, 3) * (row + 2) - 2;
  const sheet = {
    placement: null,
    width: Math.max(1, Math.min(416, width - 2 * Math.max(left, right) - 24)),
    height: Math.max(
      1,
      Math.min(extent(44) + 66, height * 0.65, 384, height - top - Math.max(12, bottom)),
    ),
    inset: Math.max(12, bottom),
    row: 44,
  };
  if (width <= 600 || !anchor || !anchor.every(Number.isFinite)) return sheet;
  const [x, y, w, h] = anchor;
  if (
    w <= 0 ||
    h <= 0 ||
    x + w <= left ||
    x >= width - right ||
    y + h <= top ||
    y >= height - bottom
  )
    return sheet;
  const row = coarse ? 44 : 36;
  const panelWidth = Math.max(96, w + 12);
  const panelHeight = Math.min(224, height * 0.48, extent(row) + 10);
  const above = y - 8 - panelHeight >= top + 8;
  const panelY = above ? y - 8 - panelHeight : y + h + 8;
  if (
    panelWidth > width - left - right - 16 ||
    panelHeight < row + 10 ||
    panelY + panelHeight > height - bottom - 8 ||
    panelY < top + 8
  )
    return sheet;
  const panelX = Math.max(left + 8, Math.min(x + w - panelWidth, width - right - 8 - panelWidth));
  const placement: PopoverPlacement = {
    panel: { x: panelX, y: panelY, width: panelWidth, height: panelHeight },
    flippedUp: above,
    pivotX: panelX + panelWidth,
    pivotY: above ? panelY + panelHeight : panelY,
  };
  return { placement, width: panelWidth, height: panelHeight, inset: 0, row };
}
