import type { DanmakuStyle } from './danmaku';

export type Status = 'idle' | 'loading' | 'ready' | 'error';
export type Choice = { online: number } | 'lyrics' | 'translation' | null;
export type Selection = { primary: Choice; secondary: Choice; page: number | null; offset: number };
// Bounded facts only. Track labels, text, timings, file paths, media keys and
// exception details remain with the corresponding media resources.
export type TrackPanel = {
  type: 'panel';
  settings: Status;
  danmaku: boolean;
  subtitles: boolean;
  chapters: boolean;
  catalog: Status;
  comments: Status;
  chapterList: Status;
  lyrics: Status;
  editor: Status;
  notice: boolean;
  style: DanmakuStyle | null;
  local: boolean;
  bilingual: boolean;
  login: boolean;
  remoteCount: number;
  lines: number;
  emptyComments: boolean;
  emptyChapters: boolean;
  cues: { state: Status; empty: boolean }[];
};

export type TrackLoadStatus = 'idle' | 'loading' | 'ready' | 'error';

export interface WatchChapterItem {
  readonly id: string;
  readonly title: string;
  readonly fromMs: number;
  readonly toMs: number;
  readonly coverAsset: string;
}

export interface TrackChoiceItem {
  readonly id: string;
  readonly kind: 'remote' | 'lyrics' | 'translation';
  readonly index: number | null;
  readonly label: string;
  readonly activePrimary: boolean;
  readonly activeSecondary: boolean;
}

export interface TrackCueLineItem {
  readonly index: number;
  readonly fromMs: number;
  readonly toMs: number;
  readonly text: string;
  readonly secondaryText: string;
  readonly localTranslation: string;
}

export interface TracksPanelProjection {
  readonly hasVideo: boolean;
  readonly settingsStatus: TrackLoadStatus;
  readonly settingsError: string;
  readonly catalogStatus: TrackLoadStatus;
  readonly catalogError: string;
  readonly danmakuStatus: TrackLoadStatus;
  readonly danmakuError: string;
  readonly chaptersStatus: TrackLoadStatus;
  readonly chaptersError: string;
  readonly lyricsStatus: TrackLoadStatus;
  readonly lyricsError: string;
  readonly primaryCueStatus: TrackLoadStatus;
  readonly primaryCueError: string;
  readonly secondaryCueStatus: TrackLoadStatus;
  readonly secondaryCueError: string;
  readonly needLoginForSubtitles: boolean;
  readonly danmakuEnabled: boolean;
  readonly subtitlesEnabled: boolean;
  readonly chaptersEnabled: boolean;
  readonly danmakuCount: number;
  readonly danmakuStyle: DanmakuStyle;
  readonly primaryChoice: string | null;
  readonly secondaryChoice: string | null;
  readonly choices: readonly TrackChoiceItem[];
  readonly offsetMs: number;
  readonly cues: readonly TrackCueLineItem[];
  readonly chapters: readonly WatchChapterItem[];
  readonly localLyrics: {
    readonly label: string;
    readonly format: string;
    readonly lineCount: number;
    readonly bilingual: boolean;
    readonly version: number;
  } | null;
  readonly editorBusy: boolean;
  readonly editorNotice: string;
  readonly editorError: string;
  readonly editorRetryOp: string | null;
}

export interface MediaCue {
  from: number;
  to: number;
  text: string;
}
export interface TracksWindow {
  from: number;
  to: number;
  style: import('./danmaku').DanmakuStyle;
  comments: readonly import('./danmaku').CommentRecord[];
  primary: readonly MediaCue[];
  secondary: readonly MediaCue[];
}
