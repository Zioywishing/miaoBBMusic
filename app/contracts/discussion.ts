/**
 * Read-only projection contracts for comments, nested reply threads,
 * focused comment lookups, and emote packages.
 */

import type { EmoteItemProjection, ImageItemProjection } from './community';
import type { LoadIssue, PageFrame } from './page';

export type CommentSort = 'hot' | 'time';

export interface CommentReplyPreview {
  readonly rpid: string;
  readonly memberMid: string;
  readonly memberName: string;
  readonly message: string;
  readonly hasPictures: boolean;
}

export interface CommentItemProjection {
  readonly rpid: string;
  readonly memberMid: string;
  readonly memberName: string;
  readonly memberAvatarAsset: string;
  readonly message: string;
  readonly emotes: readonly EmoteItemProjection[];
  readonly mentions: Readonly<Record<string, string>>;
  readonly pictures: readonly ImageItemProjection[];
  readonly ctime: number;
  readonly location: string;
  readonly liked: boolean;
  readonly likeCount: number;
  readonly upLiked: boolean;
  readonly pinned: boolean;
  readonly replyCount: number;
  readonly repliesPreview: readonly CommentReplyPreview[];
  readonly canDelete: boolean;
  readonly isUp?: boolean | undefined;
  readonly memberLevel?: number | undefined;
}

export type DiscussionCommentItem = CommentItemProjection;

export interface FocusedCommentProjection {
  readonly key: string;
  readonly rootRpid: string;
  readonly targetRpid: string;
  readonly loading: boolean;
  readonly error: string | null;
  readonly root: CommentItemProjection | null;
  readonly replies: readonly CommentItemProjection[];
}

export interface CommentThreadProjection {
  readonly rootRpid: string;
  readonly root: CommentItemProjection | null;
  readonly items: readonly CommentItemProjection[];
  readonly total: number;
  readonly loading: boolean;
  readonly hasMore: boolean;
  readonly error: string | null;
  readonly highlightRpid: string;
}

export interface EmotePackageProjection {
  readonly name: string;
  readonly iconAsset: string;
  readonly emotes: readonly EmoteItemProjection[];
}

export interface EmoteCatalogProjection {
  readonly packages: readonly EmotePackageProjection[];
  readonly recent: readonly EmoteItemProjection[];
  readonly loading: boolean;
  readonly error: boolean;
}

export interface AutoReplyTargetProjection {
  readonly seq: number;
  readonly rootRpid: string;
  readonly parentRpid: string;
  readonly replyToName: string;
  readonly quote: string;
}

export interface DiscussionProjection {
  readonly frame: PageFrame;
  readonly targetKey: string;
  readonly authenticated: boolean;
  readonly showCommentBadges: boolean;
  readonly sort: CommentSort;
  readonly total: number;
  readonly closed: boolean;
  readonly commentsError: string | null;
  readonly commentsMoreError: string | null;
  readonly pinned: CommentItemProjection | null;
  readonly items: readonly CommentItemProjection[];
  readonly loading: boolean;
  readonly pending: boolean;
  readonly appending: boolean;
  readonly hasMore: boolean;
  readonly focused: FocusedCommentProjection | null;
  readonly thread: CommentThreadProjection | null;
  readonly emotes: EmoteCatalogProjection;
  readonly postStatus: 'idle' | 'sending' | 'sent' | 'failed';
  readonly postSeq: number;
  readonly autoReply?: AutoReplyTargetProjection | null | undefined;
  readonly issues: readonly LoadIssue[];
}
