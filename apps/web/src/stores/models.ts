import { defineStore } from 'pinia'
import type { InferenceRuntime, ModelItem } from '@/types/app'

export const useModelStore = defineStore('models', {
  state: (): { models: ModelItem[]; inferenceRuntime: InferenceRuntime } => ({
    models: [],
    inferenceRuntime: { deviceKind: 'cpu', provider: 'CPU', accelerated: false },
  }),
  actions: {
    replace(models: ModelItem[]) {
      this.models = models
    },
    replaceRuntime(runtime: InferenceRuntime) {
      this.inferenceRuntime = runtime
    },
    markInstalling(modelId: string) {
      this.models = this.models.map((model) => model.modelId === modelId
        ? { ...model, status: 'installing', progress: 0 }
        : model)
    },
  },
})
