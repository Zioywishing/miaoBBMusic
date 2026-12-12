import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it } from 'vitest'
import { useSettingsStore } from '@/stores/settings'

describe('useSettingsStore', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('hydrates defaults, syncs themeMode with followSystem, and patches nested settings cleanly', () => {
    const store = useSettingsStore()
    expect(store.settings.themeMode).toBe('light')
    expect(store.settings.followSystem).toBe(false)
    expect(store.settings.autoNext).toBe(true)
    expect(store.settings.playMode).toBe('order')
    expect(store.settings.danmaku.enabled).toBe(true)
    expect(store.settings.subtitleEnabled).toBe(true)
    expect(store.settings.subtitlePreferredLan).toBe('zh-CN')

    // Legacy followSystem-only replace derives themeMode
    store.replace({ resumePlayback: false, followSystem: true })
    expect(store.settings.themeMode).toBe('system')
    expect(store.settings.followSystem).toBe(true)
    expect(store.settings.resumePlayback).toBe(false)

    // Explicit themeMode overrides followSystem
    store.patch({ themeMode: 'dark', autoNext: false, playMode: 'shuffle' })
    expect(store.settings.themeMode).toBe('dark')
    expect(store.settings.followSystem).toBe(false)
    expect(store.settings.autoNext).toBe(false)
    expect(store.settings.playMode).toBe('shuffle')

    // Patching danmaku and subtitle preferences preserves sibling fields
    store.patch({
      danmaku: { ...store.settings.danmaku, opacity: 0.5 },
      subtitleEnabled: false,
      subtitlePreferredLan: 'en-US',
    })
    expect(store.settings.danmaku.opacity).toBe(0.5)
    expect(store.settings.subtitleEnabled).toBe(false)
    expect(store.settings.subtitlePreferredLan).toBe('en-US')

    store.replace({})
    expect(store.settings.themeMode).toBe('light')
    expect(store.settings.subtitleEnabled).toBe(true)
  })
})
