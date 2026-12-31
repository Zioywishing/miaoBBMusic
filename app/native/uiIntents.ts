/**
 * Typed UI intent channel bridging interactive TS components to the host navigation/action layer
 * via `globalThis.__lim_ui_intents`.
 *
 * Security contract: closed enum only; never exposes generic command execution,
 * raw filesystem paths, proxy URLs, cookies, tokens, or headers.
 */

import type { Dest } from '../router/routes';

export type UiIntentParams = Readonly<Record<string, string | number | boolean>>;

export type UiIntentCommand =
  | 'history.articleNotice'
  | 'ui.dismiss'
  | 'ui.dismissSessionExpired'
  | 'ui.update.check'
  | 'ui.update.start'
  | 'ui.update.cancel'
  | 'ui.update.browser'
  | 'ui.append'
  | 'player.toggle'
  | 'player.next'
  | 'player.prev'
  | 'player.sleep'
  | 'player.queue'
  | 'player.close';

export type AllowedSettingKey =
  | 'themeMode'
  | 'glassMode'
  | 'preferredVideoQualityWifi'
  | 'preferredVideoQualityCellular'
  | 'preferredAudioQuality'
  | 'preferredLiveQuality'
  | 'showHomeCategories'
  | 'showSearchHistory'
  | 'showSearchDiscovery'
  | 'showComments'
  | 'showCommentBadges'
  | 'showRelated'
  | 'showVideoChapters'
  | 'enablePlayQueue'
  | 'restoreQueueOnLaunch'
  | 'showDanmaku'
  | 'showSubtitles'
  | 'autoPlayNext'
  | 'enableMiniPlayer'
  | 'enablePlayerGestures'
  | 'autoRotateFullscreen'
  | 'resumePlayback'
  | 'showResumePrompt'
  | 'syncCloudHistory';

export type AllowedSettingSelectKey =
  | 'glassMode'
  | 'preferredVideoQualityWifi'
  | 'preferredVideoQualityCellular'
  | 'preferredAudioQuality'
  | 'preferredLiveQuality';

export type SettingsActionIntent =
  | { readonly kind: 'settingsAction'; readonly op: 'logout' }
  | { readonly kind: 'settingsAction'; readonly op: 'clearCache' }
  | { readonly kind: 'settingsAction'; readonly op: 'importBackup' }
  | { readonly kind: 'settingsAction'; readonly op: 'exportBackup' }
  | { readonly kind: 'settingsAction'; readonly op: 'copyDiagnostics' }
  | {
      readonly kind: 'settingsAction';
      readonly op: 'addBlockUp';
      readonly mid?: string | undefined;
    }
  | {
      readonly kind: 'settingsAction';
      readonly op: 'addBlockKeyword';
      readonly pattern: string;
      readonly isRegex: boolean;
    }
  | { readonly kind: 'settingsAction'; readonly op: 'removeBlockKeyword'; readonly id: string }
  | { readonly kind: 'settingsAction'; readonly op: 'removeBlockUp'; readonly mid: string }
  | {
      readonly kind: 'settingsAction';
      readonly op: 'openSelectMenu';
      readonly key: AllowedSettingSelectKey;
    };

export type LoginActionIntent = {
  readonly kind: 'loginAction';
  readonly op: 'startQr' | 'pollQr' | 'logout';
};

export type MessageActionIntent =
  | {
      readonly kind: 'messageAction';
      readonly op: 'body' | 'actor' | 'cover';
      readonly index: number;
    }
  | {
      readonly kind: 'messageAction';
      readonly op: 'control';
      readonly index: number;
      readonly controlIndex: number;
      readonly itemId?: string | undefined;
    }
  | {
      readonly kind: 'messageAction';
      readonly op: 'dismissNotice';
    };

export type DownloadActionIntent =
  | {
      readonly kind: 'downloadAction';
      readonly op: 'play' | 'detail' | 'pause' | 'resume' | 'cancel' | 'remove';
      readonly id: string;
    }
  | {
      readonly kind: 'downloadAction';
      readonly op: 'clearAll' | 'playAll';
    }
  | {
      readonly kind: 'downloadAction';
      readonly op: 'setQuota';
      readonly quotaGb: 1 | 2 | 5 | 10 | 20;
    }
  | {
      readonly kind: 'downloadAction';
      readonly op: 'removeBatch';
      readonly ids: readonly string[];
    };

export type ExtensionActionIntent =
  | { readonly kind: 'extensionAction'; readonly op: 'import' | 'refresh' }
  | { readonly kind: 'extensionAction'; readonly op: 'install' | 'defer' | 'discard' }
  | {
      readonly kind: 'extensionAction';
      readonly op:
        | 'enable'
        | 'disable'
        | 'modelCancel'
        | 'remove'
        | 'rollback'
        | 'reload'
        | 'cancel'
        | 'openGraphMenu';
      readonly id: string;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'modelSelect' | 'modelRemove' | 'modelImport';
      readonly id: string;
      readonly model: string;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'move';
      readonly id: string;
      readonly delta: -1 | 1;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'setParam';
      readonly id: string;
      readonly index: number;
      readonly paramId?: string | undefined;
      readonly value: number;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'setPreset';
      readonly id: string;
      readonly presetIndex: number;
      readonly presetLabel?: string | undefined;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'runTask';
      readonly id: string;
      readonly taskId: string;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'controllerAction';
      readonly id: string;
      readonly actionKey: string;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'controllerJob';
      readonly id: string;
      readonly cancel: boolean;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'graphPreset';
      readonly id: string;
      readonly preset: string;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'panelHit';
      readonly id: string;
      readonly hitIndex: number;
      readonly mount?: string | undefined;
      readonly revision?: number | undefined;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'panelSlider';
      readonly id: string;
      readonly hitIndex: number;
      readonly value: number;
      readonly mount?: string | undefined;
      readonly paramIndex?: number | undefined;
    };

export type AnchorBoxTuple = readonly [x: number, y: number, width: number, height: number];

export type FeedActionIntent =
  | { readonly kind: 'feedAction'; readonly op: 'openVideo'; readonly index: number }
  | { readonly kind: 'feedAction'; readonly op: 'openAuthor'; readonly mid: string }
  | {
      readonly kind: 'feedAction';
      readonly op: 'openTileMenu';
      readonly index: number;
      readonly anchor: AnchorBoxTuple;
    }
  | { readonly kind: 'feedAction'; readonly op: 'selectCategory'; readonly category: string }
  | { readonly kind: 'feedAction'; readonly op: 'selectBoard'; readonly board: string }
  | {
      readonly kind: 'feedAction';
      readonly op: 'openWeeklyMenu';
      readonly anchor?: AnchorBoxTuple | undefined;
    }
  | {
      readonly kind: 'feedAction';
      readonly op: 'selectWeeklyIssue';
      readonly weeklyNumber: number;
      readonly weeklyName: string;
    }
  | { readonly kind: 'feedAction'; readonly op: 'playChart' | 'loadMore' | 'refresh' };

export type SearchActionIntent =
  | {
      readonly kind: 'searchAction';
      readonly op:
        | 'focus'
        | 'blur'
        | 'cancel'
        | 'submit'
        | 'clearInput'
        | 'resetFilters'
        | 'clearHistory'
        | 'dismissSuggestions'
        | 'openDirectJump'
        | 'editLinkQuery'
        | 'searchAsKeyword'
        | 'loadMore';
    }
  | { readonly kind: 'searchAction'; readonly op: 'editDraft'; readonly text: string }
  | {
      readonly kind: 'searchAction';
      readonly op: 'selectTab';
      readonly tab: 'video' | 'bangumi' | 'ft' | 'live' | 'user';
    }
  | { readonly kind: 'searchAction'; readonly op: 'toggleFilters'; readonly open: boolean }
  | {
      readonly kind: 'searchAction';
      readonly op: 'applyFilter';
      readonly key: 'order' | 'duration' | 'pubtimeRange' | 'tid' | 'userType';
      readonly value: string | number;
    }
  | {
      readonly kind: 'searchAction';
      readonly op: 'selectKeyword' | 'removeHistory';
      readonly keyword: string;
    }
  | { readonly kind: 'searchAction'; readonly op: 'openResult'; readonly index: number }
  | { readonly kind: 'searchAction'; readonly op: 'openResultAuthor'; readonly mid: string }
  | {
      readonly kind: 'searchAction';
      readonly op: 'openResultMenu';
      readonly index: number;
      readonly anchor: AnchorBoxTuple;
    }
  | {
      readonly kind: 'searchAction';
      readonly op: 'toggleFollowUser';
      readonly index: number;
      readonly mid: string;
      readonly follow: boolean;
    };

export type FavoritesActionIntent =
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'switchTopTab';
      readonly tab: 'local' | 'cloud' | 'later' | 'pgc';
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'selectFolder';
      readonly scope: 'local' | 'cloud';
      readonly folderId: string;
      readonly replace?: boolean | undefined;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'openFolderMenu';
      readonly scope: 'local' | 'cloud';
      readonly folderId: string;
      readonly anchor?: AnchorBoxTuple | undefined;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'openFolderSelectMenu' | 'openSortMenu';
      readonly anchor?: AnchorBoxTuple | undefined;
    }
  | { readonly kind: 'favoritesAction'; readonly op: 'setLocalQuery'; readonly query: string }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'setLocalSort';
      readonly sort: 'added' | 'title' | 'author' | 'duration';
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'setCloudOrder';
      readonly order: 'mtime' | 'view' | 'pubtime';
    }
  | { readonly kind: 'favoritesAction'; readonly op: 'setCloudKeyword'; readonly keyword: string }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'createFolder' | 'openDetailMenu';
      readonly scope: 'local' | 'cloud';
      readonly anchor?: AnchorBoxTuple | undefined;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op:
        | 'promptLocalQuery'
        | 'promptCloudKeyword'
        | 'playAll'
        | 'enqueueAll'
        | 'pickerSubmit'
        | 'pickerCancel'
        | 'pickerRetry'
        | 'loadMore'
        | 'refresh'
        | 'back'
        | 'goLogin'
        | 'goSearch';
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'openVideo' | 'openSeason' | 'openEpisode';
      readonly index: number;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'removeVideo' | 'pickerToggle';
      readonly index: number;
      readonly id?: string | undefined;
    }
  | { readonly kind: 'favoritesAction'; readonly op: 'openVideoAuthor'; readonly mid: string }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'openVideoMenu' | 'openSeasonMenu';
      readonly index: number;
      readonly anchor?: AnchorBoxTuple | undefined;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'selectPgcTarget';
      readonly tab: 'pgc' | 'timeline';
      readonly followType?: number | undefined;
      readonly followStatus?: number | undefined;
      readonly timelineType?: number | undefined;
      readonly date?: string | undefined;
    };

export type HistoryActionIntent =
  | {
      readonly kind: 'historyAction';
      readonly op: 'switchTab';
      readonly tab: 'local' | 'cloud';
    }
  | {
      readonly kind: 'historyAction';
      readonly op: 'selectBusiness';
      readonly business: 'all' | 'archive' | 'pgc' | 'live';
    }
  | { readonly kind: 'historyAction'; readonly op: 'setQuery'; readonly query: string }
  | {
      readonly kind: 'historyAction';
      readonly op:
        | 'promptSearch'
        | 'clearSearch'
        | 'clearLocalHistory'
        | 'resumeCloudHistory'
        | 'retryCloudShadow'
        | 'loadMore'
        | 'goLogin';
    }
  | {
      readonly kind: 'historyAction';
      readonly op: 'openCloudMenu';
      readonly anchor?: AnchorBoxTuple | undefined;
    }
  | {
      readonly kind: 'historyAction';
      readonly op: 'openItem';
      readonly index: number;
    }
  | {
      readonly kind: 'historyAction';
      readonly op: 'removeItem';
      readonly index: number;
      readonly id?: string | undefined;
    }
  | { readonly kind: 'historyAction'; readonly op: 'openAuthor'; readonly mid: string }
  | {
      readonly kind: 'historyAction';
      readonly op: 'openItemMenu';
      readonly index: number;
      readonly anchor?: AnchorBoxTuple | undefined;
    };

export type WatchLaterActionIntent =
  | {
      readonly kind: 'watchLaterAction';
      readonly op: 'switchTopTab';
      readonly tab: 'local' | 'cloud' | 'later' | 'pgc';
    }
  | { readonly kind: 'watchLaterAction'; readonly op: 'setFilter'; readonly pending: boolean }
  | {
      readonly kind: 'watchLaterAction';
      readonly op: 'playAll' | 'enqueueAll' | 'goLogin';
    }
  | {
      readonly kind: 'watchLaterAction';
      readonly op: 'openCleanMenu';
      readonly anchor?: AnchorBoxTuple | undefined;
    }
  | {
      readonly kind: 'watchLaterAction';
      readonly op: 'openItem';
      readonly index: number;
    }
  | {
      readonly kind: 'watchLaterAction';
      readonly op: 'removeItem';
      readonly index: number;
      readonly id?: string | undefined;
    }
  | { readonly kind: 'watchLaterAction'; readonly op: 'openAuthor'; readonly mid: string }
  | {
      readonly kind: 'watchLaterAction';
      readonly op: 'openItemMenu';
      readonly index: number;
      readonly anchor?: AnchorBoxTuple | undefined;
    };

export type UiIntent =
  | {
      readonly kind: 'go';
      readonly route: Dest;
      readonly params?: UiIntentParams | undefined;
    }
  | {
      readonly kind: 'replace';
      readonly route: Dest;
      readonly params?: UiIntentParams | undefined;
    }
  | { readonly kind: 'back' }
  | { readonly kind: 'refresh' }
  | { readonly kind: 'retry'; readonly phase?: 'initial' | 'refresh' | 'append' | undefined }
  | { readonly kind: 'run'; readonly command: UiIntentCommand }
  | { readonly kind: 'menuSelect'; readonly index: number }
  | {
      readonly kind: 'settingsUpdate';
      readonly key: AllowedSettingKey;
      readonly value: string | number | boolean;
    }
  | SettingsActionIntent
  | LoginActionIntent
  | MessageActionIntent
  | DownloadActionIntent
  | ExtensionActionIntent
  | FeedActionIntent
  | SearchActionIntent
  | FavoritesActionIntent
  | HistoryActionIntent
  | WatchLaterActionIntent;

/**
 * Unicode scalar character limits mirrored 1:1 with `src/bindings/ui_intents.rs`.
 * Measured in Unicode code points (`countUnicodeChars` / Rust `text.chars().count()`),
 * not UTF-8 bytes or UTF-16 code units.
 */
export const UI_INTENT_LIMITS = Object.freeze({
  editDraft: 1024,
  queryText: 512,
  localQuery: 512,
  cloudKeyword: 512,
  historyQuery: 512,
  searchKeyword: 512,
  weeklyName: 512,
  blockKeyword: 256,
} as const);

export type UiIntentEmitResult =
  | { readonly ok: true }
  | {
      readonly ok: false;
      readonly code: 'TOO_LONG';
      readonly field: string;
      readonly maxChars: number;
    };

export type UiIntentEmitter = (intent: UiIntent) => unknown;

export interface LimUiIntentsGlobal {
  emit(intent: UiIntent): UiIntentEmitResult | void;
}

interface UiIntentsGlobalScope {
  __lim_ui_intents?: LimUiIntentsGlobal | undefined;
}

const g = globalThis as unknown as UiIntentsGlobalScope;

let testSink: UiIntentEmitter | null = null;

export function countUnicodeChars(text: string): number {
  let count = 0;
  for (let i = 0; i < text.length;) {
    const cp = text.codePointAt(i)!;
    i += cp > 0xffff ? 2 : 1;
    count += 1;
  }
  return count;
}

export function clampUnicodeChars(text: string, maxChars: number): string {
  if (maxChars <= 0) return '';
  if (text.length <= maxChars) return text;
  let count = 0;
  let utf16Index = 0;
  while (utf16Index < text.length && count < maxChars) {
    const cp = text.codePointAt(utf16Index)!;
    utf16Index += cp > 0xffff ? 2 : 1;
    count += 1;
  }
  return utf16Index >= text.length ? text : text.slice(0, utf16Index);
}

export function isUiIntentEmitResult(value: unknown): value is UiIntentEmitResult {
  if (typeof value !== 'object' || value === null || !('ok' in value)) {
    return false;
  }
  const candidate = value as {
    readonly ok?: unknown;
    readonly code?: unknown;
    readonly field?: unknown;
    readonly maxChars?: unknown;
  };
  if (candidate.ok === true) {
    return true;
  }
  return (
    candidate.ok === false &&
    candidate.code === 'TOO_LONG' &&
    typeof candidate.field === 'string' &&
    typeof candidate.maxChars === 'number'
  );
}

export function setTestUiIntentSink(fn: UiIntentEmitter | null): void {
  testSink = fn;
}

export function emitUiIntent(intent: UiIntent): UiIntentEmitResult {
  let sinkResult: unknown;
  if (testSink !== null) {
    sinkResult = testSink(intent);
  }
  const hostResult: unknown = g.__lim_ui_intents?.emit(intent);
  if (isUiIntentEmitResult(hostResult)) {
    return hostResult;
  }
  if (isUiIntentEmitResult(sinkResult)) {
    return sinkResult;
  }
  return { ok: true };
}
