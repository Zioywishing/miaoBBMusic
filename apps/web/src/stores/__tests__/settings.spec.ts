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
    expect(store.settings.audioEffects.preset).toBe('flat')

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

    // Patching danmaku and audioEffects preserves sibling fields and clones bands
    const bands = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    store.patch({
      danmaku: { ...store.settings.danmaku, opacity: 0.5 },
      audioEffects: { ...store.settings.audioEffects, enabled: true, preset: 'custom', bands },
    })
    bands[0] = -12
    expect(store.settings.danmaku.opacity).toBe(0.5)
    expect(store.settings.audioEffects.bands[0]).toBe(1)

    // Invalid partial replace falls back safely to defaults
    store.replace({ audioEffects: { enabled: true, preset: 'vocal', bands: [1, 2], bassBoost: 5, stereoWidth: 100, reverb: 0 } })
    expect(store.settings.audioEffects.bands).toHaveLength(10)
    store.patch({})
    expect(store.settings.themeMode).toBe('light')
  })
})
