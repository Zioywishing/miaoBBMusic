import { defineStore } from 'pinia'
import type { StorageUsage } from '@/types/app'

const EMPTY_STORAGE: StorageUsage = {
  mediaCacheBytes: 0,
  separationBytes: 0,
  modelBytes: 0,
  totalBytes: 0,
}

export const useStorageStore = defineStore('storage', {
  state: (): { usage: StorageUsage } => ({ usage: { ...EMPTY_STORAGE } }),
  actions: {
    replace(usage: StorageUsage) {
      this.usage = usage
    },
  },
})
