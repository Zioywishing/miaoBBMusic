import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it } from 'vitest'
import { useSettingsStore } from '@/stores/settings'

describe('useSettingsStore', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('hydrates Sprint 3.5 minimalist defaults and syncs legacy aliases bidirectionally', () => {
    const store = useSettingsStore()

    // Core appearance & defaults
    expect(store.settings.themeMode).toBe('light')
    expect(store.settings.followSystem).toBe(false)
    expect(store.settings.playMode).toBe('order')
    expect(store.settings.subtitlePreferredLan).toBe('zh-CN')

    // 7 default-OFF switches
    expect(store.settings.showHomeCategories).toBe(false)
    expect(store.settings.showSearchDiscovery).toBe(false)
    expect(store.settings.showDanmaku).toBe(false)
    expect(store.settings.danmaku.enabled).toBe(false)
    expect(store.settings.showSubtitles).toBe(false)
    expect(store.settings.subtitleEnabled).toBe(false)
    expect(store.settings.autoPlayNext).toBe(false)
    expect(store.settings.autoNext).toBe(false)
    expect(store.settings.showCommentBadges).toBe(false)
    expect(store.settings.showResumePrompt).toBe(false)
    expect(store.settings.showFollowingNav).toBe(false)
    expect(store.settings.showRankingNav).toBe(false)

    // 3 default-ON switches
    expect(store.settings.enableMiniPlayer).toBe(true)
    expect(store.settings.showComments).toBe(true)
    expect(store.settings.showRelated).toBe(true)

    // Legacy followSystem-only replace derives themeMode
    store.replace({ resumePlayback: false, followSystem: true })
    expect(store.settings.themeMode).toBe('system')
    expect(store.settings.followSystem).toBe(true)
    expect(store.settings.resumePlayback).toBe(false)

    // Alias sync: autoNext <-> autoPlayNext, subtitleEnabled <-> showSubtitles
    store.patch({ autoNext: true, subtitleEnabled: true })
    expect(store.settings.autoPlayNext).toBe(true)
    expect(store.settings.autoNext).toBe(true)
    expect(store.settings.showSubtitles).toBe(true)
    expect(store.settings.subtitleEnabled).toBe(true)

    store.setSwitch('autoPlayNext', false)
    store.setSwitch('showSubtitles', false)
    expect(store.settings.autoNext).toBe(false)
    expect(store.settings.subtitleEnabled).toBe(false)

    // showDanmaku controls runtime danmaku.enabled cleanly
    store.setSwitch('showDanmaku', true)
    expect(store.settings.showDanmaku).toBe(true)
    expect(store.settings.danmaku.enabled).toBe(true)
    store.patch({ danmaku: { ...store.settings.danmaku, opacity: 0.5, enabled: false } })
    expect(store.settings.showDanmaku).toBe(true)
    expect(store.settings.danmaku.enabled).toBe(false)
    expect(store.settings.danmaku.opacity).toBe(0.5)

    store.setSwitch('showDanmaku', false)
    expect(store.settings.danmaku.enabled).toBe(false)

    // hydrate() restores exact defaults for omitted fields
    store.hydrate({ showHomeCategories: true, enableMiniPlayer: false })
    expect(store.settings.showHomeCategories).toBe(true)
    expect(store.settings.enableMiniPlayer).toBe(false)
    expect(store.settings.showSearchDiscovery).toBe(false)
    expect(store.settings.showComments).toBe(true)
    expect(store.settings.lastFeedCategory).toBe('rcmd')
    expect(store.settings.mobileNavPosition).toBe('auto')

    // Sprint 5: lastFeedCategory & mobileNavPosition normalization
    store.patch({ lastFeedCategory: 'music', mobileNavPosition: 'bottom' })
    expect(store.lastFeedCategory).toBe('music')
    expect(store.mobileNavPosition).toBe('bottom')
    store.patch({ lastFeedCategory: 'recommend' as unknown as typeof store.settings.lastFeedCategory })
    expect(store.lastFeedCategory).toBe('rcmd')
    store.patch({ mobileNavPosition: 'invalid' as unknown as typeof store.settings.mobileNavPosition })
    expect(store.mobileNavPosition).toBe('bottom')
  })
})
