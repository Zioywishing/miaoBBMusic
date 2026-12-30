import { describe, expect, test } from 'bun:test';
import { startupEvent, type DetailInput, type PlaybackInput } from '../startup';

const first = { id: '9007199254740992', durationMs: '180000' };
const second = { id: '9007199254740993', durationMs: '60000' };
const nowMs = '1800000000000';
const recent = { partId: second.id, positionMs: '12000', watchedAt: '1799999999' };
const stale = { ...recent, watchedAt: '1799999940000' };
const account = { authenticated: true, syncCloudHistory: true, resumePlayback: true };
function detail(patch: Partial<DetailInput> = {}) {
  return startupEvent({
    ...account,
    kind: 'detail',
    bvid: 'BVfixture',
    parts: [first, second],
    durationMs: '0',
    partId: '0',
    partNumber: '0',
    startMs: null,
    pgc: null,
    local: null,
    offline: false,
    nowMs,
    ...patch,
  });
}

describe('P01 · candidate and cloud contract', () => {
  test('a stale P2 seek accepts P1 without demanding a lead and only asks once', () => {
    const plan = detail({ local: stale });
    expect(plan.selected).toBe(1);
    expect(plan.startMs).toBe('12000');
    expect(plan.panelCloud).toBe(false);
    expect(plan.cloud).toEqual({
      videoId: 'BVfixture',
      partId: second.id,
      startMs: '12000',
      queryPartId: first.id,
      requireUnfinished: true,
      notBeforeMs: '0',
      unknownMinMs: '22001',
      parts: [
        { id: first.id, minMs: '5000', endMs: '170000' },
        { id: second.id, minMs: '22001', endMs: '50000' },
      ],
    });
    expect(JSON.parse(JSON.stringify(plan))).toEqual(plan);
  });
  test('PGC keeps the episode identifier and the matching remote position', () => {
    const pgc = { epId: second.id, lastEpId: second.id, lastTimeMs: '22001', lastFinished: false };
    expect(detail({ pgc })).toMatchObject({
      videoId: 'ep' + second.id,
      startMs: '22001',
      cloud: null,
      panelCloud: false,
    });
    for (const patch of [
      { lastFinished: true },
      { lastEpId: first.id },
      { lastEpId: '0' },
      { lastTimeMs: '170000' },
    ]) {
      expect(detail({ pgc: { ...pgc, ...patch } }).startMs).toBe('0');
    }
    for (const patch of [
      { authenticated: false },
      { syncCloudHistory: false },
      { resumePlayback: false },
      { startMs: '0' },
    ]) {
      expect(detail({ pgc, ...patch }).startMs).toBe('0');
    }
    const local = { ...stale, partId: first.id };
    expect(detail({ pgc, local }).startMs).toBe('22001');
    expect(detail({ pgc: { ...pgc, lastTimeMs: '22000' }, local }).startMs).toBe('12000');
    expect(detail({ pgc, local: recent }).selected).toBe(1);
  });
  test('offline, guest and disabled sync preserve local and skip both readers', () => {
    for (const patch of [
      { offline: true },
      { authenticated: false },
      { syncCloudHistory: false },
    ]) {
      expect(detail({ local: stale, ...patch })).toMatchObject({
        selected: 1,
        startMs: '12000',
        cloud: null,
        panelCloud: false,
      });
    }
    expect(detail({ resumePlayback: false, local: recent })).toMatchObject({
      autoResume: false,
      startMs: '0',
      selected: 0,
      cloud: null,
      panelCloud: true,
    });
  });
});

describe('P02 · explicit navigation and fallback', () => {
  test('recent local seek, explicit zero, part ID and number are distinct', () => {
    expect(detail({ local: recent })).toMatchObject({
      selected: 1,
      startMs: '12000',
      progressChecked: true,
      cloud: null,
    });
    for (const patch of [{ startMs: '0' }, { partId: first.id }, { partNumber: '1' }]) {
      expect(detail({ local: recent, ...patch })).toMatchObject({
        selected: 0,
        startMs: '0',
        autoResume: false,
        cloud: null,
        panelCloud: false,
      });
    }
    expect(detail({ partNumber: '2', partId: first.id, startMs: '45000' })).toMatchObject({
      selected: 0,
      startMs: '45000',
    });
    expect(detail({ partId: second.id, startMs: '60000' }).startMs).toBe('0');
    expect(detail({ partNumber: '9', local: recent })).toMatchObject({
      selected: 0,
      startMs: '0',
      cloud: null,
    });
    expect(detail({ partId: '999', local: stale })).toMatchObject({
      selected: 1,
      startMs: '12000',
      cloud: null,
    });
    expect(() => detail({ parts: [] })).toThrow();
  });
  test('exact boundaries for seconds, milliseconds, 5s and last 10s', () => {
    for (const watchedAt of ['1799999941', '1799999940001']) {
      expect(detail({ local: { ...recent, watchedAt } }).cloud).toBeNull();
    }
    for (const watchedAt of ['1799999940', '1799999940000', '0']) {
      expect(detail({ local: { ...recent, watchedAt } }).cloud).not.toBeNull();
    }
    for (const positionMs of ['4999', '50000', '60000']) {
      const plan = detail({ local: { ...recent, positionMs } });
      expect(plan).toMatchObject({ selected: 0, startMs: '0', progressChecked: false });
      expect(plan.cloud).not.toBeNull();
    }
    const exact = detail({ local: { ...recent, positionMs: '5000' } });
    expect(exact).toMatchObject({ selected: 1, startMs: '5000', progressChecked: false });
    expect(exact.cloud?.parts[1]?.minMs).toBe('5000');
    for (const positionMs of ['5001', '49999']) {
      expect(detail({ local: { ...recent, positionMs } })).toMatchObject({
        startMs: positionMs,
        cloud: null,
      });
    }
    expect(detail({ local: { ...recent, positionMs: '50000' } }).cloud?.notBeforeMs).toBe(
      '1800000059000',
    );
  });
  test('unknown duration, fallback duration and very short media', () => {
    const parts = [{ ...second, durationMs: '0' }];
    expect(detail({ parts, local: stale }).cloud?.parts[0]?.endMs).toBeNull();
    expect(detail({ parts, local: stale, durationMs: '22000' }).startMs).toBe('0');
    expect(detail({ parts, local: stale, durationMs: '22001' }).startMs).toBe('12000');
    expect(detail({ parts, durationMs: '9999' }).cloud?.parts[0]?.endMs).toBe('0');
    expect(detail({ parts, startMs: '18446744073709551615' }).startMs).toBe('18446744073709551615');
  });
});

function playback(patch: Partial<PlaybackInput> = {}) {
  return startupEvent({
    ...account,
    kind: 'playback',
    live: false,
    unmetered: true,
    episode: null,
    hasStart: false,
    hasQuality: false,
    hasAudioQuality: false,
    hasLiveQuality: false,
    preferredVideoQualityWifi: '',
    preferredVideoQualityCellular: '',
    preferredVideoQuality: '',
    preferredAudioQuality: '',
    preferredLiveQuality: 400,
    ...patch,
  });
}

describe('B22 · backend command', () => {
  test('live never saves VOD progress and never accepts an episode or VOD quality', () => {
    expect(playback({ live: true, episode: second.id, preferredAudioQuality: 'flac' })).toEqual({
      quality: null,
      audioQuality: null,
      qn: 400,
      epId: null,
      restore: false,
      checkpoints: null,
      reportOnline: false,
    });
    expect(playback({ live: true, hasLiveQuality: true }).qn).toBeNull();
    expect(playback({ live: true, preferredLiveQuality: 0 }).qn).toBeNull();
  });
  test('local history, explicit starts and opt-in online heartbeat', () => {
    expect(playback()).toMatchObject({
      restore: true,
      checkpoints: { minAutomaticMs: 1001, intervalMs: 15000 },
      reportOnline: true,
      qn: null,
    });
    expect(playback({ hasStart: true, episode: second.id })).toMatchObject({
      epId: second.id,
      restore: false,
      checkpoints: { minAutomaticMs: 1001, intervalMs: 15000 },
    });
    expect(playback({ resumePlayback: false })).toMatchObject({
      restore: false,
      reportOnline: true,
    });
    for (const patch of [{ authenticated: false }, { syncCloudHistory: false }]) {
      expect(playback(patch)).toMatchObject({
        checkpoints: { minAutomaticMs: 1001, intervalMs: 15000 },
        reportOnline: false,
      });
    }
  });
  test('absent settings allow sync but require an explicit resume preference', () => {
    const defaults = { syncCloudHistory: null, resumePlayback: null };
    expect(playback(defaults)).toMatchObject({ restore: false, reportOnline: true });
    expect(detail(defaults)).toMatchObject({ autoResume: false, panelCloud: true, cloud: null });
    expect(detail({ ...defaults, resumePlayback: true }).cloud).not.toBeNull();
  });
  test('metered, Wi-Fi, legacy preference and manual quality', () => {
    expect(playback().quality).toBe(120);
    expect(playback({ unmetered: false, preferredVideoQuality: 'highest' }).quality).toBe(64);
    expect(
      playback({ preferredVideoQualityWifi: 'auto', preferredVideoQuality: '1080p60' }).quality,
    ).toBe(116);
    expect(
      playback({ preferredVideoQualityWifi: '1080p+', preferredVideoQuality: '720p' }).quality,
    ).toBe(112);
    expect(playback({ unmetered: false, preferredVideoQualityCellular: '480p' }).quality).toBe(32);
    expect(
      playback({ hasQuality: true, hasAudioQuality: true, preferredAudioQuality: 'high' }),
    ).toMatchObject({ quality: null, audioQuality: null });
    for (const [key, code] of Object.entries({
      flac: 30251,
      high: 30280,
      standard: 30232,
      auto: null,
    })) {
      expect(playback({ preferredAudioQuality: key }).audioQuality).toBe(code);
    }
  });
});
