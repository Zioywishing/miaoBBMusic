/**
 * Read-only projection contracts for the History domain (local / cloud).
 */

import type { LibraryVideoItemProjection } from './library';

export type HistoryBusinessId = 'all' | 'archive' | 'pgc' | 'live';

export interface HistoryProjection {
  readonly cloud: boolean;
  readonly authRequired: boolean;
  readonly loading: boolean;
  readonly pending: boolean;
  readonly hasMore: boolean;
  readonly query: string;
  readonly activeBusiness: HistoryBusinessId;
  readonly totalRecords: number;
  readonly paused: boolean;
  readonly shadowError: boolean;
  readonly hasPausedState: boolean;
  readonly items: readonly LibraryVideoItemProjection[];
  readonly coarse: boolean;
  readonly initialScrollY: number;
}
