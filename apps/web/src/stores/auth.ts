import { defineStore } from 'pinia'
import type { AppUser, AuthStatus } from '@/types/app'

export const useAuthStore = defineStore('auth', {
  state: (): {
    status: AuthStatus
    user: AppUser | null
    sessionExpired: boolean
  } => ({
    status: 'anonymous',
    user: null,
    sessionExpired: false,
  }),
  actions: {
    replace(status: AuthStatus, user: AppUser | null) {
      this.status = status
      this.user = user
      this.sessionExpired = false
    },
    markSessionExpired() {
      this.sessionExpired = true
    },
    clearSessionExpired() {
      this.sessionExpired = false
    },
  },
})
