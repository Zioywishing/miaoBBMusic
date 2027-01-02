import { expect, test } from 'bun:test';
import { createPlayerControlsStore } from '../../stores/player/controls';
import { liveOptionsLayout, formatLiveLineLabel } from './LiveOptions';

const safe = [24, 16, 34, 12] as const;
const anchor = [433.5, 420, 82, 44] as const;

test('window determines the surface at 600dp, independently of pointer type and option loading', () => {
  for (const coarse of [true, false]) {
    const sheet = liveOptionsLayout(600, 800, safe, anchor, 0, coarse);
    expect(sheet.placement).toBeNull();
    expect([sheet.width, sheet.height, sheet.inset]).toEqual([416, 202, 34]);
    const popup = liveOptionsLayout(601, 800, safe, anchor, 0, coarse);
    expect(popup.row).toBe(coarse ? 44 : 36);
    expect(popup.placement).toEqual(liveOptionsLayout(601, 800, safe, anchor, 3, coarse).placement);
    expect(popup.placement?.panel.width).toBe(96);
    expect(popup.placement?.pivotX).toBe(515.5);
    expect(popup.placement?.pivotY).toBe(412);
    expect(liveOptionsLayout(601, 800, safe, anchor, 100, coarse).height).toBe(224);
  }
});

test('missing world geometry and insufficient safe space fall back to sheet, placement can flip down', () => {
  for (const rect of [null, [0, 0, 0, 0], [710, 140, 44, 44], [10, NaN, 90, 44]] as const) {
    expect(liveOptionsLayout(650, 800, safe, rect, 2, false).placement).toBeNull();
  }
  expect(liveOptionsLayout(900, 180, safe, [300, 80, 44, 44], 2, true).placement).toBeNull();
  expect(liveOptionsLayout(900, 800, [0, 400, 0, 440], anchor, 2, false).placement).toBeNull();
  expect(liveOptionsLayout(900, 800, safe, [450, 32, 150, 44], 2, false).placement?.panel).toEqual({
    x: 438,
    y: 84,
    width: 162,
    height: 122,
  });
  expect(formatLiveLineLabel(['线路', ' 主线 '], 0)).toBe('线路 1');
  expect(formatLiveLineLabel(['线路', ' 主线 '], 1)).toBe('主线');
});

test('a retiring view cannot move or clear the current trigger or reading column', () => {
  const controls = createPlayerControlsStore();
  for (const key of ['quality', 'line', 'reading'] as const) {
    const old = controls.registerRect(key);
    old.update(anchor);
    const current = controls.registerRect(key);
    expect(controls.rect(key)).toBeNull();
    current.update([5, 6, 7, 8]);
    old.update(anchor);
    old.release();
    expect(controls.rect(key)).toEqual([5, 6, 7, 8]);
    current.release();
    expect(controls.rect(key)).toBeNull();
    const stale = controls.registerRect(key);
    controls.reset();
    stale.update(anchor);
    expect(controls.rect(key)).toBeNull();
  }
});
