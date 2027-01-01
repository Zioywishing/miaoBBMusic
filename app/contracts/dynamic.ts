/**
 * Read-only projection contracts for `Dynamic` and `Article` detail pages.
 */

import type {
  DynamicAttachmentProjection,
  DynamicOrigProjection,
  EmoteItemProjection,
} from './community';
import type { DiscussionProjection } from './discussion';
import type { LoadIssue, PageFrame } from './page';

export type ArticleBlockProjection =
  | { readonly kind: 'heading'; readonly text: string }
  | { readonly kind: 'quote'; readonly text: string }
  | { readonly kind: 'list'; readonly ordered: boolean; readonly items: readonly string[] }
  | {
      readonly kind: 'image';
      readonly assetKey: string;
      readonly width: number;
      readonly height: number;
      readonly caption: string;
      readonly galleryIndex: number;
    }
  | { readonly kind: 'code'; readonly content: string }
  | { readonly kind: 'divider' }
  | {
      readonly kind: 'text';
      readonly text: string;
      readonly emotes: readonly EmoteItemProjection[];
      readonly mentions: Readonly<Record<string, string>>;
    };

export interface DynamicDetailProjection {
  readonly frame: PageFrame;
  readonly id: string;
  readonly isArticle: boolean;
  readonly loaded: boolean;
  readonly title: string;
  readonly previewText: string;
  readonly authorMid: string;
  readonly authorName: string;
  readonly authorAvatarAsset: string;
  readonly authorFollowing: boolean | null;
  readonly isAuthorSelf: boolean;
  readonly pubTimeLabel: string;
  readonly likeCount: number;
  readonly liked: boolean;
  readonly commentCount: number;
  readonly forwardCount: number;
  readonly canCopyLink: boolean;
  readonly blocks: readonly ArticleBlockProjection[];
  readonly attachments: readonly DynamicAttachmentProjection[];
  readonly orig: DynamicOrigProjection | null;
  readonly discussion: DiscussionProjection;
  readonly loading: boolean;
  readonly pending: boolean;
  readonly authenticated: boolean;
  readonly issues: readonly LoadIssue[];
}
