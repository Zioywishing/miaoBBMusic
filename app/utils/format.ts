/**
 * Pure formatting utilities shared across pages and pure UI primitives.
 *
 * Strictly zero store/feature/layout/page/router imports.
 * Aligns 1:1 with host domain projections and `VideoCard.ts` formatting semantics.
 */

import type { DownloadErrorKind } from '../contracts/downloads';

export type { DownloadErrorKind };

const BYTES_PER_GB = 1024 ** 3;
const MS_PER_DAY = 86_400_000;
const BINARY_UNITS = ['B', 'KB', 'MB', 'GB', 'TB'] as const;
const BINARY_PRECISIONS = [0, 0, 1, 2, 2] as const;
const WEEKDAY_LABELS = ['', '周一', '周二', '周三', '周四', '周五', '周六', '周日'] as const;
const WEEKLY_SPAN_RE = /([0-9]{2}\.[0-9]{2})\s*-\s*([0-9]{2}\.[0-9]{2})/;
const HAN_CHAR_RE = /[\u4e00-\u9fff]/;
const DOWNLOAD_TECHNICAL_ERROR_PATTERNS = [
  '://',
  'http ',
  'bilibili returned api code',
  'error:',
  'network error',
  'bilibili transport failed',
  'failed to fetch',
  'load failed',
  'econnrefused',
  'etimedout',
  'aborterror',
  'hls_',
  'media_',
  'unexpected_error',
  'bootstrap_failed',
  'sessdata',
  'cookie',
  'authorization',
] as const;

export interface DownloadErrorClassification {
  readonly kind: DownloadErrorKind;
  readonly message: string | null;
}

export interface FormatDurationMsOptions {
  readonly compactHour?: boolean | undefined;
}

export interface FormatCountOptions {
  readonly trimZero?: boolean | undefined;
}

export interface FormatPlayCountOptions {
  readonly withUnit?: boolean | undefined;
  readonly trimZero?: boolean | undefined;
  readonly emptyOnZero?: boolean | undefined;
}

export interface DownloadMetaInput {
  readonly status: string;
  readonly mode?: string | undefined;
  readonly quality?: number | undefined;
  readonly qualityLabel?: string | undefined;
  readonly totalBytes: number;
  readonly downloadedBytes: number;
  readonly speedBytesPerSec?: number | undefined;
  readonly errorKind?: DownloadErrorKind | string | undefined;
  readonly safeErrorMessage?: string | null | undefined;
}

export interface DownloadMetaResult {
  readonly text: string;
  readonly progress: number;
}

function pad2(n: number): string {
  return n < 10 ? `0${n}` : `${n}`;
}

function normalizeTimestampMs(timestampMsOrSec: number | null | undefined): number | null {
  if (
    timestampMsOrSec === null ||
    timestampMsOrSec === undefined ||
    !Number.isFinite(timestampMsOrSec) ||
    timestampMsOrSec <= 0
  ) {
    return null;
  }
  return timestampMsOrSec < 1_000_000_000_000 ? timestampMsOrSec * 1000 : timestampMsOrSec;
}

function localDayDifference(refDate: Date, targetDate: Date): number {
  const refUtcDay = Date.UTC(refDate.getFullYear(), refDate.getMonth(), refDate.getDate());
  const targetUtcDay = Date.UTC(
    targetDate.getFullYear(),
    targetDate.getMonth(),
    targetDate.getDate(),
  );
  return Math.round((refUtcDay - targetUtcDay) / MS_PER_DAY);
}

/** Formats decimal storage sizes (1000-based) for storage and plugin diagnostics labels. */
export function formatDecimalBytes(bytes: number): string {
  const b = Number.isFinite(bytes) && bytes > 0 ? Math.floor(bytes) : 0;
  if (b < 1_000_000) {
    return `${Math.floor((b + 500) / 1000)} KB`;
  }
  if (b < 1_000_000_000) {
    return `${(b / 1e6).toFixed(1)} MB`;
  }
  return `${(b / 1e9).toFixed(2)} GB`;
}

/** Formats binary storage sizes (1024-based, rounded half-up) for cache and download labels. */
export function formatBinaryBytes(bytes: number): string {
  const safe = Number.isFinite(bytes) && bytes > 0 ? Math.floor(bytes) : 0;
  const value = BigInt(safe);
  let scale = 1n;
  let unit = 0;
  while (unit < 4 && value >= scale * 1024n) {
    scale *= 1024n;
    unit += 1;
  }
  const prec = BINARY_PRECISIONS[unit]!;
  const suffix = BINARY_UNITS[unit]!;
  const factor = 10n ** BigInt(prec);
  const rounded = (value * factor + scale / 2n) / scale;
  const whole = rounded / factor;
  if (prec === 0) {
    return `${whole.toString()} ${suffix}`;
  }
  const frac = (rounded % factor).toString().padStart(prec, '0');
  return `${whole.toString()}.${frac} ${suffix}`;
}

/** Formats storage quota labels: whole GiB values render as `"N GB"`, otherwise binary bytes. */
export function formatQuotaBytes(bytes: number): string {
  if (Number.isFinite(bytes) && bytes > 0) {
    const whole = Math.floor(bytes);
    if (whole === bytes && whole % BYTES_PER_GB === 0) {
      return `${whole / BYTES_PER_GB} GB`;
    }
  }
  return formatBinaryBytes(bytes);
}

/** Formats a duration in milliseconds as `MM:SS`, `H:MM:SS`, or compact `${totalMins}:SS`. */
export function formatDurationMs(ms: number, opts?: FormatDurationMsOptions): string {
  if (!Number.isFinite(ms) || ms <= 0) {
    return '00:00';
  }
  const totalSeconds = Math.floor(ms / 1000);
  const secs = totalSeconds % 60;
  if (totalSeconds >= 3600) {
    if (opts?.compactHour === true) {
      const totalMins = Math.floor(totalSeconds / 60);
      return `${totalMins}:${pad2(secs)}`;
    }
    const hours = Math.floor(totalSeconds / 3600);
    const mins = Math.floor((totalSeconds % 3600) / 60);
    return `${hours}:${pad2(mins)}:${pad2(secs)}`;
  }
  const mins = Math.floor(totalSeconds / 60);
  return `${pad2(mins)}:${pad2(secs)}`;
}

/** Formats a duration in seconds, returning `""` for null/undefined/NaN/negative inputs. */
export function formatDurationSeconds(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds < 0) {
    return '';
  }
  return formatDurationMs(Math.floor(seconds) * 1000);
}

/** Formats Chinese compact counts (`万` / `亿`, rounded to 0.1). */
export function formatCount(n: number | null | undefined, opts?: FormatCountOptions): string {
  if (n === null || n === undefined || !Number.isFinite(n) || n < 0) {
    return '';
  }
  const value = Math.floor(n);
  if (value < 10_000) {
    return `${value}`;
  }
  const isYi = value >= 100_000_000;
  const roundedTenths = isYi
    ? Math.floor((value + 5_000_000) / 10_000_000)
    : Math.floor((value + 500) / 1_000);
  const whole = Math.floor(roundedTenths / 10);
  const frac = roundedTenths % 10;
  const numStr = opts?.trimZero === true && frac === 0 ? `${whole}` : `${whole}.${frac}`;
  return `${numStr}${isYi ? '亿' : '万'}`;
}

/** Formats play counts with optional `"播放"` unit, trailing `.0` trimming, and empty-on-zero mode. */
export function formatPlayCount(
  count: number | null | undefined,
  opts?: FormatPlayCountOptions,
): string {
  if (count === null || count === undefined || !Number.isFinite(count) || count < 0) {
    return '';
  }
  const n = Math.floor(count);
  if (n === 0 && opts?.emptyOnZero === true) {
    return '';
  }
  const base = formatCount(
    n,
    opts?.trimZero !== undefined ? { trimZero: opts.trimZero } : undefined,
  );
  if (base.length === 0) {
    return '';
  }
  return opts?.withUnit === true ? `${base}播放` : base;
}

/** Formats publish timestamps as same-year `MM-DD` or cross-year `YY-MM-DD`. */
export function formatPublishDate(timestampSeconds: number | null | undefined, now?: Date): string {
  const ms = normalizeTimestampMs(timestampSeconds);
  if (ms === null) {
    return '';
  }
  const date = new Date(ms);
  const year = date.getFullYear();
  if (!Number.isFinite(year)) {
    return '';
  }
  const refYear =
    now !== undefined && Number.isFinite(now.getFullYear())
      ? now.getFullYear()
      : new Date().getFullYear();
  const mm = pad2(date.getMonth() + 1);
  const dd = pad2(date.getDate());
  if (year === refYear) {
    return `${mm}-${dd}`;
  }
  const yy = pad2(Math.abs(year) % 100);
  return `${yy}-${mm}-${dd}`;
}

/** Formats relative timestamps for messages and feed metadata. */
export function formatRelativeTime(
  timestampMsOrSec: number | null | undefined,
  nowMs?: number,
): string {
  const ms = normalizeTimestampMs(timestampMsOrSec);
  if (ms === null) {
    return '';
  }
  const date = new Date(ms);
  if (!Number.isFinite(date.getTime())) {
    return '';
  }
  const refMs = nowMs !== undefined && Number.isFinite(nowMs) ? nowMs : Date.now();
  const diffSecs = Math.trunc((refMs - ms) / 1000);
  if (diffSecs <= 59) {
    return '刚刚';
  }
  if (diffSecs <= 3599) {
    return `${Math.floor(diffSecs / 60)}分钟前`;
  }
  if (diffSecs <= 86_399) {
    return `${Math.floor(diffSecs / 3600)}小时前`;
  }
  if (diffSecs <= 604_799) {
    return `${Math.floor(diffSecs / 86_400)}天前`;
  }
  const year = String(date.getFullYear()).padStart(4, '0');
  return `${year}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`;
}

/** Formats history watched-at timestamps (search date vs relative local time). */
export function formatHistoryTime(
  timestampMsOrSec: number | null | undefined,
  searching: boolean,
  now?: Date,
): string {
  const ms = normalizeTimestampMs(timestampMsOrSec);
  if (ms === null) {
    return '';
  }
  const date = new Date(ms);
  if (!Number.isFinite(date.getTime())) {
    return '';
  }
  const mm = pad2(date.getMonth() + 1);
  const dd = pad2(date.getDate());
  if (searching) {
    return `${mm}-${dd}`;
  }
  const ref = now !== undefined && Number.isFinite(now.getTime()) ? now : new Date();
  const dayDiff = localDayDifference(ref, date);
  const hh = pad2(date.getHours());
  const min = pad2(date.getMinutes());
  if (dayDiff <= 0) {
    return `${hh}:${min}`;
  }
  if (dayDiff === 1) {
    return `昨天 ${hh}:${min}`;
  }
  return `${mm}-${dd}`;
}

/** Computes history date bucket (`0` today, `1` yesterday, `2` 2..6 days, `3` older/invalid). */
export function computeHistoryDateBucket(
  timestampMsOrSec: number | null | undefined,
  now?: Date,
): 0 | 1 | 2 | 3 {
  const ms = normalizeTimestampMs(timestampMsOrSec);
  if (ms === null) {
    return 3;
  }
  const date = new Date(ms);
  if (!Number.isFinite(date.getTime())) {
    return 3;
  }
  const ref = now !== undefined && Number.isFinite(now.getTime()) ? now : new Date();
  const dayDiff = localDayDifference(ref, date);
  if (dayDiff <= 0) return 0;
  if (dayDiff === 1) return 1;
  if (dayDiff <= 6) return 2;
  return 3;
}

/** Formats PGC timeline weekday labels (`"今天"` or `"周一"`..`"周日"`). */
export function formatWeekdayLabel(dayOfWeek: number, isToday: boolean): string {
  if (isToday) {
    return '今天';
  }
  if (!Number.isInteger(dayOfWeek) || dayOfWeek < 1 || dayOfWeek > 7) {
    return '';
  }
  return WEEKDAY_LABELS[dayOfWeek] ?? '';
}

/** Extracts `MM.DD - MM.DD` weekly chart span from a weekly issue title. */
export function extractWeeklySpan(name: string): string {
  const match = WEEKLY_SPAN_RE.exec(name);
  return match !== null ? `${match[1]} - ${match[2]}` : '';
}

/** Classifies raw download API error code, HTTP status, and sanitized message into a typed error kind. */
export function classifyDownloadError(
  errorCode?: number | null,
  httpStatus?: number | null,
  errorMessage?: string | null,
): DownloadErrorClassification {
  const trimmed = errorMessage?.trim() ?? '';
  const raw = trimmed.toLowerCase();
  const compact = raw.replace(/\s+/g, '');

  if (
    errorCode === -101 ||
    errorCode === -401 ||
    compact.includes('code-101') ||
    compact.includes('code-401')
  ) {
    return { kind: 'auth', message: null };
  }
  if (
    errorCode === -352 ||
    errorCode === -412 ||
    errorCode === -799 ||
    httpStatus === 412 ||
    httpStatus === 429 ||
    compact.includes('code-352') ||
    compact.includes('code-412') ||
    compact.includes('code-799') ||
    compact.includes('http412') ||
    compact.includes('http429')
  ) {
    return { kind: 'rateLimit', message: null };
  }
  if (errorCode === -404 || trimmed.includes('啥都木有') || compact.includes('code-404')) {
    return { kind: 'notFound', message: null };
  }
  if (
    trimmed.length > 0 &&
    HAN_CHAR_RE.test(trimmed) &&
    !DOWNLOAD_TECHNICAL_ERROR_PATTERNS.some((pat) => raw.includes(pat))
  ) {
    return { kind: 'message', message: trimmed };
  }
  return { kind: 'interrupted', message: null };
}

/** Maps a typed download error kind and optional sanitized message to user-facing copy. */
export function formatDownloadError(
  kind: DownloadErrorKind | string | undefined,
  safeMessage?: string | null,
): string {
  switch (kind) {
    case 'auth':
      return '请先登录 B 站账号';
    case 'rateLimit':
      return '请求过于频繁或触发安全校验，请稍后再试';
    case 'notFound':
      return '内容已不存在或已被删除';
    case 'message': {
      const trimmed = safeMessage?.trim() ?? '';
      return trimmed.length > 0 ? trimmed : '下载中断';
    }
    default:
      return '下载中断';
  }
}

/** Formats download quality label from mode, quality ID, and optional explicit label. */
export function formatDownloadQualityLabel(
  mode: string,
  quality: number,
  qualityLabel?: string,
): string {
  if (mode === 'audio') {
    return '仅音频';
  }
  if (qualityLabel !== undefined && qualityLabel.length > 0) {
    return qualityLabel;
  }
  const q = Number.isFinite(quality) && quality > 0 ? Math.floor(quality) : 0;
  if (q >= 120) return '4K';
  if (q >= 116) return '1080P60';
  if (q >= 80) return '1080P';
  if (q >= 64) return '720P';
  if (q >= 32) return '480P';
  if (q === 0) return '视频';
  return `${q}P`;
}

/** Computes download task metadata text and progress ratio (`0..1`). */
export function formatDownloadMeta(item: DownloadMetaInput): DownloadMetaResult {
  const size =
    Number.isFinite(item.totalBytes) && item.totalBytes > 0 ? Math.floor(item.totalBytes) : 0;
  const used =
    Number.isFinite(item.downloadedBytes) && item.downloadedBytes > 0
      ? Math.floor(item.downloadedBytes)
      : 0;
  const percent = size > 0 ? Math.min(100, Math.round((used / size) * 100)) : 0;
  const audio = item.mode === 'audio';
  const quality = formatDownloadQualityLabel(item.mode ?? '', item.quality ?? 0, item.qualityLabel);

  let text: string;
  switch (item.status) {
    case 'completed': {
      const sizeLabel = formatBinaryBytes(Math.max(size, used));
      text = audio ? `离线音频 · ${sizeLabel}` : `离线可用 · ${quality} · ${sizeLabel}`;
      break;
    }
    case 'paused':
      text = `已暂停 · ${percent}% · ${quality}`;
      break;
    case 'queued':
      text = `等待下载 · ${quality}`;
      break;
    case 'downloading': {
      const speed =
        item.speedBytesPerSec !== undefined &&
        Number.isFinite(item.speedBytesPerSec) &&
        item.speedBytesPerSec > 0
          ? Math.floor(item.speedBytesPerSec)
          : 0;
      const speedLabel = speed > 0 ? `${formatBinaryBytes(speed)}/s` : '准备中';
      text = `${percent}% · ${speedLabel} · ${quality}`;
      break;
    }
    default:
      text = formatDownloadError(item.errorKind, item.safeErrorMessage);
      break;
  }

  return {
    text,
    progress: percent / 100,
  };
}
