import { describe, expect, test } from 'bun:test';
import {
  chunkIntoRows,
  clamp,
  clamp01,
  quantizeDp,
  readPageFrame,
  sameArrayBy,
  sameStringList,
  sanitizeCount,
  sanitizeNonNegative,
  type PageFrame,
} from './collections';
import {
  classifyDownloadError,
  computeHistoryDateBucket,
  extractWeeklySpan,
  formatBinaryBytes,
  formatCount,
  formatDecimalBytes,
  formatDownloadError,
  formatDownloadMeta,
  formatDownloadQualityLabel,
  formatDurationMs,
  formatDurationSeconds,
  formatHistoryTime,
  formatPlayCount,
  formatPublishDate,
  formatQuotaBytes,
  formatRelativeTime,
  formatWeekdayLabel,
} from './format';

const GB = 1024 ** 3;
const TB = 1024 ** 4;

describe('app/utils/format', () => {
  test('formatDecimalBytes formats 1000-based storage labels accurately', () => {
    expect(formatDecimalBytes(0)).toBe('0 KB');
    expect(formatDecimalBytes(-500)).toBe('0 KB');
    expect(formatDecimalBytes(Number.NaN)).toBe('0 KB');
    expect(formatDecimalBytes(499)).toBe('0 KB');
    expect(formatDecimalBytes(500)).toBe('1 KB');
    expect(formatDecimalBytes(999_499)).toBe('999 KB');
    expect(formatDecimalBytes(999_500)).toBe('1000 KB');
    expect(formatDecimalBytes(1_000_000)).toBe('1.0 MB');
    expect(formatDecimalBytes(1_550_000)).toBe('1.6 MB');
    expect(formatDecimalBytes(999_999_999)).toBe('1000.0 MB');
    expect(formatDecimalBytes(1_000_000_000)).toBe('1.00 GB');
    expect(formatDecimalBytes(2_345_000_000)).toBe('2.35 GB');
  });

  test('formatBinaryBytes formats 1024-based half-up storage labels accurately', () => {
    expect(formatBinaryBytes(0)).toBe('0 B');
    expect(formatBinaryBytes(-10)).toBe('0 B');
    expect(formatBinaryBytes(Number.NaN)).toBe('0 B');
    expect(formatBinaryBytes(512)).toBe('512 B');
    expect(formatBinaryBytes(1023)).toBe('1023 B');
    expect(formatBinaryBytes(1024)).toBe('1 KB');
    expect(formatBinaryBytes(1536)).toBe('2 KB');
    expect(formatBinaryBytes(1024 * 1024)).toBe('1.0 MB');
    expect(formatBinaryBytes(Math.floor(1.55 * 1024 * 1024))).toBe('1.5 MB');
    expect(formatBinaryBytes(Math.ceil(1.55 * 1024 * 1024))).toBe('1.6 MB');
    expect(formatBinaryBytes(GB + GB / 4)).toBe('1.25 GB');
    expect(formatBinaryBytes(2 * TB)).toBe('2.00 TB');
  });

  test('formatQuotaBytes formats whole GiB cleanly and falls back to binary bytes', () => {
    expect(formatQuotaBytes(GB)).toBe('1 GB');
    expect(formatQuotaBytes(2 * GB)).toBe('2 GB');
    expect(formatQuotaBytes(20 * GB)).toBe('20 GB');
    expect(formatQuotaBytes(Math.floor(1.5 * GB))).toBe('1.50 GB');
    expect(formatQuotaBytes(512 * 1024 * 1024)).toBe('512.0 MB');
    expect(formatQuotaBytes(0)).toBe('0 B');
    expect(formatQuotaBytes(-GB)).toBe('0 B');
  });

  test('formatDurationMs and formatDurationSeconds cover standard, compactHour, and edge cases', () => {
    expect(formatDurationMs(0)).toBe('00:00');
    expect(formatDurationMs(-5000)).toBe('00:00');
    expect(formatDurationMs(Number.NaN)).toBe('00:00');
    expect(formatDurationMs(500)).toBe('00:00');
    expect(formatDurationMs(65_000)).toBe('01:05');
    expect(formatDurationMs(3_599_000)).toBe('59:59');
    expect(formatDurationMs(3_600_000)).toBe('1:00:00');
    expect(formatDurationMs(3_600_000, { compactHour: true })).toBe('60:00');
    expect(formatDurationMs(3_661_000)).toBe('1:01:01');
    expect(formatDurationMs(3_661_000, { compactHour: true })).toBe('61:01');

    expect(formatDurationSeconds(null)).toBe('');
    expect(formatDurationSeconds(undefined)).toBe('');
    expect(formatDurationSeconds(Number.NaN)).toBe('');
    expect(formatDurationSeconds(-1)).toBe('');
    expect(formatDurationSeconds(0)).toBe('00:00');
    expect(formatDurationSeconds(65)).toBe('01:05');
    expect(formatDurationSeconds(754)).toBe('12:34');
    expect(formatDurationSeconds(3661)).toBe('1:01:01');
  });

  test('formatCount and formatPlayCount cover VideoCard, Cloud, and WatchLater formatting', () => {
    expect(formatCount(null)).toBe('');
    expect(formatCount(undefined)).toBe('');
    expect(formatCount(Number.NaN)).toBe('');
    expect(formatCount(-5)).toBe('');
    expect(formatCount(0)).toBe('0');
    expect(formatCount(9999)).toBe('9999');
    expect(formatCount(10_000)).toBe('1.0万');
    expect(formatCount(10_000, { trimZero: true })).toBe('1万');
    expect(formatCount(10_499)).toBe('1.0万');
    expect(formatCount(10_500)).toBe('1.1万');
    expect(formatCount(1_257_000)).toBe('125.7万');
    expect(formatCount(100_000_000)).toBe('1.0亿');
    expect(formatCount(100_000_000, { trimZero: true })).toBe('1亿');
    expect(formatCount(120_000_000)).toBe('1.2亿');

    // VideoCard default
    expect(formatPlayCount(0)).toBe('0');
    expect(formatPlayCount(10_000)).toBe('1.0万');
    expect(formatPlayCount(null)).toBe('');

    // Cloud favorites (`withUnit: true`)
    expect(formatPlayCount(0, { withUnit: true })).toBe('0播放');
    expect(formatPlayCount(10_000, { withUnit: true })).toBe('1.0万播放');

    // WatchLater (`withUnit: true, trimZero: true, emptyOnZero: true`)
    const laterOpts = { withUnit: true, trimZero: true, emptyOnZero: true } as const;
    expect(formatPlayCount(0, laterOpts)).toBe('');
    expect(formatPlayCount(500, laterOpts)).toBe('500播放');
    expect(formatPlayCount(10_000, laterOpts)).toBe('1万播放');
    expect(formatPlayCount(12_500, laterOpts)).toBe('1.3万播放');
    expect(formatPlayCount(100_000_000, laterOpts)).toBe('1亿播放');
  });

  test('formatPublishDate formats same-year MM-DD and cross-year YY-MM-DD', () => {
    const now = new Date(2026, 6, 15, 12, 0, 0);
    const sameYearSec = Math.floor(new Date(2026, 4, 9, 8, 30, 0).getTime() / 1000);
    const crossYearSec = Math.floor(new Date(2024, 11, 3, 18, 0, 0).getTime() / 1000);

    expect(formatPublishDate(sameYearSec, now)).toBe('05-09');
    expect(formatPublishDate(sameYearSec * 1000, now)).toBe('05-09');
    expect(formatPublishDate(crossYearSec, now)).toBe('24-12-03');
    expect(formatPublishDate(0, now)).toBe('');
    expect(formatPublishDate(-100, now)).toBe('');
    expect(formatPublishDate(null, now)).toBe('');
    expect(formatPublishDate(undefined, now)).toBe('');
  });

  test('formatRelativeTime formats relative timestamps accurately', () => {
    const now = new Date(2026, 5, 20, 14, 30, 0);
    const nowMs = now.getTime();

    expect(formatRelativeTime(0, nowMs)).toBe('');
    expect(formatRelativeTime(null, nowMs)).toBe('');
    expect(formatRelativeTime(undefined, nowMs)).toBe('');
    expect(formatRelativeTime(nowMs + 10_000, nowMs)).toBe('刚刚');
    expect(formatRelativeTime(nowMs - 59_000, nowMs)).toBe('刚刚');
    expect(formatRelativeTime(Math.floor((nowMs - 60_000) / 1000), nowMs)).toBe('1分钟前');
    expect(formatRelativeTime(nowMs - 3_599_000, nowMs)).toBe('59分钟前');
    expect(formatRelativeTime(nowMs - 3_600_000, nowMs)).toBe('1小时前');
    expect(formatRelativeTime(nowMs - 86_399_000, nowMs)).toBe('23小时前');
    expect(formatRelativeTime(nowMs - 86_400_000, nowMs)).toBe('1天前');
    expect(formatRelativeTime(nowMs - 604_799_000, nowMs)).toBe('6天前');

    const older = new Date(2026, 5, 10, 9, 0, 0);
    expect(formatRelativeTime(older.getTime(), nowMs)).toBe('2026-06-10');
  });

  test('formatHistoryTime and computeHistoryDateBucket format history timestamps and buckets', () => {
    const now = new Date(2026, 4, 15, 20, 0, 0);
    const todayTs = Math.floor(new Date(2026, 4, 15, 9, 5, 0).getTime() / 1000);
    const yesterdayTs = Math.floor(new Date(2026, 4, 14, 23, 45, 0).getTime() / 1000);
    const twoDaysTs = Math.floor(new Date(2026, 4, 13, 12, 0, 0).getTime() / 1000);
    const sixDaysTs = Math.floor(new Date(2026, 4, 9, 12, 0, 0).getTime() / 1000);
    const sevenDaysTs = Math.floor(new Date(2026, 4, 8, 12, 0, 0).getTime() / 1000);

    expect(formatHistoryTime(0, false, now)).toBe('');
    expect(formatHistoryTime(null, false, now)).toBe('');
    expect(formatHistoryTime(todayTs, false, now)).toBe('09:05');
    expect(formatHistoryTime(todayTs * 1000, false, now)).toBe('09:05');
    expect(formatHistoryTime(todayTs, true, now)).toBe('05-15');
    expect(formatHistoryTime(yesterdayTs, false, now)).toBe('昨天 23:45');
    expect(formatHistoryTime(yesterdayTs, true, now)).toBe('05-14');
    expect(formatHistoryTime(twoDaysTs, false, now)).toBe('05-13');

    expect(computeHistoryDateBucket(todayTs, now)).toBe(0);
    expect(computeHistoryDateBucket(yesterdayTs, now)).toBe(1);
    expect(computeHistoryDateBucket(twoDaysTs, now)).toBe(2);
    expect(computeHistoryDateBucket(sixDaysTs, now)).toBe(2);
    expect(computeHistoryDateBucket(sevenDaysTs, now)).toBe(3);
    expect(computeHistoryDateBucket(0, now)).toBe(3);
    expect(computeHistoryDateBucket(null, now)).toBe(3);
  });

  test('formatWeekdayLabel and extractWeeklySpan match Rust projections', () => {
    expect(formatWeekdayLabel(3, true)).toBe('今天');
    expect(formatWeekdayLabel(1, false)).toBe('周一');
    expect(formatWeekdayLabel(2, false)).toBe('周二');
    expect(formatWeekdayLabel(3, false)).toBe('周三');
    expect(formatWeekdayLabel(4, false)).toBe('周四');
    expect(formatWeekdayLabel(5, false)).toBe('周五');
    expect(formatWeekdayLabel(6, false)).toBe('周六');
    expect(formatWeekdayLabel(7, false)).toBe('周日');
    expect(formatWeekdayLabel(0, false)).toBe('');
    expect(formatWeekdayLabel(8, false)).toBe('');
    expect(formatWeekdayLabel(2.5, false)).toBe('');

    expect(extractWeeklySpan('第 260 期 03.01 - 03.07')).toBe('03.01 - 03.07');
    expect(extractWeeklySpan('每周必看(12.24-12.30)')).toBe('12.24 - 12.30');
    expect(extractWeeklySpan('暂无日期')).toBe('');
  });

  test('classifyDownloadError classifies raw API codes, HTTP statuses, and sanitized messages in TS', () => {
    // Auth codes
    expect(classifyDownloadError(-101, null, '账号未登录')).toEqual({
      kind: 'auth',
      message: null,
    });
    expect(classifyDownloadError(-401, null, null)).toEqual({ kind: 'auth', message: null });

    // Rate limit codes & HTTP statuses
    expect(classifyDownloadError(-352, null, null)).toEqual({ kind: 'rateLimit', message: null });
    expect(classifyDownloadError(-412, null, null)).toEqual({ kind: 'rateLimit', message: null });
    expect(classifyDownloadError(-799, null, null)).toEqual({ kind: 'rateLimit', message: null });
    expect(classifyDownloadError(null, 412, null)).toEqual({ kind: 'rateLimit', message: null });
    expect(classifyDownloadError(null, 429, 'Too Many Requests')).toEqual({
      kind: 'rateLimit',
      message: null,
    });

    // Not found code & message marker
    expect(classifyDownloadError(-404, null, null)).toEqual({ kind: 'notFound', message: null });
    expect(classifyDownloadError(null, null, '啥都木有')).toEqual({
      kind: 'notFound',
      message: null,
    });

    // Safe user-facing Chinese message
    expect(classifyDownloadError(null, null, '磁盘空间不足')).toEqual({
      kind: 'message',
      message: '磁盘空间不足',
    });

    // Technical / sensitive / non-Chinese messages fall back to interrupted
    expect(classifyDownloadError(null, null, 'https://example.com 失败')).toEqual({
      kind: 'interrupted',
      message: null,
    });
    expect(classifyDownloadError(null, null, 'http 500 内部错误')).toEqual({
      kind: 'interrupted',
      message: null,
    });
    expect(classifyDownloadError(null, null, 'SESSDATA 已失效')).toEqual({
      kind: 'interrupted',
      message: null,
    });
    expect(classifyDownloadError(null, null, 'network timeout')).toEqual({
      kind: 'interrupted',
      message: null,
    });
    expect(classifyDownloadError(null, null, null)).toEqual({
      kind: 'interrupted',
      message: null,
    });
  });

  test('formatDownloadError, formatDownloadQualityLabel, and formatDownloadMeta format download metadata', () => {
    expect(formatDownloadError('auth')).toBe('请先登录 B 站账号');
    expect(formatDownloadError('rateLimit')).toBe('请求过于频繁或触发安全校验，请稍后再试');
    expect(formatDownloadError('notFound')).toBe('内容已不存在或已被删除');
    expect(formatDownloadError('message', '磁盘空间不足')).toBe('磁盘空间不足');
    expect(formatDownloadError('message', '   ')).toBe('下载中断');
    expect(formatDownloadError('message', null)).toBe('下载中断');
    expect(formatDownloadError('interrupted')).toBe('下载中断');
    expect(formatDownloadError(undefined)).toBe('下载中断');

    expect(formatDownloadQualityLabel('audio', 120, '4K')).toBe('仅音频');
    expect(formatDownloadQualityLabel('video', 80, '自定义画质')).toBe('自定义画质');
    expect(formatDownloadQualityLabel('video', 120)).toBe('4K');
    expect(formatDownloadQualityLabel('video', 116)).toBe('1080P60');
    expect(formatDownloadQualityLabel('video', 80)).toBe('1080P');
    expect(formatDownloadQualityLabel('video', 64)).toBe('720P');
    expect(formatDownloadQualityLabel('video', 32)).toBe('480P');
    expect(formatDownloadQualityLabel('video', 16)).toBe('16P');
    expect(formatDownloadQualityLabel('video', 0)).toBe('视频');

    expect(
      formatDownloadMeta({
        status: 'downloading',
        downloadedBytes: 1,
        totalBytes: 8,
        quality: 116,
        speedBytesPerSec: 1_048_576,
      }),
    ).toEqual({
      text: '13% · 1.0 MB/s · 1080P60',
      progress: 0.13,
    });

    expect(
      formatDownloadMeta({
        status: 'downloading',
        downloadedBytes: 0,
        totalBytes: 100,
        quality: 80,
        speedBytesPerSec: 0,
      }),
    ).toEqual({
      text: '0% · 准备中 · 1080P',
      progress: 0,
    });

    expect(
      formatDownloadMeta({
        status: 'completed',
        mode: 'audio',
        totalBytes: 0,
        downloadedBytes: 1_048_576,
      }),
    ).toEqual({
      text: '离线音频 · 1.0 MB',
      progress: 0,
    });

    expect(
      formatDownloadMeta({
        status: 'completed',
        mode: 'video',
        quality: 80,
        totalBytes: 5 * 1024 * 1024,
        downloadedBytes: 5 * 1024 * 1024,
      }),
    ).toEqual({
      text: '离线可用 · 1080P · 5.0 MB',
      progress: 1,
    });

    expect(
      formatDownloadMeta({
        status: 'paused',
        quality: 64,
        totalBytes: 200,
        downloadedBytes: 50,
      }),
    ).toEqual({
      text: '已暂停 · 25% · 720P',
      progress: 0.25,
    });

    expect(
      formatDownloadMeta({
        status: 'queued',
        quality: 120,
        totalBytes: 0,
        downloadedBytes: 0,
      }),
    ).toEqual({
      text: '等待下载 · 4K',
      progress: 0,
    });

    expect(
      formatDownloadMeta({
        status: 'failed',
        totalBytes: 100,
        downloadedBytes: 40,
        errorKind: 'auth',
      }),
    ).toEqual({
      text: '请先登录 B 站账号',
      progress: 0.4,
    });
  });
});

describe('app/utils/collections', () => {
  test('clamp, clamp01, quantizeDp, sanitizeNonNegative, and sanitizeCount', () => {
    expect(clamp(5, 0, 10)).toBe(5);
    expect(clamp(-3, 0, 10)).toBe(0);
    expect(clamp(99, 0, 10)).toBe(10);
    expect(clamp(Number.NaN, 2, 10)).toBe(2);

    expect(clamp01(-0.5)).toBe(0);
    expect(clamp01(0.42)).toBe(0.42);
    expect(clamp01(1.5)).toBe(1);
    expect(clamp01(Number.NaN)).toBe(0);

    expect(quantizeDp(10.5)).toBe(10.5);
    expect(quantizeDp(10 + 1 / 128)).toBe(10);
    expect(quantizeDp(10 + 3 / 64)).toBe(10 + 3 / 64);
    expect(quantizeDp(Number.NaN)).toBe(0);
    expect(quantizeDp(Number.POSITIVE_INFINITY)).toBe(0);

    expect(sanitizeNonNegative(undefined)).toBe(0);
    expect(sanitizeNonNegative(undefined, 12)).toBe(12);
    expect(sanitizeNonNegative(Number.NaN, 8)).toBe(8);
    expect(sanitizeNonNegative(-5)).toBe(0);
    expect(sanitizeNonNegative(42.5)).toBe(42.5);

    expect(sanitizeCount(undefined)).toBe(0);
    expect(sanitizeCount(Number.NaN)).toBe(0);
    expect(sanitizeCount(-4)).toBe(0);
    expect(sanitizeCount(7.9)).toBe(7);
  });

  test('sameStringList, sameArrayBy, and chunkIntoRows', () => {
    const arr = ['a', 'b'];
    expect(sameStringList(arr, arr)).toBe(true);
    expect(sameStringList(['a', 'b'], ['a', 'b'])).toBe(true);
    expect(sameStringList(['a', 'b'], ['a', 'c'])).toBe(false);
    expect(sameStringList(['a'], ['a', 'b'])).toBe(false);

    expect(
      sameArrayBy([{ id: 1 }, { id: 2 }], [{ id: 1 }, { id: 2 }], (l, r) => l.id === r.id),
    ).toBe(true);
    expect(
      sameArrayBy([{ id: 1 }, { id: 2 }], [{ id: 1 }, { id: 3 }], (l, r) => l.id === r.id),
    ).toBe(false);
    expect(sameArrayBy([{ id: 1 }], [], (l, r) => l.id === r.id)).toBe(false);

    expect(chunkIntoRows([], 3)).toEqual([]);
    expect(chunkIntoRows([1, 2, 3, 4, 5], 2)).toEqual([[1, 2], [3, 4], [5]]);
    expect(chunkIntoRows([1, 2, 3], 0)).toEqual([[1], [2], [3]]);
    expect(chunkIntoRows([1, 2, 3], Number.NaN)).toEqual([[1], [2], [3]]);
  });

  test('readPageFrame returns host snapshot frame verbatim and derives responsive fallback frame', () => {
    const hostFrame: PageFrame = {
      x: 84,
      y: 24,
      width: 1000,
      height: 700,
      top: 24,
      bottom: 88,
    };
    expect(
      readPageFrame({
        snapshot: { frame: hostFrame },
        w: 1200,
        h: 800,
        top: 16,
        bottom: 12,
        mini: 72,
      }),
    ).toEqual(hostFrame);

    // Narrow fallback (<= 750 -> edgeMargin 16)
    expect(
      readPageFrame({
        w: 390,
        h: 844,
        top: 44,
        bottom: 34,
        mini: 72,
      }),
    ).toEqual({
      x: 16,
      y: 44,
      width: 358,
      height: 800,
      top: 44,
      bottom: 106,
    });

    // Tablet fallback (751..1279 -> edgeMargin 24) + safe insets
    expect(
      readPageFrame({
        w: 1024,
        h: 768,
        top: 20,
        bottom: 16,
        mini: 0,
        safeLeft: 10,
        safeRight: 6,
      }),
    ).toEqual({
      x: 34,
      y: 20,
      width: 960,
      height: 748,
      top: 20,
      bottom: 16,
    });

    // Wide fallback (>= 1280 -> edgeMargin 32)
    expect(
      readPageFrame({
        w: 1440,
        h: 900,
        top: 0,
        bottom: 0,
        mini: 0,
      }),
    ).toEqual({
      x: 32,
      y: 0,
      width: 1376,
      height: 900,
      top: 0,
      bottom: 0,
    });
  });
});
