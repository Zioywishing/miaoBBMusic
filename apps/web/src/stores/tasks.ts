import { defineStore } from 'pinia'
import type { AppTask } from '@/types/app'

export const useTaskStore = defineStore('tasks', {
  state: (): { tasks: AppTask[] } => ({ tasks: [] }),
  actions: {
    replace(tasks: AppTask[]) {
      this.tasks = tasks
    },
  },
})
