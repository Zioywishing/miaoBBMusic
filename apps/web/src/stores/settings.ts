import { defineStore } from 'pinia'
import type { AppSettings } from '@/types/app'

const DEFAULT_SETTINGS: AppSettings = { resumePlayback: true, followSystem: false }

export const useSettingsStore = defineStore('settings', {
  state: (): { settings: AppSettings } => ({ settings: { ...DEFAULT_SETTINGS } }),
  actions: {
    replace(settings: AppSettings) {
      this.settings = settings
    },
  },
})
