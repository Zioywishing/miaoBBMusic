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
      readonly value: number;
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'setPreset';
      readonly id: string;
      readonly presetIndex: number;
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
    }
  | {
      readonly kind: 'extensionAction';
      readonly op: 'panelSlider';
      readonly id: string;
      readonly hitIndex: number;
      readonly value: number;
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
  | ExtensionActionIntent;

export interface LimUiIntentsGlobal {
  emit(intent: UiIntent): void;
}

interface UiIntentsGlobalScope {
  __lim_ui_intents?: LimUiIntentsGlobal | undefined;
}

const g = globalThis as unknown as UiIntentsGlobalScope;

let testSink: ((intent: UiIntent) => void) | null = null;

export function setTestUiIntentSink(fn: ((intent: UiIntent) => void) | null): void {
  testSink = fn;
}

export function emitUiIntent(intent: UiIntent): void {
  if (testSink !== null) {
    testSink(intent);
  }
  g.__lim_ui_intents?.emit(intent);
}
