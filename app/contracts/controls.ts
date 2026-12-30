export type RoomIntent = { kind: 'description' | 'chatBottom'; open: boolean };
export type CommunityIntent =
  | { kind: 'expandPost'; id: string; open: boolean }
  | { kind: 'bio'; open: boolean }
  | { kind: 'photo'; index: number };
export type BlocklistIntent =
  | { kind: 'pattern'; text: string }
  | { kind: 'regex' | 'allKeywords' | 'allUsers'; value: boolean }
  | { kind: 'keywordError'; message: string }
  | { kind: 'keywordSaved' | 'settingsSaved' };
export type DiscussionIntent =
  | { kind: 'sortComments'; order: 'hot' | 'time' }
  | { kind: 'retryPanel'; panel: string; nonce: number }
  | { kind: 'clearCursor' | 'dismissFocus' };
export type TrayIntent =
  | { kind: 'chooseList'; tab: string }
  | { kind: 'chooseSeason'; index: number }
  | { kind: 'findEpisode' | 'findSubtitle'; text: string }
  | { kind: 'openQueue' }
  | { kind: 'aspect'; ratio: string }
  | {
      kind: 'mirror' | 'scenes' | 'pluginOrder' | 'drawerReorder' | 'downloadAudio';
      enabled: boolean;
    }
  | { kind: 'downloadQuality' | 'danmakuMode'; value: number }
  | { kind: 'danmakuColor'; value: string }
  | {
      kind: 'pickDownload';
      source: string;
      key: string | null;
      mode: 'video' | 'audio';
      currentEligible: boolean;
      available: number;
      selected: readonly string[];
      first: readonly string[];
    };

export type Key = string | number | { readonly $u64: string };
export type Tab = 'comments' | 'queue' | 'related' | 'subtitles';
export type List = 'chapters' | 'parts' | 'season' | 'queue';
export type Filter = 'subtitleFilter' | 'chaptersFilter' | 'partsFilter' | 'seasonFilter';
export type EpisodeIntent =
  | { kind: 'watchTab'; tab: Tab }
  | { kind: 'episodeTab'; tab: List }
  | { kind: 'section'; id: Key }
  | { kind: 'detailFilter'; target: Filter; value: string }
  | { kind: 'reorder'; value: boolean };
export type Intent =
  | { kind: 'tagSelection'; id: string | null }
  | EpisodeIntent
  | TrayIntent
  | CommunityIntent
  | RoomIntent
  | DiscussionIntent
  | BlocklistIntent
  | {
      kind:
        | 'searchFilters'
        | 'resumeDismissed'
        | 'summaryClosed'
        | 'expandedInfo'
        | 'descriptionOpen';
      value: boolean;
    }
  | { kind: 'localQuery' | 'localSort' | 'messageNotice'; value: string };
