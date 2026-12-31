/**
 * Read-only projection contracts for `Space` creator profiles and embedded/standalone
 * following/followers relations views.
 */

import type { DynamicPostProjection } from './community';
import type { FeedCardProjection } from './feed';
import type { LoadIssue, PageFrame } from './page';

export type SpaceTab =
  | 'videos'
  | 'collections'
  | 'favorites'
  | 'dynamics'
  | 'coins'
  | 'likes'
  | 'followings'
  | 'followers';

export type SpaceOrder = 'pubdate' | 'click' | 'stow';

export interface SpaceProfileProjection {
  readonly mid: string;
  readonly name: string;
  readonly sign: string;
  readonly avatarAsset: string;
  readonly fans: number;
  readonly followingCount: number;
  readonly likeNum: number;
  readonly following: boolean;
}

export interface SpaceFolderItem {
  readonly id: string;
  readonly kind: string;
  readonly title: string;
  readonly description: string;
  readonly coverAsset: string;
  readonly count: number;
  readonly isPrivate: boolean;
}

export interface SpaceRelationUser {
  readonly mid: string;
  readonly name: string;
  readonly sign: string;
  readonly avatarAsset: string;
  readonly following: boolean;
  readonly mutual: boolean;
  readonly isSelf: boolean;
}

export interface SpaceProjection {
  readonly frame: PageFrame;
  readonly mid: string;
  readonly authenticated: boolean;
  readonly isSelf: boolean;
  readonly standalone: boolean;
  readonly tab: SpaceTab;
  readonly order: SpaceOrder;
  readonly keyword: string;
  readonly profile: SpaceProfileProjection | null;
  readonly profileBlocked: boolean | null;
  readonly profileError: string | null;
  readonly feedError: string | null;
  readonly privacyHidden: boolean;
  readonly limitedByPrivacy: boolean;
  readonly videos: readonly FeedCardProjection[];
  readonly dynamics: readonly DynamicPostProjection[];
  readonly folders: readonly SpaceFolderItem[];
  readonly relations: readonly SpaceRelationUser[];
  readonly total: number;
  readonly loading: boolean;
  readonly pending: boolean;
  readonly appending: boolean;
  readonly hasMore: boolean;
  readonly issues: readonly LoadIssue[];
}
