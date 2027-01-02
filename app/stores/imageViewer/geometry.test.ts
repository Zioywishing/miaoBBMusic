import { expect, test } from 'bun:test';
import { contains, fit, resize, zoomAt, FIT, type Rect } from './geometry';

const photo = { assetKey: 'm:0', width: 1600, height: 800 };
test('fit uses decoded dimensions, width cap and a square placeholder', () => {
  const stage: Rect = [0, 64, 1280, 712];
  expect(fit(stage, photo, [0, 0])).toEqual([1088, 544]);
  expect(fit(stage, photo, [480, 960])).toEqual([356, 712]);
  expect(fit(stage, undefined, [0, 0])).toEqual([712, 712]);
  expect(fit([0, 0, 390, 780], photo, [0, 0])[0]).toBeCloseTo(366.6);
  const size = fit(stage, photo, [0, 0]);
  expect(contains(stage, size, FIT, 10, 420)).toBeFalse();
  expect(contains(stage, size, [2, 0, 0, 0], 10, 420)).toBeTrue();
  expect(zoomAt(FIT, stage, size, 640, 420)).toEqual([2, 0, 0, 0]);
});

test('image_viewer_safe_area_preserves_zoom and clamps each axis', () => {
  const initial: Rect = [0, 66, 390, 762],
    shifted: Rect = [16, 83, 362, 723];
  const old = fit(initial, photo, [1200, 1800]),
    next = fit(shifted, photo, [1200, 1800]);
  const before = zoomAt(FIT, initial, old, 175, 450);
  expect(resize(before, old, old, initial)).toEqual(before);
  const after = resize(before, old, next, shifted);
  expect(after[0]).toBe(2);
  expect(after[1]).toBeCloseTo((before[1] * 362) / 390);
  expect(after[2]).toBeCloseTo((before[2] * 362) / 390);
  expect(resize([2, 2000, -1000, 35], old, next, shifted)).toEqual([
    2,
    next[0] - 181,
    361.5 - next[1],
    0,
  ]);
});
