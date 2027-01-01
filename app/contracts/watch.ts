/**
 * Pure read-only contracts for VideoDetail & Player reading/episodes/related domain.
 * Zero business logic, zero host paths/URLs/credentials.
 */

import type { DiscussionProjection } from './discussion';
import type { LoadFailure } from './loadFailure';
import type { PageFrame } from './page';
import type { PlayerStageProjection } from './player';
import type { TracksPanelProjection, WatchChapterItem } from './tracks';

export type { WatchChapterItem };

export type WatchTabId = 'comments' | 'queue' | 'related' | 'subtitles';
export type EpisodeListTabId = 'queue' | 'parts' | 'season' | 'chapters';

export interface WatchStaffItem {
  readonly mid: string;
  readonly name: string;
  readonly role: string;
  readonly avatarAsset: string;
}

export interface WatchTagItem {
  readonly id: string;
  readonly name: string;
}

export interface WatchPartItem {
  readonly id: string;
  readonly pageNumber: number;
  readonly title: string;
  readonly durationMs: number;
  readonly active: boolean;
}

export interface WatchEpisodeItem {
  readonly id: string;
  readonly bvid: string;
  readonly aid: number;
  readonly cid: string;
  readonly title: string;
  readonly longTitle: string;
  readonly badge: string;
  readonly durationMs: number;
  readonly coverAsset: string;
  readonly active: boolean;
  readonly disabled: boolean;
}

export interface WatchSeasonOption {
  readonly seasonId: string;
  readonly title: string;
  readonly active: boolean;
}

export interface WatchSectionOption {
  readonly index: number;
  readonly title: string;
  readonly count: number;
  readonly active: boolean;
}

export interface WatchQueueItem {
  readonly index: number;
  readonly videoId: string;
  readonly partId: string;
  readonly title: string;
  readonly authorName: string;
  readonly durationMs: number;
  readonly coverAsset: string;
  readonly current: boolean;
}

export interface WatchRelatedItem {
  readonly index: number;
  readonly videoId: string;
  readonly aid: number;
  readonly title: string;
  readonly authorName: string;
  readonly authorMid: string;
  readonly coverAsset: string;
  readonly durationMs: number;
  readonly viewCount: number;
  readonly pubdateMs: number;
  readonly isFollowed: boolean;
  readonly inWatchLater: boolean | null;
  readonly isAuthorBlocked: boolean | null;
}

export interface WatchAiSummaryOutlinePoint {
  readonly timestampSec: number;
  readonly content: string;
}

export interface WatchAiSummaryOutline {
  readonly title: string;
  readonly timestampSec: number;
  readonly points: readonly WatchAiSummaryOutlinePoint[];
}

export interface WatchAiSummaryProjection {
  readonly available: boolean;
  readonly loading: boolean;
  readonly failed: boolean;
  readonly unsupported: boolean;
  readonly summary: string;
  readonly outlines: readonly WatchAiSummaryOutline[];
}

export interface WatchResumePromptProjection {
  readonly partIndex: number;
  readonly partNumber: number;
  readonly partCount: number;
  readonly positionMs: number;
  readonly samePart: boolean;
  readonly playing: boolean;
}

export interface WatchErrorState {
  readonly kind: 'classroom' | 'region' | 'vip' | 'network';
  readonly retryable: boolean;
}

export interface WatchDetailInfo {
  readonly videoId: string;
  readonly bvid: string;
  readonly aid: number;
  readonly partId: string;
  readonly title: string;
  readonly description: string;
  readonly coverAsset: string;
  readonly authorMid: string;
  readonly authorName: string;
  readonly authorAvatarAsset: string;
  readonly authorFans: number;
  readonly isOwnVideo: boolean;
  readonly isFollowingAuthor: boolean;
  readonly isPgc: boolean;
  readonly seasonId: string;
  readonly episodeId: string;
  readonly seasonType: number;
  readonly pgcOptedIn: boolean;
  readonly pgcFollowStatus: number;
  readonly viewCount: number;
  readonly danmakuCount: number;
  readonly likeCount: number;
  readonly coinCount: number;
  readonly favoriteCount: number;
  readonly shareCount: number;
  readonly pubdateMs: number;
  readonly liked: boolean;
  readonly coined: number;
  readonly saved: boolean;
  readonly inWatchLater: boolean | null;
  readonly isOffline: boolean;
  readonly isPreview: boolean;
  readonly canInteract: boolean;
  readonly staff: readonly WatchStaffItem[];
  readonly tags: readonly WatchTagItem[];
  readonly tagsFailed: boolean;
}

export interface WatchProjection {
  readonly frame: PageFrame;
  readonly route: 'detail' | 'player';
  readonly authenticated: boolean;
  readonly loading: boolean;
  readonly pending: boolean;
  readonly supplemented: boolean;
  readonly attached: boolean;
  readonly fullscreen: boolean;
  readonly pip: boolean;
  readonly coarse: boolean;
  readonly loadFailure: LoadFailure | null;
  readonly failureReason?: string | null | undefined;
  readonly hasFocusComment?: boolean | undefined;
  readonly errorState?: WatchErrorState | null | undefined;
  readonly stage: PlayerStageProjection;
  readonly detail: WatchDetailInfo | null;
  readonly activeTab?: WatchTabId | undefined;
  readonly selectedTab?: string | undefined;
  readonly availableTabs?: readonly WatchTabId[] | undefined;
  readonly resumePrompt: WatchResumePromptProjection | null;
  readonly aiSummary: WatchAiSummaryProjection;
  readonly discussion: DiscussionProjection | null;
  readonly tracks: TracksPanelProjection | null;
  readonly episodes: {
    readonly activeList?: EpisodeListTabId | undefined;
    readonly availableLists?: readonly EpisodeListTabId[] | undefined;
    readonly requestedList?: string | undefined;
    readonly queueEnabled: boolean;
    readonly playMode: 'order' | 'single' | 'shuffle';
    readonly autoNext: boolean;
    readonly currentPartIndex: number;
    readonly currentQueueIndex: number;
    readonly parts: readonly WatchPartItem[];
    readonly episodes: readonly WatchEpisodeItem[];
    readonly seasons: readonly WatchSeasonOption[];
    readonly sections: readonly WatchSectionOption[];
    readonly selectedSectionIndex: number;
    readonly chapters: readonly WatchChapterItem[];
    readonly queueItems: readonly WatchQueueItem[];
  };
  readonly related: {
    readonly loading: boolean;
    readonly failed: boolean;
    readonly items: readonly WatchRelatedItem[];
  };
  readonly showRelated: boolean;
  readonly showSubtitles: boolean;
  readonly showComments: boolean;
  readonly showChapters: boolean;
  readonly currentPositionMs: number;
  readonly initialScrollY: number;
  readonly scrollResetToken: number;
}
