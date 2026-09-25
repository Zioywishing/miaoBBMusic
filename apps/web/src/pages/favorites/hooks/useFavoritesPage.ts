import { computed, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import type { FavoriteTreeNode } from '@/types/app'
import { useFavoriteStore } from '@/stores/favorites'

function findNode(root: FavoriteTreeNode, nodeId: string): FavoriteTreeNode | null {
  if (root.nodeId === nodeId) return root
  for (const node of root.nodes) {
    const found = findNode(node, nodeId)
    if (found) return found
  }
  return null
}

export function useFavoritesPage(services: NativeServices) {
  const store = useFavoriteStore()
  const selectedNodeId = ref(store.tree.nodes[0]?.nodeId ?? store.tree.nodeId)
  const dialogMode = ref<'create' | 'rename' | null>(null)
  const deleteDialogOpen = ref(false)
  const folderName = ref('')

  const actions = {
    selectNode(nodeId: string) {
      selectedNodeId.value = nodeId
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
      if (!folderName.value.trim()) return
      if (dialogMode.value === 'rename') {
        await actions.renameNode(selectedNodeId.value, folderName.value.trim())
      } else {
        await actions.createFolder(folderName.value.trim())
      }
      folderName.value = ''
      dialogMode.value = null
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
      await services.favorites.deleteNode(selectedNodeId.value)
      selectedNodeId.value = store.tree.nodeId
      deleteDialogOpen.value = false
    },
    addVideo: (nodeId: string, videoId: string) => services.favorites.addVideo({ nodeId, videoId }),
    removeVideo: (nodeId: string, videoId: string) => services.favorites.removeVideo({ nodeId, videoId }),
    renameNode: (nodeId: string, label: string) => services.favorites.renameNode({ nodeId, label }),
    deleteNode: (nodeId: string) => services.favorites.deleteNode(nodeId),
  }

  return {
    vm: computed(() => {
      const selectedNode = findNode(store.tree, selectedNodeId.value)
      return {
        tree: store.tree,
        selectedNode,
        selectedVideos: (selectedNode?.videoIds ?? []).flatMap((videoId) => {
          const video = store.videos[videoId]
          return video ? [{ videoId, title: video.title, authorName: video.authorName, coverUrl: video.coverId, durationLabel: formatDuration(video.durationMs) }] : []
        }),
        selectedNodeId: selectedNodeId.value,
        dialogOpen: dialogMode.value !== null,
        dialogMode: dialogMode.value ?? 'create',
        deleteDialogOpen: deleteDialogOpen.value,
        folderName: folderName.value,
      }
    }),
    actions,
  }
}

function formatDuration(value: number): string {
  return `${Math.floor(value / 60_000)}:${String(Math.floor(value % 60_000 / 1_000)).padStart(2, '0')}`
}
