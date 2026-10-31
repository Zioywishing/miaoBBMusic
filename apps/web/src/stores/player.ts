import { defineStore } from 'pinia'
import type { PlayerSession } from '@/types/app'

export const usePlayerStore = defineStore('player', {
  state: (): { session: PlayerSession | null; playbackIntent: boolean } => ({ session: null, playbackIntent: false }),
  actions: {
    replace(session: PlayerSession | null) {
      this.session = session
      this.playbackIntent = !!session
    },
  },
})
