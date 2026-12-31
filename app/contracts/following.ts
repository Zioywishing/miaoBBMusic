/**
 * Read-only projection contract for the `Following` community feed page.
 */

import type { DynamicPostProjection } from './community';
import type { FeedCardProjection } from './feed';
import type { LoadIssue, PageFrame } from './page';

export type FollowingFeedType = 'video' | 'all' | 'draw';

export interface PortalCreatorProjection {
  readonly mid: string;
  readonly name: string;
  readonly avatarAsset: string;
  readonly isLive: boolean;
  readonly hasUpdate: boolean;
}

export interface FollowingProjection {
  readonly frame: PageFrame;
  readonly authenticated: boolean;
  readonly authKnown: boolean;
  readonly loginPrompt: boolean;
  readonly portalLoading: boolean;
  readonly feedType: FollowingFeedType;
  readonly hostMid: string;
  readonly creators: readonly PortalCreatorProjection[];
  readonly videos: readonly FeedCardProjection[];
  readonly dynamics: readonly DynamicPostProjection[];
  readonly loading: boolean;
  readonly pending: boolean;
  readonly appending: boolean;
  readonly hasMore: boolean;
  readonly issues: readonly LoadIssue[];
}
