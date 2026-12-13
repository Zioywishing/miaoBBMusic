import { computed, ref } from 'vue'
import { openTextFile, saveTextFile } from '@/hybrid/FileTransfer'
import type { NativeServices } from '@/services/NativeServices'
import { AppError } from '@/types/app'
import { useFavoriteStore } from '@/stores/favorites'
import { useMediaStore } from '@/stores/media'
import { useQueueStore } from '@/stores/queue'
import type { FavoriteTreeNode } from '@/types/app'
import type { LocalFavoriteSortKey } from '@/pages/favorites/types'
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
  const localQuery = ref('')
  const localSort = ref<LocalFavoriteSortKey>('added')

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
      localQuery.value = ''
      notice.value = ''
    },
    setLocalQuery(value: string) {
      localQuery.value = value
    },
    clearLocalQuery() {
      localQuery.value = ''
    },
    setLocalSort(sort: LocalFavoriteSortKey) {
      localSort.value = sort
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
    async exportM3u8() {
      if (pending.value) return
      pending.value = 'export-m3u8'
      message.value = ''
      notice.value = ''
      try {
        const result = await services.library.exportM3u8(selectedNodeId.value)
        const saved = await saveTextFile(services, {
          suggestedName: result.filename,
          content: result.content,
          mimeType: result.mimeType,
          filters: [{ name: 'M3U8 歌单', extensions: ['m3u8'] }],
        })
        if (saved.saved) {
          notice.value = `已导出 ${result.count} 个视频到 ${result.filename}`
        }
      } catch (error) {
        message.value = error instanceof AppError && error.message !== error.code
          ? error.message
          : '导出 M3U8 歌单失败，请重试。'
      } finally {
        pending.value = ''
      }
    },
    async exportJson() {
      if (pending.value) return
      pending.value = 'export-json'
      message.value = ''
      notice.value = ''
      try {
        const result = await services.library.exportJson()
        const saved = await saveTextFile(services, {
          suggestedName: result.filename,
          content: result.content,
          mimeType: result.mimeType,
          filters: [{ name: 'MiaoMusic 备份', extensions: ['json'] }],
        })
        if (saved.saved) {
          notice.value = `已导出备份（${result.stats.folders} 个收藏夹、${result.stats.videos} 个视频、${result.stats.bookmarks} 条书签）`
        }
      } catch (error) {
        message.value = error instanceof AppError && error.message !== error.code
          ? error.message
          : '导出备份失败，请重试。'
      } finally {
        pending.value = ''
      }
    },
    async importJson() {
      if (pending.value) return
      pending.value = 'import-json'
      message.value = ''
      notice.value = ''
      try {
        const file = await openTextFile(services, {
          accept: '.json,.miaomusic.json,application/json',
          filters: [{ name: 'MiaoMusic 备份', extensions: ['json'] }],
        })
        if (file.canceled || file.content === undefined) return
        const result = await services.library.importJson({ content: file.content, mode: 'merge' })
        const dupPart = result.skippedDuplicates > 0 ? `（跳过 ${result.skippedDuplicates} 条重复）` : ''
        notice.value = `已导入 ${result.importedFolders} 个收藏夹、${result.importedVideos} 个视频、${result.importedBookmarks} 条片段书签${dupPart}`
      } catch (error) {
        if (error instanceof AppError && error.code === 'INVALID_BACKUP_FORMAT') {
          message.value = '备份文件格式无效，请选择 MiaoMusic 导出的 JSON 备份文件。'
        } else if (error instanceof AppError && error.code === 'BACKUP_TOO_LARGE') {
          message.value = '备份文件超过 5 MB 限制，无法导入。'
        } else {
          message.value = '导入备份失败，请重试。'
        }
      } finally {
        pending.value = ''
      }
    },
    clearNotice() {
      notice.value = ''
    },
  }

  return {
    vm: computed(() => {
      const selectedNode = findNode(store.tree, selectedNodeId.value)
      const rawVideos = (selectedNode?.videoIds ?? []).flatMap((videoId) => {
        const video = store.videos[videoId]
        return video
          ? [
              {
                videoId,
                title: video.title,
                authorName: video.authorName,
                coverUrl: video.coverId,
                durationMs: video.durationMs,
                durationLabel: formatDuration(video.durationMs),
              },
            ]
          : []
      })
      const trimmedQuery = localQuery.value.trim().toLowerCase()
      const filtered = trimmedQuery
        ? rawVideos.filter(
            (item) =>
              item.title.toLowerCase().includes(trimmedQuery)
              || item.authorName.toLowerCase().includes(trimmedQuery),
          )
        : rawVideos
      const sorted = localSort.value === 'added' ? filtered : [...filtered]
      if (localSort.value === 'title') {
        sorted.sort((a, b) => a.title.localeCompare(b.title, 'zh-CN'))
      } else if (localSort.value === 'author') {
        sorted.sort(
          (a, b) => a.authorName.localeCompare(b.authorName, 'zh-CN') || a.title.localeCompare(b.title, 'zh-CN'),
        )
      } else if (localSort.value === 'duration') {
        sorted.sort((a, b) => b.durationMs - a.durationMs)
      }
      const selectedVideos = sorted.map(({ durationMs: _durationMs, ...view }) => view)

      return {
        tree: store.tree,
        selectedNode,
        selectedVideos,
        totalVideoCount: rawVideos.length,
        showLocalControls: rawVideos.length >= 12 || trimmedQuery.length > 0,
        localQuery: localQuery.value,
        localSort: localSort.value,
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
