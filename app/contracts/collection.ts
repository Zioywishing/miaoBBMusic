/**
 * Read-only projection contract for creator `Collection` / series archive pages.
 */

import type { FeedCardProjection } from './feed';
import type { LoadIssue, PageFrame } from './page';
import type { SpaceProfileProjection } from './space';

export interface CollectionFolderInfo {
  readonly id: string;
  readonly kind: string;
  readonly title: string;
  readonly description: string;
  readonly total: number;
}

export interface CollectionProjection {
  readonly frame: PageFrame;
  readonly mid: string;
  readonly authenticated: boolean;
  readonly isSelf: boolean;
  readonly profile: SpaceProfileProjection | null;
  readonly folder: CollectionFolderInfo;
  readonly episodes: readonly FeedCardProjection[];
  readonly loading: boolean;
  readonly pending: boolean;
  readonly appending: boolean;
  readonly hasMore: boolean;
  readonly issues: readonly LoadIssue[];
}
