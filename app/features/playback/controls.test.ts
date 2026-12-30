import { expect, test } from 'bun:test';
import { controlsEvent, type Stage } from './controls';
import { quality, livePreferences } from './quality';
import { drawerEvent } from './drawer';

const stage: Stage = {
  type: 'stage',
  full: false,
  landscape: false,
  desktopMini: false,
  pipSupported: true,
  locked: false,
  drawer: false,
  live: false,
  paused: false,
  ended: false,
  loading: false,
  error: false,
  hasError: false,
  audioOnly: false,
  audioFocus: false,
  boost: false,
  toast: false,
  notice: false,
  gesture: false,
  duration: true,
  muted: false,
  canNext: true,
  autoTitle: true,
  countdown: true,
  sleepLabel: true,
  endOfTrack: true,
  loopA: false,
  chapters: false,
  subtitles: true,
  subtitleActive: false,
  comments: true,
  enabled: null,
  defaultEnabled: true,
  lines: 2,
  line: 1,
  qualities: true,
  currentQuality: 0,
};
test('stage and drawer share quality labels and keep the automatic preference distinct', () => {
  expect(livePreferences[0]).toEqual([0, '自动']);
  for (const [qn, label] of [
    [0, '原画'],
    [400, '蓝光'],
    [150, '高清'],
    [80, '流畅'],
    [12345, '默认'],
  ] as const) {
    const view = controlsEvent({ ...stage, live: true, currentQuality: qn });
    expect(view.qualityLabel).toBe(label);
    expect(view.liveMenus).toEqual(['line', 'quality']);
    expect(view.alternate).toBe(0);
    expect(view.countdown).toBe(false);
    expect(drawerEvent({ type: 'quality', live: true, values: [qn], current: qn })).toMatchObject([
      { label },
    ]);
  }
  expect(quality(80, false)).toBe('1080P');
  expect(controlsEvent({ ...stage, live: true, lines: 1, qualities: false }).liveMenus).toEqual([]);
});
test('only an active on-demand countdown offers play and cancellation', () => {
  const view = controlsEvent(stage);
  expect(view.liveMenus).toEqual([]);
  expect(view.countdown).toBe(true);
  expect(view.countdownButtons.map(({ label, intent }) => [label, intent])).toEqual([
    ['立即播放', 'confirmAutoNext'],
    ['取消', 'cancelAutoNext'],
  ]);
  expect(view.compactSleep).toBe('终');
  for (const variant of [{ desktopMini: true }, { autoTitle: false }, { countdown: false }])
    expect(controlsEvent({ ...stage, ...variant }).countdown).toBe(false);
});
