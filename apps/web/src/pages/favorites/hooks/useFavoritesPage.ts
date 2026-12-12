import { computed, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useFavoriteStore } from '@/stores/favorites'
import { useMediaStore } from '@/stores/media'
import { useQueueStore } from '@/stores/queue'
import type { FavoriteTreeNode } from '@/types/app'
import type { QueueItem } from '@/types/queue'

function findNode(root: FavoriteTreeNode, nodeId: string): FavoriteTreeNode | null {
  if (root.nodeId === nodeId) return root
  for (const node of root.nodes) {
    const found = findNode(node, nodeId)
    if (found) return found
  }
  return null
}

export function useFavoritesPage(
  services: NativeServices,
  navigate?: (path: string) => void,
) {
  const store = useFavoriteStore()
  const queueStore = useQueueStore()
  const mediaStore = useMediaStore()
  const selectedNodeId = ref(store.tree.nodes[0]?.nodeId ?? store.tree.nodeId)
  const dialogMode = ref<'create' | 'rename' | null>(null)
  const deleteDialogOpen = ref(false)
  const folderName = ref('')
  const pending = ref('')
  const message = ref('')
  const notice = ref('')

  function buildSelectedQueueItems(): QueueItem[] {
    const selectedNode = findNode(store.tree, selectedNodeId.value)
    return (selectedNode?.videoIds ?? []).flatMap((videoId) => {
      const video = store.videos[videoId]
      if (!video) return []
      return [
        {
          videoId,
          partId: '',
          title: video.title,
          authorName: video.authorName,
          coverId: video.coverId,
          durationMs: video.durationMs,
        },
      ]
    })
  }

  const actions = {
    selectNode(nodeId: string) {
      selectedNodeId.value = nodeId
      notice.value = ''
    },
    openCreate() {
      dialogMode.value = 'create'
      folderName.value = ''
    },
    openRename() {
      const selected = findNode(store.tree, selectedNodeId.value)
      if (!selected || selected.nodeId === store.tree.nodeId) return
      folderName.value = selected.label
      dialogMode.value = 'rename'
    },
    closeCreate() {
      dialogMode.value = null
      folderName.value = ''
    },
    setFolderName(value: string) {
      folderName.value = value
    },
    async createFolder(label: string) {
      const created = await services.favorites.createFolder({ label, parentNodeId: selectedNodeId.value })
      selectedNodeId.value = selectedNodeId.value
      return created.nodeId
    },
    async submitFolder() {
      if (!folderName.value.trim() || pending.value) return
      pending.value = 'folder'
      message.value = ''
      try {
        if (dialogMode.value === 'rename') await actions.renameNode(selectedNodeId.value, folderName.value.trim())
        else await actions.createFolder(folderName.value.trim())
        folderName.value = ''
        dialogMode.value = null
      } catch {
        message.value = '收藏夹保存失败，请重试。'
      } finally {
        pending.value = ''
      }
    },
    async createPendingFolder() {
      await actions.submitFolder()
    },
    openDelete() {
      if (selectedNodeId.value !== store.tree.nodeId) deleteDialogOpen.value = true
    },
    closeDelete() {
      deleteDialogOpen.value = false
    },
    async confirmDelete() {
      if (pending.value) return
      pending.value = 'delete'
      message.value = ''
      try {
        await services.favorites.deleteNode(selectedNodeId.value)
        selectedNodeId.value = store.tree.nodeId
        deleteDialogOpen.value = false
      } catch {
        message.value = '删除收藏夹失败，请重试。'
      } finally {
        pending.value = ''
      }
    },
    addVideo: (nodeId: string, videoId: string) => services.favorites.addVideo({ nodeId, videoId }),
    async removeVideo(nodeId: string, videoId: string) {
      if (pending.value) return
      pending.value = `remove:${videoId}`
      message.value = ''
      try {
        return await services.favorites.removeVideo({ nodeId, videoId })
      } catch {
        message.value = '移除收藏失败，请重试。'
      } finally {
        pending.value = ''
      }
    },
    renameNode: (nodeId: string, label: string) => services.favorites.renameNode({ nodeId, label }),
    deleteNode: (nodeId: string) => services.favorites.deleteNode(nodeId),
    playAll() {
      const items = buildSelectedQueueItems()
      if (!items.length) return
      queueStore.setQueue(items, 0)
      const first = items[0]!
      mediaStore.remember({
        mediaKey: first.videoId,
        title: first.title,
        authorName: first.authorName,
        coverUrl: first.coverId ?? '',
      })
      notice.value = ''
      navigate?.(`/video/${encodeURIComponent(first.videoId)}`)
    },
    enqueueAll() {
      const items = buildSelectedQueueItems()
      if (!items.length) return
      queueStore.enqueueAll(items)
      notice.value = `已加入 ${items.length} 个视频到播放队列`
    },
    clearNotice() {
      notice.value = ''
    },
  }

  return {
    vm: computed(() => {
      const selectedNode = findNode(store.tree, selectedNodeId.value)
      return {
        tree: store.tree,
        selectedNode,
        selectedVideos: (selectedNode?.videoIds ?? []).flatMap((videoId) => {
          const video = store.videos[videoId]
          return video
            ? [
                {
                  videoId,
                  title: video.title,
                  authorName: video.authorName,
                  coverUrl: video.coverId,
                  durationLabel: formatDuration(video.durationMs),
                },
              ]
            : []
        }),
        selectedNodeId: selectedNodeId.value,
        dialogOpen: dialogMode.value !== null,
        dialogMode: dialogMode.value ?? 'create',
        deleteDialogOpen: deleteDialogOpen.value,
        folderName: folderName.value,
        pending: pending.value,
        message: message.value,
        notice: notice.value,
      }
    }),
    actions,
  }
}

function formatDuration(value: number): string {
  return `${Math.floor(value / 60_000)}:${String(Math.floor((value % 60_000) / 1_000)).padStart(2, '0')}`
}
