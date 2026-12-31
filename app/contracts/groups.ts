/**
 * Read-only projection contract for following `Groups` management
 * (group list, member list, and user tag assignment).
 */

import type { LoadIssue, PageFrame } from './page';
import type { SpaceRelationUser } from './space';

export type GroupsMode = 'list' | 'members' | 'assignment';

export interface FollowGroupItem {
  readonly tagId: string;
  readonly name: string;
  readonly count: number;
  readonly tip: string;
  readonly editable: boolean;
}

export interface GroupsProjection {
  readonly frame: PageFrame;
  readonly authenticated: boolean;
  readonly mode: GroupsMode;
  readonly targetMid: string;
  readonly targetName: string;
  readonly matchingGroup: boolean;
  readonly tagId: string;
  readonly groupName: string;
  readonly total: number;
  readonly tags: readonly FollowGroupItem[];
  readonly storedTagIds: readonly string[];
  readonly members: readonly SpaceRelationUser[];
  readonly loading: boolean;
  readonly pending: boolean;
  readonly appending: boolean;
  readonly hasMore: boolean;
  readonly issues: readonly LoadIssue[];
}
