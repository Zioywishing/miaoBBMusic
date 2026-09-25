import { defineStore } from 'pinia'
import type { HostPlatform } from '@/types/app'

export const useAppStore = defineStore('app', {
  state: (): { ready: boolean; platform: HostPlatform; revision: string } => ({ ready: false, platform: 'browser', revision: '0' }),
  actions: {
    replace(platform: HostPlatform, revision: string) {
      this.platform = platform
      this.revision = revision
      this.ready = true
    },
  },
})
