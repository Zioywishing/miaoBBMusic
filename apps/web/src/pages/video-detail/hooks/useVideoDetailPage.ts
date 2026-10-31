import { computed, getCurrentScope, onScopeDispose, ref, toValue, type MaybeRefOrGetter } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import type { VideoDetailModel } from '@/types/app'
import type { VideoDetailViewModel } from '@/pages/video-detail/types'
import { usePlayerStore } from '@/stores/player'
import { useFavoriteStore } from '@/stores/favorites'

export function useVideoDetailPage(services: NativeServices, videoId: MaybeRefOrGetter<string>, navigate: (path: string) => void) {
  const playerStore = usePlayerStore()
  const favoriteStore = useFavoriteStore()
  const detail = ref<VideoDetailModel | null>(null)
  const status = ref<'loading' | 'ready' | 'error'>('loading')
  const favoriteDialogOpen = ref(false)
  const selectedFavoriteNodeId = ref(favoriteStore.tree.nodeId)
  let loadIntent = 0, playIntent = 0, disposed = false
  if (getCurrentScope()) onScopeDispose(() => { disposed = true; loadIntent++; playIntent++ })

  async function load() {
    const intent = ++loadIntent, id = toValue(videoId)
    playIntent++
    status.value = 'loading'
    try {
      const result = await services.catalog.getVideo(id)
      if (disposed || intent !== loadIntent || id !== toValue(videoId)) return
      detail.value = result
      status.value = 'ready'
    } catch {
      if (!disposed && intent === loadIntent && id === toValue(videoId)) status.value = 'error'
    }
  }

  async function play(partId: string) {
    const intent = ++playIntent, id = toValue(videoId)
    const session = await services.playback.create({ videoId: id, partId })
    if (disposed || intent !== playIntent || id !== toValue(videoId)) return
    playerStore.replace(session)
    navigate('/player')
  }

  async function addFavorite() {
    await services.favorites.addVideo({ nodeId: selectedFavoriteNodeId.value, videoId: toValue(videoId) })
    favoriteDialogOpen.value = false
  }

  return {
    vm: computed(() => ({
      status: status.value,
      detail: detail.value ? mapDetail(detail.value) : null,
      favoriteDialogOpen: favoriteDialogOpen.value,
      favoriteFolders: flattenFolders(favoriteStore.tree),
      selectedFavoriteNodeId: selectedFavoriteNodeId.value,
      alreadyFavorite: containsVideo(favoriteStore.tree, toValue(videoId)),
    })),
    actions: {
      load,
      play,
      deactivate: () => { playIntent++; favoriteDialogOpen.value = false },
      back: () => navigate('/search'),
      openFavorite: () => { favoriteDialogOpen.value = true },
      closeFavorite: () => { favoriteDialogOpen.value = false },
      selectFavoriteFolder: (nodeId: string) => { selectedFavoriteNodeId.value = nodeId },
      addFavorite,
    },
  }
}

function mapDetail(detail: VideoDetailModel): VideoDetailViewModel {
  return {
    videoId: detail.videoId,
    title: detail.title,
    coverUrl: detail.coverId,
    authorName: detail.authorName,
    durationLabel: formatDuration(detail.durationMs),
    tone: detail.tone,
    description: detail.description,
    partCountLabel: `共 ${detail.parts.length} P`,
    multipart: detail.parts.length > 1,
    parts: detail.parts.map((part) => ({
      partId: part.partId,
      label: part.label,
      durationLabel: formatDuration(part.durationMs),
    })),
  }
}

function flattenFolders(root: import('@/types/app').FavoriteTreeNode, depth = 0): import('@/pages/video-detail/types').FavoriteFolderOption[] {
  return [{ nodeId: root.nodeId, label: root.label, depth }, ...root.nodes.flatMap((node) => flattenFolders(node, depth + 1))]
}

function containsVideo(root: import('@/types/app').FavoriteTreeNode, videoId: string): boolean {
  return root.videoIds.includes(videoId) || root.nodes.some((node) => containsVideo(node, videoId))
}

function formatDuration(value: number): string {
  return `${Math.floor(value / 60_000)}:${String(Math.floor(value % 60_000 / 1_000)).padStart(2, '0')}`
}
