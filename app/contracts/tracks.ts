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
