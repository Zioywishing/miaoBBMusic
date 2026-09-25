import { defineStore } from 'pinia'
import type { AppSettings } from '@/types/app'

const DEFAULT_SETTINGS: AppSettings = { wifiOnly: true, resumePlayback: true, autoProfile: true, followSystem: true }

export const useSettingsStore = defineStore('settings', {
  state: (): { settings: AppSettings } => ({ settings: { ...DEFAULT_SETTINGS } }),
  actions: {
    replace(settings: AppSettings) {
      this.settings = settings
    },
  },
})
