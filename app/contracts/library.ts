/**
 * Shared read-only media item contracts for personal library domains
 * (`Favorites`, `History`, and `WatchLater`).
 *
 * Security & architecture invariants:
 * - Zero raw proxy URLs, filesystem paths, cookies, tokens, headers, or credentials.
 * - All covers/posters pass through `MediaImageStore` as opaque `"m:N"` keys.
 * - All 64-bit entity IDs are serialized as strings and required for mutating intents.
 */

export type LibraryBusinessKind = 'archive' | 'pgc' | 'live' | 'article';

export interface LibraryVideoItemProjection {
  readonly index: number;
  readonly id: string;
  readonly mediaKey: string;
  readonly coverAsset: string;
  readonly title: string;
  readonly author: string;
  readonly authorId: string;
  readonly canOpenAuthor: boolean;
  readonly durationMs: number;
  readonly positionMs: number;
  readonly playCount: number;
  readonly watchedAtMs: number;
  readonly order: number;
  readonly business: LibraryBusinessKind;
  readonly badge: string;
  readonly showTitle: string;
  readonly watched: boolean;
  readonly unavailable: boolean;
  readonly liveOnline: boolean;
  readonly canOpen: boolean;
  readonly canPlay: boolean;
  readonly canOrganize: boolean;
  readonly hasMenu: boolean;
  readonly canRemove: boolean;
}
