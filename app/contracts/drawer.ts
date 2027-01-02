/**
 * Pure read-only contracts for PlayerDrawerHost, TrackPanel, DownloadDrawer, and ExtensionDrawer.
 * Replaces legacy `src/drawer.rs`, `src/drawer_extensions.rs`, and `src/tracks/panel.rs`.
 */

import type { StageRectTuple } from './player';
import type { PluginDetailProjection, PluginsCatalogProjection } from './plugins';
import type {
  TrackChoiceItem,
  TrackCueLineItem,
  TrackLoadStatus,
  TracksPanelProjection,
  WatchChapterItem,
} from './tracks';
import type {
  EpisodeListTabId,
  WatchEpisodeItem,
  WatchPartItem,
  WatchQueueItem,
  WatchSeasonOption,
  WatchSectionOption,
} from './watch';

export type { TrackChoiceItem, TrackCueLineItem, TrackLoadStatus, TracksPanelProjection };

export type DrawerSectionId =
  | 'hub'
  | 'quality'
  | 'line'
  | 'audio'
  | 'speed'
  | 'sleep'
  | 'plugins'
  | 'display'
  | 'info'
  | 'queue'
  | 'loop'
  | 'subtitles'
  | 'danmaku'
  | 'download'
  | 'extension';

export interface BookmarkItem {
  readonly id: string;
  readonly positionMs: number;
  readonly label: string;
}

export interface AudioSceneItem {
  readonly id: string;
  readonly name: string;
  readonly nodeCount: number;
  readonly active: boolean;
}

export interface ActivePluginNodeItem {
  readonly id: string;
  readonly name: string;
  readonly index: number;
}

export interface DownloadCandidateItem {
  readonly id: string;
  readonly partId: string;
  readonly videoId: string;
  readonly title: string;
  readonly durationMs: number;
  readonly current: boolean;
  readonly videoStatus: string;
  readonly audioStatus: string;
}

export interface DrawerMediaInfo {
  readonly offline: boolean;
  readonly live: boolean;
  readonly audioOnly: boolean;
  readonly audioFocus: boolean;
  readonly quality: number;
  readonly qualityLabel: string;
  readonly audioQuality: number;
  readonly audioCodec: string;
  readonly videoCodec: string;
  readonly width: number;
  readonly height: number;
  readonly fps: number;
  readonly lineLabel: string;
  readonly hires: boolean;
  readonly flacFallback: boolean;
  readonly activeChainNames: readonly string[];
}

export interface PlayerDrawerProjection {
  readonly open: boolean;
  readonly section: DrawerSectionId;
  readonly fromHub: boolean;
  readonly live: boolean;
  readonly fullscreen: boolean;
  readonly embedded: boolean;
  readonly viewportWidth?: number;
  readonly viewportHeight?: number;
  readonly dockedRight: boolean;
  readonly split: boolean;
  /** Host has an anchor for a live selector. Presentation is resolved against the current viewport. */
  readonly livePopup: boolean;
  readonly stageRect: StageRectTuple;
  readonly anchorRect?: StageRectTuple | null | undefined;
  readonly pending: boolean;
  readonly authenticated: boolean;
  readonly coarse: boolean;
  readonly positionMs: number;
  readonly durationMs: number;
  readonly quality: number;
  readonly qualityLabel: string;
  readonly videoQualities: readonly { readonly id: number; readonly label: string }[];
  readonly audioQuality: number;
  readonly audioQualities: readonly { readonly id: number; readonly label: string }[];
  readonly liveLineIndex: number;
  readonly liveLines: readonly string[];
  readonly speed: number;
  readonly volume: number;
  readonly muted: boolean;
  readonly aspectRatio: 'fit' | 'fill' | '16:9' | '4:3';
  readonly mirrorHorizontal: boolean;
  readonly audioOnly: boolean;
  readonly audioFocus: boolean;
  readonly showDanmaku: boolean;
  readonly showSubtitles: boolean;
  readonly sleepLabel?: string | undefined;
  readonly sleepRemainingMinutes?: number | null | undefined;
  readonly sleepMode: string;
  readonly sleepFading: boolean;
  readonly loopA: number | null;
  readonly loopB: number | null;
  readonly loopCount: number;
  readonly bookmarks: readonly BookmarkItem[];
  readonly bookmarksLoading: boolean;
  readonly bookmarksSaving: boolean;
  readonly bookmarkError: string;
  readonly tracks: TracksPanelProjection;
  readonly mediaInfo: DrawerMediaInfo;
  readonly queue: {
    readonly enabled: boolean;
    readonly ready: boolean;
    readonly updating: boolean;
    readonly resolving: boolean;
    readonly error: string;
    readonly playMode: 'order' | 'single' | 'shuffle';
    readonly autoNext: boolean;
    readonly activeTab?: EpisodeListTabId | undefined;
    readonly availableTabs?: readonly EpisodeListTabId[] | undefined;
    readonly requestedTab?: string | undefined;
    readonly currentIndex: number;
    readonly items: readonly WatchQueueItem[];
    readonly parts: readonly WatchPartItem[];
    readonly episodes: readonly WatchEpisodeItem[];
    readonly seasons: readonly WatchSeasonOption[];
    readonly sections: readonly WatchSectionOption[];
    readonly selectedSectionIndex: number;
    readonly chapters: readonly WatchChapterItem[];
  };
  readonly download: {
    readonly loading: boolean;
    readonly pending: boolean;
    readonly error: string;
    readonly qualities: readonly number[];
    readonly defaultQuality: number;
    readonly candidates: readonly DownloadCandidateItem[];
  };
  readonly plugins: {
    readonly loaded: boolean;
    readonly capacity: number;
    readonly bypassed: boolean;
    readonly externalEffect: boolean;
    readonly activeCount: number;
    readonly activeNodes: readonly ActivePluginNodeItem[];
    readonly scenes: readonly AudioSceneItem[];
    readonly catalog: PluginsCatalogProjection | null;
    readonly selectedExtensionId: string;
    readonly extensionDetail: PluginDetailProjection | null;
  };
}

/** The native payload carries viewport and media facts. Layout and display labels are store outputs. */
export type DrawerFacts = Omit<
  PlayerDrawerProjection,
  'embedded' | 'dockedRight' | 'split' | 'livePopup' | 'mediaInfo'
> & {
  readonly viewportWidth: number;
  readonly mediaInfo: Omit<DrawerMediaInfo, 'lineLabel' | 'hires'>;
};
