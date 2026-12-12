import { defineStore } from 'pinia'

export interface MediaPreview { mediaKey: string; title: string; authorName: string; coverUrl: string }

// A provider-neutral presentation seed: entering content never waits for detail I/O.
export const useMediaStore = defineStore('media', {
  state: (): { previews: Record<string, MediaPreview> } => ({ previews: {} }),
  actions: {
    remember(preview: MediaPreview) {
      delete this.previews[preview.mediaKey]
      this.previews[preview.mediaKey] = preview
      const oldest = Object.keys(this.previews)[0]
      if (Object.keys(this.previews).length > 24 && oldest) delete this.previews[oldest]
    },
  },
})
