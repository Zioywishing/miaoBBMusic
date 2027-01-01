/**
 * Shared domain contracts for community posts, rich text sources, inline emotes,
 * and media attachments consumed across `Following`, `Space`, `Dynamic`, `Article`,
 * and `Comments`.
 */

export interface ImageItemProjection {
  readonly assetKey: string;
  readonly width: number;
  readonly height: number;
  readonly caption?: string | undefined;
}

export interface EmoteItemProjection {
  readonly text: string;
  readonly assetKey: string;
  readonly size: number;
  readonly isText?: boolean | undefined;
}

export interface RichTextSourceProjection {
  readonly text: string;
  readonly emotes?: readonly EmoteItemProjection[] | undefined;
  readonly mentions?: Readonly<Record<string, string>> | undefined;
}

export type DynamicAttachmentProjection =
  | {
      readonly kind: 'video';
      readonly videoId: string;
      readonly aid?: number | null | undefined;
      readonly title: string;
      readonly coverAsset: string;
      readonly durationMs: number;
      readonly playCount: number;
      readonly danmakuCount?: number | undefined;
      readonly authorName: string;
      readonly authorId: string;
    }
  | {
      readonly kind: 'live';
      readonly roomId: string;
      readonly title: string;
      readonly coverAsset: string;
      readonly uname: string;
      readonly areaName: string;
      readonly online: number;
      readonly liveStatus: number;
    }
  | {
      readonly kind: 'pgc';
      readonly epId: string;
      readonly seasonId: string;
      readonly title: string;
      readonly coverAsset: string;
      readonly badge: string;
      readonly subTitle: string;
    };

export interface DynamicOrigProjection {
  readonly deleted: boolean;
  readonly deletedReason: string;
  readonly id: string;
  readonly authorMid: string;
  readonly authorName: string;
  readonly text: string;
  readonly emotes: readonly EmoteItemProjection[];
  readonly mentions: Readonly<Record<string, string>>;
  readonly images: readonly ImageItemProjection[];
  readonly attachments: readonly DynamicAttachmentProjection[];
}

export interface DynamicPostProjection {
  readonly id: string;
  readonly kind: string;
  readonly title: string;
  readonly authorMid: string;
  readonly authorName: string;
  readonly authorAvatarAsset: string;
  readonly pubTimeLabel: string;
  readonly pubTs: number;
  readonly text: string;
  readonly emotes: readonly EmoteItemProjection[];
  readonly mentions: Readonly<Record<string, string>>;
  readonly hasFullArticle: boolean;
  readonly images: readonly ImageItemProjection[];
  readonly attachments: readonly DynamicAttachmentProjection[];
  readonly orig: DynamicOrigProjection | null;
  readonly liked: boolean;
  readonly likeCount: number;
  readonly commentCount: number;
  readonly forwardCount: number;
  readonly canOpenCard: boolean;
  readonly canOpenComments: boolean;
  readonly canLike: boolean;
}
