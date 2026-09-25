import { defineStore } from 'pinia'
import type { PlayerSession } from '@/types/app'

export const usePlayerStore = defineStore('player', {
  state: (): { session: PlayerSession | null } => ({ session: null }),
  actions: {
    replace(session: PlayerSession | null) {
      this.session = session
    },
  },
})
