import { defineStore } from 'pinia'
import type { AppUser, AuthStatus } from '@/types/app'

export const useAuthStore = defineStore('auth', {
  state: (): { status: AuthStatus; user: AppUser | null } => ({ status: 'anonymous', user: null }),
  actions: {
    replace(status: AuthStatus, user: AppUser | null) {
      this.status = status
      this.user = user
    },
  },
})
