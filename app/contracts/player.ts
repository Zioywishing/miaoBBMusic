/**
 * Pure read-only contracts for native StageSurface, PlayerControls, and CommandPalette.
 * Zero business logic, zero host paths/URLs/credentials.
 */

export type StageRectTuple = readonly [x: number, y: number, width: number, height: number];

export interface GestureHudProjection {
  readonly native?: boolean;
  readonly mode: 'seek' | 'volume' | 'brightness' | 'doubleTapSeek' | 'doubleTapToggle';
  readonly deltaMs?: number | undefined;
}

export interface AutoNextProjection {
  readonly title: string;
  readonly seconds: number;
}

export interface PlayerQualityOption {
  readonly id: number;
  readonly label: string;
}

export interface PlayerStageProjection {
  readonly tracksWindow?: import('./tracks').TracksWindow | null;
  readonly liveWindow?: import('./danmaku').LiveWindow | null;
  readonly controllerOverlays?: readonly {
    fromMs: number;
    toMs: number;
    text: string;
    kind: string;
    color?: number;
    x?: number;
    y?: number;
  }[];
  readonly active: boolean;
  readonly live: boolean;
  readonly videoReady: boolean;
  readonly paused: boolean;
  readonly ended: boolean;
  readonly loading: boolean;
  readonly waitingReason?: string | undefined;
  readonly error: string | null;
  readonly audioOnly: boolean;
  readonly audioFocus: boolean;
  readonly fullscreen: boolean;
  readonly pip: boolean;
  readonly pipSupported: boolean;
  readonly locked: boolean;
  readonly controlsVisible: boolean;
  readonly drawerOpen: boolean;
  readonly drawerSection?: string;
  readonly controlsEpoch?: number;
  readonly foreground?: boolean;
  readonly gestureKind?: number;
  readonly boostActive: boolean;
  readonly gesturesEnabled: boolean;
  readonly title: string;
  readonly posterAsset: string;
  readonly mediaKey?: string | undefined;
  readonly aspectRatio: 'fit' | 'fill' | '16:9' | '4:3';
  readonly mirrorHorizontal: boolean;
  readonly positionMs: number;
  readonly durationMs: number;
  readonly bufferedMs: number;
  readonly scrubMs: number | null;
  readonly scrubThumbAsset: string;
  readonly speed: number;
  readonly volume: number;
  readonly muted: boolean;
  readonly canNext: boolean;
  readonly canPrev: boolean;
  readonly showDanmaku: boolean;
  readonly danmakuEnabled: boolean;
  readonly showSubtitles: boolean;
  readonly subtitlesEnabled: boolean;
  readonly sleepLabel?: string | undefined;
  readonly sleepRemainingMinutes?: number | null | undefined;
  readonly sleepEndOfTrack: boolean;
  readonly loopA: number | null;
  readonly loopB: number | null;
  readonly loopCount: number;
  readonly chapters: readonly {
    readonly fromMs: number;
    readonly title: string;
    readonly coverAsset?: string;
  }[];
  readonly autoNext: AutoNextProjection | null;
  readonly liveOnline: boolean;
  readonly liveQuality: number;
  readonly qualityLabel?: string;
  readonly liveQualityLabel: string;
  readonly liveQualities: readonly PlayerQualityOption[];
  readonly liveLineIndex: number;
  readonly liveLines: readonly string[];
  readonly liveNotice: { readonly text: string; readonly error: boolean } | null;
  readonly coarse: boolean;
  readonly reduced: boolean;
  readonly safeTop: number;
  readonly safeRight: number;
  readonly safeBottom: number;
  readonly safeLeft: number;
  readonly stageRect?: StageRectTuple | null | undefined;
  readonly anchorRect?: StageRectTuple | null | undefined;
}

export interface CommandPaletteHostFacts {
  readonly openSeq: number;
  readonly playing: boolean;
  readonly stage: boolean;
  readonly live: boolean;
  readonly paused: boolean;
  readonly canNext: boolean;
  readonly audioStream: boolean;
  readonly audioFocus: boolean;
  readonly showDanmaku: boolean;
  readonly showSubtitles: boolean;
  readonly liveChatEnabled: boolean;
  readonly danmakuEnabled: boolean;
  readonly subtitlesEnabled: boolean;
  readonly hasTimer: boolean;
  readonly stopAt: string | null;
  readonly queueCount: number;
  readonly hasActivePlugins: boolean;
}

export interface ActionBannerProjection {
  readonly ticket: number;
  readonly text: string;
  readonly actionLabel: string;
}

export interface RetryConfirmProjection {
  readonly seq: number;
  readonly message: string;
  readonly kind?: 'retry' | 'confirm' | undefined;
}

export interface PendingHostInputProjection {
  readonly seq: number;
  readonly label: string;
  readonly initial: string;
}
