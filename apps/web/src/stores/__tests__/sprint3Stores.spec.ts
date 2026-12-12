import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it } from 'vitest'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import { useSleepTimerStore } from '@/stores/sleepTimer'
import { findActiveCueIndex, pickPreferredTrack, useSubtitlesStore } from '@/stores/subtitles'
import type { SubtitleCue, SubtitleTrack } from '@/types/subtitles'

describe('Sprint 3 stores (subtitles, sleepTimer, player, settings)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('performs O(log N) binary search active cue lookup and track preference selection', () => {
    const cues: SubtitleCue[] = [
      { index: 0, fromMs: 1_000, toMs: 4_000, text: 'Line 1' },
      { index: 1, fromMs: 5_000, toMs: 9_000, text: 'Line 2' },
      { index: 2, fromMs: 8_000, toMs: 12_000, text: 'Line 3' },
    ]
    expect(findActiveCueIndex(cues, 500)).toBe(-1)
    expect(findActiveCueIndex(cues, 1_000)).toBe(0)
    expect(findActiveCueIndex(cues, 4_500)).toBe(-1)
    expect(findActiveCueIndex(cues, 6_000)).toBe(1)
    expect(findActiveCueIndex(cues, 8_500)).toBe(2)
    expect(findActiveCueIndex(cues, 12_000)).toBe(-1)

    const tracks: SubtitleTrack[] = [
      { id: '1', lan: 'en-US', lanDoc: 'English', isAi: false, subtitleUrl: 'https://aisubtitle.hdslb.com/1.json' },
      { id: '2', lan: 'ai-zh', lanDoc: 'AI 中文', isAi: true, subtitleUrl: 'https://aisubtitle.hdslb.com/2.json' },
      { id: '3', lan: 'zh-Hans', lanDoc: '中文', isAi: false, subtitleUrl: 'https://aisubtitle.hdslb.com/3.json' },
    ]
    expect(pickPreferredTrack(tracks, 'en-US')?.id).toBe('1')
    expect(pickPreferredTrack(tracks, 'zh-CN')?.id).toBe('3')
    expect(pickPreferredTrack(tracks.slice(0, 2), 'zh-CN')?.id).toBe('2')

    const store = useSubtitlesStore()
    store.setPreference(true, 'zh-CN')
    const chosen = store.setTracks('cid-1', tracks, false)
    expect(chosen?.id).toBe('3')
    store.setCues('https://aisubtitle.hdslb.com/3.json', cues)
    expect(store.activeCueAt(6_000)?.text).toBe('Line 2')
    store.setPreference(false)
    expect(store.activeCueAt(6_000)).toBeNull()
  })

  it('manages sleepTimer countdown, end-of-track, fade, and formatting cleanly', () => {
    const sleep = useSleepTimerStore()
    expect(sleep.isActive).toBe(false)
    expect(sleep.formattedRemaining).toBe('')

    sleep.startCountdown(15, 1_000_000)
    expect(sleep.isActive).toBe(true)
    expect(sleep.formattedRemaining).toBe('15:00')
    sleep.updateRemaining(4_500)
    expect(sleep.formattedRemaining).toBe('00:05')
    sleep.beginFade(0.8)
    expect(sleep.fading).toBe(true)
    expect(sleep.savedVolume).toBe(0.8)
    sleep.complete()
    expect(sleep.isActive).toBe(false)

    sleep.startEndOfTrack()
    expect(sleep.formattedRemaining).toBe('本曲后停')
    sleep.cancel()
    expect(sleep.mode).toBe('off')
  })

  it('tracks audioFocusMode, activeSubtitleText, commandPaletteOpen, and subtitle settings defaults', () => {
    const player = usePlayerStore()
    player.setAudioFocusMode(true)
    player.setActiveSubtitleText('故事的小黄花')
    player.setCommandPaletteOpen(true)
    expect(player.audioFocusMode).toBe(true)
    expect(player.activeSubtitleText).toBe('故事的小黄花')
    expect(player.commandPaletteOpen).toBe(true)

    player.replace(null)
    expect(player.audioFocusMode).toBe(false)
    expect(player.activeSubtitleText).toBe('')
    expect(player.commandPaletteOpen).toBe(true)

    const settings = useSettingsStore()
    expect(settings.settings.subtitleEnabled).toBe(false)
    expect(settings.settings.showSubtitles).toBe(false)
    expect(settings.settings.subtitlePreferredLan).toBe('zh-CN')
    settings.patch({ subtitleEnabled: true, subtitlePreferredLan: 'en-US' })
    expect(settings.settings.subtitleEnabled).toBe(true)
    expect(settings.settings.showSubtitles).toBe(true)
    expect(settings.settings.subtitlePreferredLan).toBe('en-US')
  })
})
