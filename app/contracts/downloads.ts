/**
 * Read-only projection contracts for the Downloads domain.
 *
 * Security & architecture invariants:
 * - Zero raw proxy URLs, filesystem paths, cookies, tokens, headers, or credentials.
 * - All covers pass through `MediaImageStore` as opaque `"m:N"` keys.
 * - All 64-bit entity IDs are serialized as strings.
 */

export type DownloadTabId = 'all' | 'completed' | 'active';
export type DownloadStatus = 'completed' | 'downloading' | 'paused' | 'queued' | 'failed';
export type DownloadMode = 'audio' | 'video';
export type DownloadErrorKind = 'auth' | 'rateLimit' | 'notFound' | 'message' | 'interrupted';

export interface DownloadItemProjection {
  readonly id: string;
  readonly videoId: string;
  readonly partId: string;
  readonly title: string;
  readonly partTitle: string;
  readonly coverAsset: string;
  readonly status: DownloadStatus;
  readonly mode: DownloadMode;
  readonly quality: number;
  readonly qualityLabel: string;
  readonly totalBytes: number;
  readonly downloadedBytes: number;
  readonly speedBytesPerSec: number;
  readonly errorCode?: number | null | undefined;
  readonly httpStatus?: number | null | undefined;
  readonly errorMessage?: string | null | undefined;
}

export interface DownloadsProjection {
  readonly known: boolean;
  readonly loading: boolean;
  readonly tab: DownloadTabId;
  readonly totalBytes: number;
  readonly quotaBytes: number;
  readonly coarse: boolean;
  readonly items: readonly DownloadItemProjection[];
}
