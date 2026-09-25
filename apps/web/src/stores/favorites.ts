import { defineStore } from 'pinia'
import type { FavoriteTreeNode, FavoriteVideoModel } from '@/types/app'

function createEmptyTree(): FavoriteTreeNode {
  return { nodeId: 'root', label: '本地收藏', nodes: [], videoIds: [] }
}

export const useFavoriteStore = defineStore('favorites', {
  state: (): { tree: FavoriteTreeNode; videos: Record<string, FavoriteVideoModel>; revision: string } => ({ tree: createEmptyTree(), videos: {}, revision: '0' }),
  actions: {
    replace(tree: FavoriteTreeNode, revision: string, videos?: FavoriteVideoModel[]) {
      this.tree = tree
      if (videos) this.videos = Object.fromEntries(videos.map((video) => [video.videoId, video]))
      this.revision = revision
    },
  },
})
