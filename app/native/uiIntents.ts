/**
 * Typed UI intent channel bridging interactive TS components to the host navigation/action layer
 * via `globalThis.__lim_ui_intents`.
 *
 * Security & architecture contract:
 * - Closed enum only; zero generic command dispatch, zero raw paths/URLs/cookies/tokens.
 * - Zero pure frontend UI state round-trips (filter disclosure, select menus, input prompts,
 *   local sort/filter, suggestion dismiss, or draft overwrite).
 * - All mutating/destructive item operations require a non-empty stable business `id`.
 */

import type { Dest } from '../router/routes';

export type UiIntentParams = Readonly<Record<string, string | number | boolean>>;

export type UiIntentCommand =
  | 'history.articleNotice'
  | 'ui.dismiss'
  | 'ui.dismissSessionExpired'
  | 'ui.loginHint'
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
  | { readonly kind: 'settingsAction'; readonly op: 'copyDiagnostics'; readonly text: string }
  | { readonly kind: 'settingsAction'; readonly op: 'addBlockUp'; readonly mid: string }
  | {
      readonly kind: 'settingsAction';
      readonly op: 'addBlockKeyword';
      readonly pattern: string;
      readonly isRegex: boolean;
    }
  | { readonly kind: 'settingsAction'; readonly op: 'removeBlockKeyword'; readonly id: string }
  | { readonly kind: 'settingsAction'; readonly op: 'removeBlockUp'; readonly mid: string };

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
      readonly itemId: string;
      readonly controlIndex: number;
    };

export type DownloadActionIntent =
  | {
      readonly kind: 'downloadAction';
      readonly op: 'play';
      readonly id: string;
      readonly title: string;
    }
  | {
      readonly kind: 'downloadAction';
      readonly op: 'playAll';
      readonly titles: readonly (readonly [id: string, title: string])[];
    }
  | {
      readonly kind: 'downloadAction';
      readonly op: 'detail' | 'pause' | 'resume' | 'cancel' | 'remove';
      readonly id: string;
    }
  | {
      readonly kind: 'downloadAction';
      readonly op: 'clearAll';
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

export type ExtensionGraphOpKind = 'import' | 'save' | 'restore' | 'remove';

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
        | 'cancel';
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
      readonly paramId: string;
      readonly value: number;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'setPreset';
      readonly id: string;
      readonly presetLabel: string;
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
      readonly op: 'graphOp';
      readonly id: string;
      readonly graphOp: ExtensionGraphOpKind;
      readonly value: string;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'panelHit';
      readonly id: string;
      readonly hitIndex: number;
      readonly mount: string;
      readonly revision: number;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'panelSlider';
      readonly id: string;
      readonly hitIndex: number;
      readonly value: number;
      readonly mount?: string | undefined;
      readonly paramIndex?: number | undefined;
      readonly revision?: number | undefined;
      readonly dragContinue?: boolean | undefined;
    };

export type AnchorBoxTuple = readonly [x: number, y: number, width: number, height: number];

export type CardMenuActionOp =
  | {
      readonly op: 'queryCardFacts' | 'queueNext' | 'enqueue' | 'blockAuthor' | 'unblockAuthor';
      readonly videoId: string;
    }
  | {
      readonly op: 'addWatchLater' | 'removeWatchLater';
      readonly videoId: string;
      readonly aid?: number | null | undefined;
    };

export type FeedActionIntent =
  | { readonly kind: 'feedAction'; readonly op: 'openVideo'; readonly index: number }
  | { readonly kind: 'feedAction'; readonly op: 'openAuthor'; readonly mid: string }
  | ({ readonly kind: 'feedAction' } & CardMenuActionOp)
  | { readonly kind: 'feedAction'; readonly op: 'selectCategory'; readonly category: string }
  | { readonly kind: 'feedAction'; readonly op: 'selectBoard'; readonly board: string }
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
      readonly op: 'cancel' | 'resetFilters' | 'clearHistory' | 'searchAsKeyword' | 'loadMore';
    }
  | {
      readonly kind: 'searchAction';
      readonly op: 'syncQueryForSuggest' | 'openDirectJump';
      readonly query: string;
    }
  | {
      readonly kind: 'searchAction';
      readonly op: 'submit';
      readonly query: string;
      readonly acceptSuggestion?: boolean | undefined;
    }
  | {
      readonly kind: 'searchAction';
      readonly op: 'selectTab';
      readonly tab: 'video' | 'bangumi' | 'ft' | 'live' | 'user';
    }
  | {
      readonly kind: 'searchAction';
      readonly op: 'applyFilter';
      readonly key: string;
      readonly value: string | number;
    }
  | {
      readonly kind: 'searchAction';
      readonly op: 'selectKeyword' | 'removeHistory';
      readonly keyword: string;
    }
  | { readonly kind: 'searchAction'; readonly op: 'openResult'; readonly index: number }
  | { readonly kind: 'searchAction'; readonly op: 'openResultAuthor'; readonly mid: string }
  | ({ readonly kind: 'searchAction' } & CardMenuActionOp)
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
      readonly op: 'setCloudOrder';
      readonly order: 'mtime' | 'view' | 'pubtime';
    }
  | { readonly kind: 'favoritesAction'; readonly op: 'setCloudKeyword'; readonly keyword: string }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'createLocalFolder';
      readonly parentId?: string | undefined;
      readonly name: string;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'renameLocalFolder';
      readonly folderId: string;
      readonly name: string;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'deleteLocalFolder';
      readonly folderId: string;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'createCloudFolder';
      readonly title: string;
      readonly isPrivate: boolean;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'editCloudFolder';
      readonly folderId: string;
      readonly title?: string | undefined;
      readonly intro?: string | undefined;
      readonly isPrivate?: boolean | undefined;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'deleteCloudFolder' | 'unsubscribeCloudFolder';
      readonly folderId: string;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'importCloudFolder';
      readonly folderId: string;
      readonly targetFolderId?: string | undefined;
      readonly name?: string | undefined;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'exportFolderM3u8';
      readonly scope: 'local' | 'cloud';
      readonly folderId: string;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'organizeTransfer';
      readonly targetFolderId: string;
      readonly mode: 'move' | 'copy';
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'playAll' | 'enqueueAll';
      readonly ids?: readonly string[] | undefined;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op:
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
      readonly op:
        | 'openVideo'
        | 'removeVideo'
        | 'pickerToggle'
        | 'queueNext'
        | 'enqueue'
        | 'addWatchLater'
        | 'blockAuthor';
      readonly id: string;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'organizeVideo';
      readonly id: string;
      readonly mode: 'move' | 'copy';
    }
  | { readonly kind: 'favoritesAction'; readonly op: 'openVideoAuthor'; readonly mid: string }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'openSeason' | 'openEpisode';
      readonly index: number;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'setPgcFollowStatus';
      readonly seasonId: string;
      readonly status: 1 | 2 | 3;
    }
  | {
      readonly kind: 'favoritesAction';
      readonly op: 'unfollowSeason';
      readonly seasonId: string;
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
  | { readonly kind: 'historyAction'; readonly op: 'setCloudPaused'; readonly paused: boolean }
  | {
      readonly kind: 'historyAction';
      readonly op:
        | 'clearSearch'
        | 'clearLocalHistory'
        | 'clearCloudHistory'
        | 'resumeCloudHistory'
        | 'retryCloudShadow'
        | 'loadMore'
        | 'goLogin';
    }
  | {
      readonly kind: 'historyAction';
      readonly op:
        | 'openItem'
        | 'removeItem'
        | 'queueNext'
        | 'enqueue'
        | 'addWatchLater'
        | 'blockAuthor';
      readonly id: string;
    }
  | { readonly kind: 'historyAction'; readonly op: 'openAuthor'; readonly mid: string };

export type WatchLaterActionIntent =
  | {
      readonly kind: 'watchLaterAction';
      readonly op: 'switchTopTab';
      readonly tab: 'local' | 'cloud' | 'later' | 'pgc';
    }
  | { readonly kind: 'watchLaterAction'; readonly op: 'setFilter'; readonly pending: boolean }
  | {
      readonly kind: 'watchLaterAction';
      readonly op: 'playAll' | 'enqueueAll' | 'clearViewed' | 'clearAll' | 'goLogin';
    }
  | {
      readonly kind: 'watchLaterAction';
      readonly op: 'openItem' | 'removeItem' | 'queueNext' | 'enqueue' | 'blockAuthor';
      readonly id: string;
    }
  | { readonly kind: 'watchLaterAction'; readonly op: 'openAuthor'; readonly mid: string };

export type DynamicCardActionOp =
  | {
      readonly op: 'openDynamic' | 'openDynamicComments' | 'copyDynamicLink';
      readonly dynamicId: string;
    }
  | {
      readonly op: 'openDynamicVideo';
      readonly dynamicId: string;
      readonly orig?: boolean | undefined;
    }
  | {
      readonly op: 'openDynamicImage';
      readonly dynamicId: string;
      readonly index: number;
      readonly orig?: boolean | undefined;
    }
  | {
      readonly op: 'openDynamicRichLink';
      readonly dynamicId: string;
      readonly urlIndex: number;
      readonly orig?: boolean | undefined;
    }
  | {
      readonly op: 'openDynamicAttachment';
      readonly dynamicId: string;
      readonly attachmentIndex: number;
      readonly orig?: boolean | undefined;
    }
  | {
      readonly op: 'toggleDynamicLike';
      readonly dynamicId: string;
      readonly liked: boolean;
    };

export type FollowingActionIntent =
  | { readonly kind: 'followingAction'; readonly op: 'selectCreator'; readonly hostMid: string }
  | {
      readonly kind: 'followingAction';
      readonly op: 'selectFeedType';
      readonly feedType: 'video' | 'all' | 'draw';
    }
  | { readonly kind: 'followingAction'; readonly op: 'openVideo'; readonly index: number }
  | { readonly kind: 'followingAction'; readonly op: 'openAuthor'; readonly mid: string }
  | ({ readonly kind: 'followingAction' } & CardMenuActionOp)
  | ({ readonly kind: 'followingAction' } & DynamicCardActionOp)
  | {
      readonly kind: 'followingAction';
      readonly op: 'openRelations' | 'loadMore' | 'refresh' | 'goLogin';
    };

export type SpaceActionIntent =
  | {
      readonly kind: 'spaceAction';
      readonly op: 'selectTab';
      readonly tab:
        | 'videos'
        | 'collections'
        | 'favorites'
        | 'dynamics'
        | 'coins'
        | 'likes'
        | 'followings'
        | 'followers';
    }
  | {
      readonly kind: 'spaceAction';
      readonly op: 'setOrder';
      readonly order: 'pubdate' | 'click' | 'stow';
    }
  | { readonly kind: 'spaceAction'; readonly op: 'setKeyword'; readonly keyword: string }
  | {
      readonly kind: 'spaceAction';
      readonly op: 'toggleFollow';
      readonly mid: string;
      readonly follow: boolean;
    }
  | {
      readonly kind: 'spaceAction';
      readonly op: 'toggleBlock';
      readonly mid: string;
      readonly block: boolean;
    }
  | { readonly kind: 'spaceAction'; readonly op: 'openGroups' | 'openAuthor'; readonly mid: string }
  | {
      readonly kind: 'spaceAction';
      readonly op: 'openRelations';
      readonly tab: 'followings' | 'followers';
      readonly standalone?: boolean | undefined;
    }
  | {
      readonly kind: 'spaceAction';
      readonly op: 'openVideo' | 'openFolder';
      readonly index: number;
    }
  | ({ readonly kind: 'spaceAction' } & CardMenuActionOp)
  | ({ readonly kind: 'spaceAction' } & DynamicCardActionOp)
  | {
      readonly kind: 'spaceAction';
      readonly op: 'loadMore' | 'refresh' | 'retryProfile' | 'retryFeed' | 'goLogin' | 'back';
    };

export type CollectionActionIntent =
  | { readonly kind: 'collectionAction'; readonly op: 'openVideo'; readonly index: number }
  | { readonly kind: 'collectionAction'; readonly op: 'openAuthor'; readonly mid: string }
  | ({ readonly kind: 'collectionAction' } & CardMenuActionOp)
  | {
      readonly kind: 'collectionAction';
      readonly op: 'playAll' | 'enqueueAll' | 'loadMore' | 'refresh';
    };

export type GroupsActionIntent =
  | {
      readonly kind: 'groupsAction';
      readonly op: 'openGroup' | 'deleteGroup';
      readonly tagId: string;
    }
  | { readonly kind: 'groupsAction'; readonly op: 'openUser' | 'openAssign'; readonly mid: string }
  | { readonly kind: 'groupsAction'; readonly op: 'createGroup'; readonly name: string }
  | {
      readonly kind: 'groupsAction';
      readonly op: 'renameGroup';
      readonly tagId: string;
      readonly name: string;
    }
  | {
      readonly kind: 'groupsAction';
      readonly op: 'setUserTags';
      readonly fid: string;
      readonly tagIds: readonly string[];
    }
  | { readonly kind: 'groupsAction'; readonly op: 'loadMore' | 'refresh' | 'goLogin' | 'back' };

export type DiscussionActionIntent =
  | { readonly kind: 'discussionAction'; readonly op: 'setSort'; readonly sort: 'hot' | 'time' }
  | { readonly kind: 'discussionAction'; readonly op: 'openAuthor'; readonly mid: string }
  | {
      readonly kind: 'discussionAction';
      readonly op: 'openThread';
      readonly rootRpid: string;
      readonly highlightRpid?: string | undefined;
    }
  | {
      readonly kind: 'discussionAction';
      readonly op: 'toggleLike';
      readonly rpid: string;
      readonly liked: boolean;
    }
  | {
      readonly kind: 'discussionAction';
      readonly op: 'deleteComment' | 'copyComment';
      readonly rpid: string;
    }
  | {
      readonly kind: 'discussionAction';
      readonly op: 'openPicture';
      readonly rpid: string;
      readonly index: number;
    }
  | {
      readonly kind: 'discussionAction';
      readonly op: 'openRichLink';
      readonly rpid: string;
      readonly urlIndex: number;
    }
  | {
      readonly kind: 'discussionAction';
      readonly op: 'postComment';
      readonly message: string;
      readonly rootRpid?: string | undefined;
      readonly parentRpid?: string | undefined;
    }
  | {
      readonly kind: 'discussionAction';
      readonly op: 'recordRecentEmote';
      readonly text: string;
    }
  | {
      readonly kind: 'discussionAction';
      readonly op:
        | 'closeThread'
        | 'loadEmotes'
        | 'loadMore'
        | 'loadThreadMore'
        | 'retryComments'
        | 'retryThread'
        | 'retryFocused'
        | 'refresh'
        | 'goLogin';
    };

export type DynamicActionIntent =
  | { readonly kind: 'dynamicAction'; readonly op: 'openAuthor'; readonly mid: string }
  | {
      readonly kind: 'dynamicAction';
      readonly op: 'toggleFollowAuthor';
      readonly follow: boolean;
    }
  | { readonly kind: 'dynamicAction'; readonly op: 'toggleLike'; readonly liked: boolean }
  | {
      readonly kind: 'dynamicAction';
      readonly op: 'openImage';
      readonly index: number;
      readonly orig?: boolean | undefined;
    }
  | {
      readonly kind: 'dynamicAction';
      readonly op: 'openAttachment';
      readonly attachmentIndex: number;
      readonly orig?: boolean | undefined;
    }
  | {
      readonly kind: 'dynamicAction';
      readonly op: 'openRichLink';
      readonly blockIndex: number;
      readonly urlIndex: number;
      readonly orig?: boolean | undefined;
    }
  | {
      readonly kind: 'dynamicAction';
      readonly op: 'copyLink' | 'openOrig' | 'refresh' | 'goLogin' | 'back';
    };

export type ImageViewerActionIntent =
  | { readonly kind: 'imageViewerAction'; readonly op: 'step'; readonly delta: -1 | 1 }
  | {
      readonly kind: 'imageViewerAction';
      readonly op: 'copyLink' | 'copyPostLink' | 'retryOriginal' | 'close';
    };

export type WatchActionIntent =
  | {
      readonly kind: 'watchAction';
      readonly op:
        | 'playCurrent'
        | 'openFavoritesPicker'
        | 'toggleWatchLater'
        | 'enqueueCurrent'
        | 'restartFromZero'
        | 'copyVideoLink'
        | 'copyProgressLink'
        | 'fetchAiSummary'
        | 'queueClear'
        | 'queueCycleMode'
        | 'enqueueAllEpisodes'
        | 'dismissResume'
        | 'dismissFocus'
        | 'retryFocus'
        | 'retryRelated'
        | 'retryDetail';
    }
  | { readonly kind: 'watchAction'; readonly op: 'selectPart'; readonly partId: string }
  | { readonly kind: 'watchAction'; readonly op: 'selectEpisode'; readonly episodeId: string }
  | { readonly kind: 'watchAction'; readonly op: 'selectSeason'; readonly seasonId: string }
  | { readonly kind: 'watchAction'; readonly op: 'selectSection'; readonly sectionIndex: number }
  | { readonly kind: 'watchAction'; readonly op: 'seekChapter'; readonly ms: number }
  | {
      readonly kind: 'watchAction';
      readonly op: 'interact';
      readonly action: 'like' | 'unlike' | 'coin' | 'triple';
      readonly multiply?: 1 | 2 | undefined;
      readonly selectLike?: boolean | undefined;
    }
  | { readonly kind: 'watchAction'; readonly op: 'followAuthor'; readonly follow: boolean }
  | { readonly kind: 'watchAction'; readonly op: 'setPgcFollowStatus'; readonly status: 1 | 2 | 3 }
  | { readonly kind: 'watchAction'; readonly op: 'followSeries'; readonly follow: boolean }
  | {
      readonly kind: 'watchAction';
      readonly op: 'startInlineDownload';
      readonly quality: number;
      readonly audioOnly: boolean;
    }
  | { readonly kind: 'watchAction'; readonly op: 'toggleAutoNext'; readonly enabled: boolean }
  | {
      readonly kind: 'watchAction';
      readonly op: 'queuePlay' | 'queueRemove';
      readonly index: number;
      readonly videoId: string;
      readonly partId: string;
    }
  | {
      readonly kind: 'watchAction';
      readonly op: 'queueMove';
      readonly index: number;
      readonly to: number;
      readonly videoId: string;
      readonly partId: string;
    }
  | { readonly kind: 'watchAction'; readonly op: 'openRelated'; readonly index: number }
  | { readonly kind: 'watchAction'; readonly op: 'openRelatedAuthor'; readonly mid: string }
  | ({ readonly kind: 'watchAction' } & CardMenuActionOp)
  | { readonly kind: 'watchAction'; readonly op: 'openAuthor'; readonly mid: string }
  | {
      readonly kind: 'watchAction';
      readonly op: 'resumePlay';
      readonly partIndex: number;
      readonly positionMs: number;
    }
  | {
      readonly kind: 'watchAction';
      readonly op: 'openDrawer';
      readonly section: string;
      readonly anchor?: AnchorBoxTuple | null | undefined;
    }
  | {
      readonly kind: 'watchAction';
      readonly op: 'selectTab';
      readonly tab: 'comments' | 'queue' | 'related' | 'subtitles';
    }
  | {
      readonly kind: 'watchAction';
      readonly op: 'selectEpisodeListTab';
      readonly tab: 'queue' | 'parts' | 'season' | 'chapters';
    };

export type PlayerActionIntent =
  | {
      readonly kind: 'playerAction';
      readonly op:
        | 'toggle'
        | 'toggleMute'
        | 'toggleFullscreen'
        | 'togglePip'
        | 'toggleLock'
        | 'toggleDanmaku'
        | 'toggleSubtitles'
        | 'screenshot'
        | 'retry'
        | 'prev'
        | 'next'
        | 'confirmAutoNext'
        | 'cancelAutoNext'
        | 'clearLoop'
        | 'closePlayer';
    }
  | { readonly kind: 'playerAction'; readonly op: 'seek'; readonly ms: number }
  | { readonly kind: 'playerAction'; readonly op: 'seekRelative'; readonly deltaMs: number }
  | { readonly kind: 'playerAction'; readonly op: 'scrubPreview'; readonly ms: number | null }
  | { readonly kind: 'playerAction'; readonly op: 'setVolume'; readonly volume: number }
  | { readonly kind: 'playerAction'; readonly op: 'setSpeed'; readonly speed: number }
  | {
      readonly kind: 'playerAction';
      readonly op: 'setQuality' | 'setAudioQuality';
      readonly quality: number;
    }
  | { readonly kind: 'playerAction'; readonly op: 'setLine'; readonly index: number }
  | { readonly kind: 'playerAction'; readonly op: 'setControlsVisible'; readonly visible: boolean }
  | { readonly kind: 'playerAction'; readonly op: 'setAudioFocus'; readonly enabled: boolean }
  | {
      readonly kind: 'playerAction';
      readonly op: 'openDrawer';
      readonly section: string;
      readonly anchor?: AnchorBoxTuple | null | undefined;
    };

export type DrawerActionIntent =
  | {
      readonly kind: 'drawerAction';
      readonly op:
        | 'close'
        | 'setLoopA'
        | 'setLoopB'
        | 'clearLoop'
        | 'tracksManual'
        | 'queueClear'
        | 'queueCycleMode'
        | 'enqueueAllEpisodes';
    }
  | { readonly kind: 'drawerAction'; readonly op: 'selectSection'; readonly section: string }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'setAspect';
      readonly ratio: 'fit' | 'fill' | '16:9' | '4:3';
    }
  | { readonly kind: 'drawerAction'; readonly op: 'setMirror'; readonly enabled: boolean }
  | { readonly kind: 'drawerAction'; readonly op: 'setSleepMinutes'; readonly minutes: number }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'setSleepStopAt';
      readonly mode: 'off' | 'end-of-track' | 'end-of-queue';
    }
  | { readonly kind: 'drawerAction'; readonly op: 'addBookmark'; readonly label: string }
  | { readonly kind: 'drawerAction'; readonly op: 'removeBookmark'; readonly id: string }
  | { readonly kind: 'drawerAction'; readonly op: 'seekBookmark'; readonly ms: number }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'tracksDanmaku' | 'tracksSubtitles' | 'tracksChapters';
      readonly enabled: boolean;
    }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'tracksStyleToggle';
      readonly key: 'top' | 'bottom' | 'scroll' | 'overlap';
      readonly value: boolean;
    }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'tracksStyleNumber';
      readonly key: 'opacity' | 'area' | 'fontSize' | 'speed';
      readonly value: number;
    }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'tracksPrimary' | 'tracksSecondary';
      readonly track: string | null;
    }
  | { readonly kind: 'drawerAction'; readonly op: 'tracksOffset'; readonly ms: number }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'tracksRetry';
      readonly target:
        | 'settings'
        | 'catalog'
        | 'danmaku'
        | 'chapters'
        | 'lyrics'
        | 'primary'
        | 'secondary';
    }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'tracksLyricOp';
      readonly lyricOp:
        | 'paste'
        | 'file'
        | 'export'
        | 'rename'
        | 'remove'
        | 'line'
        | 'translation'
        | 'clearTranslation'
        | 'time';
      readonly line?: number | undefined;
      readonly input?: string | undefined;
      readonly version?: number | undefined;
    }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'sendDanmaku';
      readonly text: string;
      readonly mode: 1 | 4 | 5;
      readonly color: string;
    }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'downloadStartBatch';
      readonly quality: number;
      readonly audioOnly: boolean;
      readonly partIds: readonly string[];
    }
  | { readonly kind: 'drawerAction'; readonly op: 'sceneSave'; readonly name: string }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'sceneRestore' | 'sceneOverwrite' | 'sceneDelete';
      readonly id: string;
    }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'sceneRename' | 'sceneCopy';
      readonly id: string;
      readonly name: string;
    }
  | { readonly kind: 'drawerAction'; readonly op: 'pluginBypass'; readonly enabled: boolean }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'pluginMove';
      readonly id: string;
      readonly delta: -1 | 1;
    }
  | { readonly kind: 'drawerAction'; readonly op: 'openExtension'; readonly id: string }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'queuePlay' | 'queueRemove';
      readonly index: number;
      readonly videoId: string;
      readonly partId: string;
    }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'queueMove';
      readonly index: number;
      readonly to: number;
      readonly videoId: string;
      readonly partId: string;
    }
  | { readonly kind: 'drawerAction'; readonly op: 'queueToggleAutoNext'; readonly enabled: boolean }
  | { readonly kind: 'drawerAction'; readonly op: 'selectPart'; readonly partId: string }
  | { readonly kind: 'drawerAction'; readonly op: 'selectEpisode'; readonly episodeId: string }
  | { readonly kind: 'drawerAction'; readonly op: 'selectSeason'; readonly seasonId: string }
  | {
      readonly kind: 'drawerAction';
      readonly op: 'selectSectionIndex';
      readonly sectionIndex: number;
    }
  | { readonly kind: 'drawerAction'; readonly op: 'seekChapter'; readonly ms: number }
  | { readonly kind: 'drawerAction'; readonly op: 'selectQueueRow'; readonly index: number };

export type LiveActionIntent =
  | { readonly kind: 'liveAction'; readonly op: 'selectTab'; readonly tab: 'popular' | 'followed' }
  | {
      readonly kind: 'liveAction';
      readonly op: 'selectArea';
      readonly parentAreaId: string;
      readonly areaId: string;
    }
  | { readonly kind: 'liveAction'; readonly op: 'openRoom'; readonly roomId: number }
  | { readonly kind: 'liveAction'; readonly op: 'openAuthor'; readonly mid: string }
  | {
      readonly kind: 'liveAction';
      readonly op: 'followAnchor';
      readonly mid: string;
      readonly follow: boolean;
    }
  | { readonly kind: 'liveAction'; readonly op: 'sendDanmaku'; readonly msg: string }
  | { readonly kind: 'liveAction'; readonly op: 'selectQuality'; readonly quality: number }
  | { readonly kind: 'liveAction'; readonly op: 'selectLine'; readonly index: number }
  | {
      readonly kind: 'liveAction';
      readonly op: 'toggleDanmaku' | 'refresh' | 'loadMore' | 'goLogin';
    };

export type PaletteActionIntent =
  | {
      readonly kind: 'paletteAction';
      readonly op: 'executeRoute';
      readonly route: Dest;
      readonly params?: UiIntentParams | undefined;
    }
  | {
      readonly kind: 'paletteAction';
      readonly op: 'executeCommand';
      readonly command:
        | 'player.toggle'
        | 'player.next'
        | 'player.audioFocus'
        | 'player.danmaku'
        | 'player.subtitles'
        | 'player.more'
        | 'player.timer'
        | 'player.timerEnd'
        | 'player.pluginBypass'
        | 'settings.update';
      readonly param?: string | number | boolean | UiIntentParams | null | undefined;
    }
  | { readonly kind: 'paletteAction'; readonly op: 'directJump'; readonly query: string }
  | {
      readonly kind: 'paletteAction';
      readonly op: 'literalSearch';
      readonly query: string;
      readonly tab: 'video' | 'user' | 'live';
    }
  | { readonly kind: 'paletteAction'; readonly op: 'openHelp' };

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
  | WatchLaterActionIntent
  | FollowingActionIntent
  | SpaceActionIntent
  | CollectionActionIntent
  | GroupsActionIntent
  | DiscussionActionIntent
  | DynamicActionIntent
  | ImageViewerActionIntent
  | WatchActionIntent
  | PlayerActionIntent
  | DrawerActionIntent
  | LiveActionIntent
  | PaletteActionIntent
  | {
      readonly kind: 'retryMutation';
      readonly seq: number;
      readonly cancel?: boolean | undefined;
    }
  | {
      readonly kind: 'submitHostInput';
      readonly seq: number;
      readonly value?: string | undefined;
      readonly cancel?: boolean | undefined;
    }
  | { readonly kind: 'actionBannerTrigger'; readonly ticket: number }
  | { readonly kind: 'actionBannerDismiss' };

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
  folderName: 128,
  folderIntro: 512,
  commentText: 1000,
  tagName: 64,
  diagnosticsText: 1024,
  graphJson: 32768,
  danmakuText: 100,
  liveDanmaku: 40,
  sceneName: 64,
  bookmarkLabel: 128,
  lyricInput: 65536,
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
