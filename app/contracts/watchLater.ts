/**
 * Read-only projection contracts for the WatchLater domain.
 */

import type { LibraryVideoItemProjection } from './library';

export interface WatchLaterProjection {
  readonly authRequired: boolean;
  readonly loading: boolean;
  readonly pending: boolean;
  readonly filterPending: boolean;
  readonly totalCount: number;
  readonly items: readonly LibraryVideoItemProjection[];
  readonly coarse: boolean;
  readonly initialScrollY: number;
}
