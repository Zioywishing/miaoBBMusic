import { expect, test } from 'bun:test';
import { beginContact, lockAxis, release } from './gestures';
import { FIT, type Pose } from './geometry';

const spec = { index: 1, slides: [], stageRect: [0, 0, 400, 700] as const, reduced: false };
const start = (edge = false, z: Pose = FIT, multi = false) =>
  beginContact(spec, [376, 564], z, 200, 350, 0, multi, 0, edge, null);

test('page threshold is inclusive and horizontal intent is required at both boundaries', () => {
  const drag = lockAxis(start(), 188, 350);
  expect(release(drag, 153, 350, 1, 3)).toBe('settle');
  expect(release(drag, 152, 350, 1, 3)).toBe(1);
  expect(release(drag, 248, 350, 1, 3)).toBe(-1);
  expect(release(drag, 248, 350, 0, 3)).toBe('settle');
  expect(release(drag, 152, 350, 2, 3)).toBe('settle');
  expect(release(drag, 148, 390, 1, 3)).toBe('settle');
  expect(release(lockAxis(start(), 201, 370), 100, 350, 1, 3)).toBe('settle');
  for (const contact of [start(true), start(false, [2, 0, 0, 0]), start(false, FIT, true)]) {
    expect(release(lockAxis(contact, 188, 350), 95, 350, 1, 3)).toBe('settle');
  }
});

test('tap recognition uses event time, distance, slop and backdrop', () => {
  const tap = (x: number, time: number) =>
    beginContact(spec, [376, 564], FIT, x, 350, 0, false, time, false, {
      x: 200,
      y: 350,
      time: 10,
    });
  expect(release(tap(200, 309), 206, 350, 1, 3)).toBe('double');
  expect(release(tap(200, 310), 200, 350, 1, 3)).toBe('tap');
  expect(release(tap(301, 200), 301, 350, 1, 3)).toBe('tap');
  expect(release(tap(200, 150), 207, 350, 1, 3)).toBe('settle');
  expect(release(tap(1, 150), 1, 350, 1, 3)).toBe('dismiss');
});
