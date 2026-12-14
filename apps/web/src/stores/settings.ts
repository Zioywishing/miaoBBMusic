import { defineStore } from 'pinia'
import type { AppSettings, FeatureSwitchKey, MobileNavPosition, PreferredAudioQuality, PreferredVideoQuality, ThemeMode } from '@/types/app'
import type { FeedCategory } from '@/types/feed'
import { DEFAULT_DANMAKU_SETTINGS, type DanmakuSettings } from '@/types/danmaku'
import type { PlayMode } from '@/types/queue'

export const DEFAULT_FEATURE_SWITCHES: Readonly<Record<FeatureSwitchKey, boolean>> = Object.freeze({
  showHomeCategories: false,
  showSearchDiscovery: false,
  showDanmaku: false,
  showSubtitles: false,
  autoPlayNext: false,
  enableMiniPlayer: true,
  showComments: true,
  showRelated: true,
  showCommentBadges: false,
  showResumePrompt: false,
  showFollowingNav: false,
  showRankingNav: false,
  restoreQueueOnLaunch: false,
  showVideoChapters: false,
  showMessagesNav: false,
  showLiveNav: false,
  showDownloadsNav: false,
  syncCloudHistory: true,
  enablePlayerGestures: true,
})

function cloneDanmaku(source?: Partial<DanmakuSettings>): DanmakuSettings {
  return {
    ...DEFAULT_DANMAKU_SETTINGS,
    ...source,
  }
}

export function createDefaultSettings(): AppSettings {
  return {
    resumePlayback: true,
    followSystem: false,
    themeMode: 'light',
    autoNext: DEFAULT_FEATURE_SWITCHES.autoPlayNext,
    autoPlayNext: DEFAULT_FEATURE_SWITCHES.autoPlayNext,
    playMode: 'order',
    danmaku: cloneDanmaku({ enabled: DEFAULT_FEATURE_SWITCHES.showDanmaku }),
    subtitleEnabled: DEFAULT_FEATURE_SWITCHES.showSubtitles,
    showSubtitles: DEFAULT_FEATURE_SWITCHES.showSubtitles,
    subtitlePreferredLan: 'zh-CN',
    showHomeCategories: DEFAULT_FEATURE_SWITCHES.showHomeCategories,
    showSearchDiscovery: DEFAULT_FEATURE_SWITCHES.showSearchDiscovery,
    showDanmaku: DEFAULT_FEATURE_SWITCHES.showDanmaku,
    enableMiniPlayer: DEFAULT_FEATURE_SWITCHES.enableMiniPlayer,
    showComments: DEFAULT_FEATURE_SWITCHES.showComments,
    showRelated: DEFAULT_FEATURE_SWITCHES.showRelated,
    showCommentBadges: DEFAULT_FEATURE_SWITCHES.showCommentBadges,
    showResumePrompt: DEFAULT_FEATURE_SWITCHES.showResumePrompt,
    showFollowingNav: DEFAULT_FEATURE_SWITCHES.showFollowingNav,
    showRankingNav: DEFAULT_FEATURE_SWITCHES.showRankingNav,
    lastFeedCategory: 'rcmd',
    mobileNavPosition: 'auto',
    preferredVideoQuality: 'auto',
    preferredAudioQuality: 'auto',
    preferredLiveQuality: 0,
    restoreQueueOnLaunch: DEFAULT_FEATURE_SWITCHES.restoreQueueOnLaunch,
    showVideoChapters: DEFAULT_FEATURE_SWITCHES.showVideoChapters,
    showMessagesNav: DEFAULT_FEATURE_SWITCHES.showMessagesNav,
    showLiveNav: DEFAULT_FEATURE_SWITCHES.showLiveNav,
    showDownloadsNav: DEFAULT_FEATURE_SWITCHES.showDownloadsNav,
    syncCloudHistory: DEFAULT_FEATURE_SWITCHES.syncCloudHistory,
    enablePlayerGestures: DEFAULT_FEATURE_SWITCHES.enablePlayerGestures,
  }
}

function normalizeFeedCategory(value: unknown, fallback: FeedCategory): FeedCategory {
  if (value === 'recommend') return 'rcmd'
  if (
    value === 'rcmd'
    || value === 'popular'
    || value === 'rank_anime'
    || value === 'rank_game'
    || value === 'rank_knowledge'
    || value === 'rank_tech'
    || value === 'music'
    || value === 'rank_life'
  ) {
    return value
  }
  return fallback
}

function normalizeMobileNavPosition(value: unknown, fallback: MobileNavPosition): MobileNavPosition {
  if (value === 'auto' || value === 'bottom' || value === 'top') return value
  return fallback
}

function normalizePreferredVideoQuality(value: unknown, fallback: PreferredVideoQuality): PreferredVideoQuality {
  if (
    value === 'auto'
    || value === '2160p'
    || value === '1080p60'
    || value === '1080p'
    || value === '720p'
    || value === '480p'
  ) {
    return value
  }
  return fallback
}

function normalizePreferredAudioQuality(value: unknown, fallback: PreferredAudioQuality): PreferredAudioQuality {
  if (value === 'auto' || value === 'flac' || value === 'high' || value === 'standard') {
    return value
  }
  return fallback
}

const VALID_LIVE_QUALITY_PREFS = new Set([0, 80, 150, 250, 400, 10_000, 20_000, 25_000, 30_000])

function normalizePreferredLiveQuality(value: unknown, fallback: number): number {
  if (value === null) return 0
  if (typeof value === 'number' && Number.isInteger(value) && VALID_LIVE_QUALITY_PREFS.has(value)) {
    return value
  }
  return fallback
}

function isThemeMode(value: unknown): value is ThemeMode {
  return value === 'system' || value === 'light' || value === 'dark'
}

function resolveAppearance(
  input: Partial<AppSettings>,
  base: AppSettings,
  current: AppSettings,
): { themeMode: ThemeMode; followSystem: boolean } {
  const hasTheme = isThemeMode(input.themeMode)
  const hasFollow = typeof input.followSystem === 'boolean'

  if (hasTheme && hasFollow) {
    if (input.themeMode === current.themeMode && input.followSystem !== current.followSystem) {
      return {
        followSystem: input.followSystem!,
        themeMode: input.followSystem ? 'system' : 'light',
      }
    }
    return {
      themeMode: input.themeMode!,
      followSystem: input.themeMode === 'system',
    }
  }
  if (hasTheme) {
    return {
      themeMode: input.themeMode!,
      followSystem: input.themeMode === 'system',
    }
  }
  if (hasFollow) {
    return {
      followSystem: input.followSystem!,
      themeMode: input.followSystem ? 'system' : 'light',
    }
  }
  return {
    themeMode: base.themeMode,
    followSystem: base.followSystem,
  }
}

function resolveSyncedBool(
  primary: boolean | undefined,
  alias: boolean | undefined,
  baseVal: boolean,
  currentPrimary: boolean,
  currentAlias: boolean,
): boolean {
  const hasPrimary = typeof primary === 'boolean'
  const hasAlias = typeof alias === 'boolean'
  if (hasPrimary && hasAlias) {
    if (primary === currentPrimary && alias !== currentAlias) return alias
    return primary
  }
  if (hasPrimary) return primary
  if (hasAlias) return alias
  return baseVal
}

export function normalizeSettings(
  input: Partial<AppSettings>,
  base: AppSettings,
  current: AppSettings,
): AppSettings {
  const { themeMode, followSystem } = resolveAppearance(input, base, current)
  const playMode: PlayMode =
    input.playMode === 'order' || input.playMode === 'single' || input.playMode === 'loop' || input.playMode === 'shuffle'
      ? input.playMode
      : base.playMode

  const autoPlayNext = resolveSyncedBool(
    input.autoPlayNext,
    input.autoNext,
    base.autoPlayNext,
    current.autoPlayNext,
    current.autoNext,
  )
  const showSubtitles = resolveSyncedBool(
    input.showSubtitles,
    input.subtitleEnabled,
    base.showSubtitles,
    current.showSubtitles,
    current.subtitleEnabled,
  )
  const showDanmaku = typeof input.showDanmaku === 'boolean' ? input.showDanmaku : base.showDanmaku

  const mergedDanmaku = input.danmaku
    ? cloneDanmaku({ ...base.danmaku, ...input.danmaku })
    : cloneDanmaku(base.danmaku)

  if (!showDanmaku) {
    mergedDanmaku.enabled = false
  } else if (input.showDanmaku === true && !base.showDanmaku && input.danmaku?.enabled === undefined) {
    mergedDanmaku.enabled = true
  }

  return {
    resumePlayback: typeof input.resumePlayback === 'boolean' ? input.resumePlayback : base.resumePlayback,
    followSystem,
    themeMode,
    autoNext: autoPlayNext,
    autoPlayNext,
    playMode,
    danmaku: mergedDanmaku,
    subtitleEnabled: showSubtitles,
    showSubtitles,
    subtitlePreferredLan: typeof input.subtitlePreferredLan === 'string' && input.subtitlePreferredLan.trim()
      ? input.subtitlePreferredLan.trim()
      : base.subtitlePreferredLan,
    showHomeCategories: typeof input.showHomeCategories === 'boolean' ? input.showHomeCategories : base.showHomeCategories,
    showSearchDiscovery: typeof input.showSearchDiscovery === 'boolean' ? input.showSearchDiscovery : base.showSearchDiscovery,
    showDanmaku,
    enableMiniPlayer: typeof input.enableMiniPlayer === 'boolean' ? input.enableMiniPlayer : base.enableMiniPlayer,
    showComments: typeof input.showComments === 'boolean' ? input.showComments : base.showComments,
    showRelated: typeof input.showRelated === 'boolean' ? input.showRelated : base.showRelated,
    showCommentBadges: typeof input.showCommentBadges === 'boolean' ? input.showCommentBadges : base.showCommentBadges,
    showResumePrompt: typeof input.showResumePrompt === 'boolean' ? input.showResumePrompt : base.showResumePrompt,
    showFollowingNav: typeof input.showFollowingNav === 'boolean' ? input.showFollowingNav : base.showFollowingNav,
    showRankingNav: typeof input.showRankingNav === 'boolean' ? input.showRankingNav : base.showRankingNav,
    lastFeedCategory: normalizeFeedCategory(input.lastFeedCategory, base.lastFeedCategory),
    mobileNavPosition: normalizeMobileNavPosition(input.mobileNavPosition, base.mobileNavPosition),
    preferredVideoQuality: normalizePreferredVideoQuality(input.preferredVideoQuality, base.preferredVideoQuality),
    preferredAudioQuality: normalizePreferredAudioQuality(input.preferredAudioQuality, base.preferredAudioQuality),
    preferredLiveQuality: normalizePreferredLiveQuality(input.preferredLiveQuality, base.preferredLiveQuality),
    restoreQueueOnLaunch: typeof input.restoreQueueOnLaunch === 'boolean' ? input.restoreQueueOnLaunch : base.restoreQueueOnLaunch,
    showVideoChapters: typeof input.showVideoChapters === 'boolean' ? input.showVideoChapters : base.showVideoChapters,
    showMessagesNav: typeof input.showMessagesNav === 'boolean' ? input.showMessagesNav : base.showMessagesNav,
    showLiveNav: typeof input.showLiveNav === 'boolean' ? input.showLiveNav : base.showLiveNav,
    showDownloadsNav: typeof input.showDownloadsNav === 'boolean' ? input.showDownloadsNav : base.showDownloadsNav,
    syncCloudHistory: typeof input.syncCloudHistory === 'boolean' ? input.syncCloudHistory : base.syncCloudHistory,
    enablePlayerGestures: typeof input.enablePlayerGestures === 'boolean' ? input.enablePlayerGestures : (base.enablePlayerGestures ?? true),
  }
}

export const useSettingsStore = defineStore('settings', {
  state: (): { settings: AppSettings } => ({ settings: createDefaultSettings() }),
  getters: {
    showHomeCategories: (state): boolean => state.settings.showHomeCategories,
    showSearchDiscovery: (state): boolean => state.settings.showSearchDiscovery,
    showDanmaku: (state): boolean => state.settings.showDanmaku,
    showSubtitles: (state): boolean => state.settings.showSubtitles,
    autoPlayNext: (state): boolean => state.settings.autoPlayNext,
    enableMiniPlayer: (state): boolean => state.settings.enableMiniPlayer,
    showComments: (state): boolean => state.settings.showComments,
    showRelated: (state): boolean => state.settings.showRelated,
    showCommentBadges: (state): boolean => state.settings.showCommentBadges,
    showResumePrompt: (state): boolean => state.settings.showResumePrompt,
    showFollowingNav: (state): boolean => state.settings.showFollowingNav,
    showRankingNav: (state): boolean => state.settings.showRankingNav,
    lastFeedCategory: (state): FeedCategory => state.settings.lastFeedCategory,
    mobileNavPosition: (state): MobileNavPosition => state.settings.mobileNavPosition,
    preferredVideoQuality: (state): PreferredVideoQuality => state.settings.preferredVideoQuality,
    preferredAudioQuality: (state): PreferredAudioQuality => state.settings.preferredAudioQuality,
    preferredLiveQuality: (state): number => state.settings.preferredLiveQuality ?? 0,
    restoreQueueOnLaunch: (state): boolean => state.settings.restoreQueueOnLaunch,
    showVideoChapters: (state): boolean => state.settings.showVideoChapters,
    showMessagesNav: (state): boolean => state.settings.showMessagesNav,
    showLiveNav: (state): boolean => state.settings.showLiveNav,
    showDownloadsNav: (state): boolean => state.settings.showDownloadsNav,
    syncCloudHistory: (state): boolean => state.settings.syncCloudHistory,
    enablePlayerGestures: (state): boolean => state.settings.enablePlayerGestures ?? true,
  },
  actions: {
    hydrate(settings: Partial<AppSettings>) {
      this.settings = normalizeSettings(settings, createDefaultSettings(), this.settings)
    },
    replace(settings: Partial<AppSettings>) {
      this.settings = normalizeSettings(settings, createDefaultSettings(), this.settings)
    },
    patch(partial: Partial<AppSettings>) {
      this.settings = normalizeSettings(partial, this.settings, this.settings)
    },
    setSwitch(key: FeatureSwitchKey, value: boolean) {
      this.patch({ [key]: value } as Partial<AppSettings>)
    },
  },
})
