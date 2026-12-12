import { defineStore } from 'pinia'
import {
  DEFAULT_AUDIO_EFFECTS_STATE,
  type AppSettings,
  type AudioEffectsState,
  type ThemeMode,
} from '@/types/app'
import { DEFAULT_DANMAKU_SETTINGS, type DanmakuSettings } from '@/types/danmaku'
import type { PlayMode } from '@/types/queue'

function cloneAudioEffects(source?: Partial<AudioEffectsState>): AudioEffectsState {
  const bands = Array.isArray(source?.bands) && source.bands.length === 10
    ? [...source.bands]
    : [...DEFAULT_AUDIO_EFFECTS_STATE.bands]
  return {
    enabled: source?.enabled ?? DEFAULT_AUDIO_EFFECTS_STATE.enabled,
    preset: source?.preset ?? DEFAULT_AUDIO_EFFECTS_STATE.preset,
    bands,
    bassBoost: source?.bassBoost ?? DEFAULT_AUDIO_EFFECTS_STATE.bassBoost,
    stereoWidth: source?.stereoWidth ?? DEFAULT_AUDIO_EFFECTS_STATE.stereoWidth,
    reverb: source?.reverb ?? DEFAULT_AUDIO_EFFECTS_STATE.reverb,
  }
}

function cloneDanmaku(source?: Partial<DanmakuSettings>): DanmakuSettings {
  return {
    ...DEFAULT_DANMAKU_SETTINGS,
    ...source,
  }
}

function createDefaultSettings(): AppSettings {
  return {
    resumePlayback: true,
    followSystem: false,
    themeMode: 'light',
    autoNext: true,
    playMode: 'order',
    danmaku: cloneDanmaku(),
    audioEffects: cloneAudioEffects(),
  }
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

function normalizeSettings(input: Partial<AppSettings>, base: AppSettings, current: AppSettings): AppSettings {
  const { themeMode, followSystem } = resolveAppearance(input, base, current)
  const playMode: PlayMode =
    input.playMode === 'order' || input.playMode === 'single' || input.playMode === 'loop' || input.playMode === 'shuffle'
      ? input.playMode
      : base.playMode

  return {
    resumePlayback: typeof input.resumePlayback === 'boolean' ? input.resumePlayback : base.resumePlayback,
    followSystem,
    themeMode,
    autoNext: typeof input.autoNext === 'boolean' ? input.autoNext : base.autoNext,
    playMode,
    danmaku: input.danmaku ? cloneDanmaku({ ...base.danmaku, ...input.danmaku }) : cloneDanmaku(base.danmaku),
    audioEffects: input.audioEffects ? cloneAudioEffects(input.audioEffects) : cloneAudioEffects(base.audioEffects),
  }
}

export const useSettingsStore = defineStore('settings', {
  state: (): { settings: AppSettings } => ({ settings: createDefaultSettings() }),
  actions: {
    replace(settings: Partial<AppSettings>) {
      this.settings = normalizeSettings(settings, createDefaultSettings(), this.settings)
    },
    patch(partial: Partial<AppSettings>) {
      this.settings = normalizeSettings(partial, this.settings, this.settings)
    },
  },
})
