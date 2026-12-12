import { computed, getCurrentScope, onScopeDispose, ref, toValue, type MaybeRefOrGetter } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import type { VideoDetailModel } from '@/types/app'
import type { VideoDetailViewModel } from '@/pages/video-detail/types'
import { usePlayerStore } from '@/stores/player'
import { useFavoriteStore } from '@/stores/favorites'
import { useMediaStore } from '@/stores/media'
import { useSettingsStore } from '@/stores/settings'

export function useVideoDetailPage(services: NativeServices, videoId: MaybeRefOrGetter<string>, navigate: (path: string) => void) {
  const playerStore = usePlayerStore()
  const favoriteStore = useFavoriteStore()
  const mediaStore = useMediaStore()
  const settingsStore = useSettingsStore()
  const playbackStarted = ref(false), playPending = ref(''), favoritePending = ref(false), message = ref('')
  const playError = ref(false)
  const detail = ref<VideoDetailModel | null>(null)
  const status = ref<'loading' | 'ready' | 'error'>('loading')
  const favoriteDialogOpen = ref(false)
  const selectedFavoriteNodeId = ref(favoriteStore.tree.nodeId)
  let loadIntent = 0, playIntent = 0, disposed = false
  let autoplayAttempted = false
  if (getCurrentScope()) onScopeDispose(() => { disposed = true; loadIntent++; playIntent++ })

  async function load() {
    const intent = ++loadIntent, id = toValue(videoId)
    playIntent++
    autoplayAttempted = false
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
    playPending.value = partId; playError.value = false; message.value = ''
    try {
      const session = await services.playback.create({ videoId: id, partId }, detail.value ?? undefined)
      if (disposed || intent !== playIntent || id !== toValue(videoId)) return
      playerStore.replace(session)
      playbackStarted.value = true
    } catch { if (!disposed && intent === playIntent) { playError.value = true; message.value = '暂时无法开始播放，请重试。' } }
    finally { if (intent === playIntent) playPending.value = '' }
  }

  async function autoplay() {
    if (disposed || autoplayAttempted || playbackStarted.value || playPending.value || status.value !== 'ready') return
    const part = detail.value?.parts[0]
    if (!part) return
    autoplayAttempted = true
    const session = playerStore.session
    if (settingsStore.settings.resumePlayback && session?.videoId === toValue(videoId) && detail.value?.parts.some(part => part.partId === session.partId)) {
      playerStore.playbackIntent = true
      playbackStarted.value = true
    } else await play(part.partId)
  }

  async function addFavorite() {
    if (favoritePending.value) return
    favoritePending.value = true; message.value = ''
    try { await services.favorites.addVideo({ nodeId: selectedFavoriteNodeId.value, videoId: toValue(videoId) }); favoriteDialogOpen.value = false }
    catch { message.value = '收藏失败，请重试。' }
    finally { favoritePending.value = false }
  }

  return {
    vm: computed(() => ({
      status: status.value,
      detail: detail.value ? { ...mapDetail(detail.value), coverUrl: mediaStore.previews[toValue(videoId)]?.coverUrl ?? detail.value.coverId } : null,
      preview: mediaStore.previews[toValue(videoId)] ?? null,
      playbackStarted: playbackStarted.value,
      playPending: playPending.value,
      playError: playError.value,
      favoritePending: favoritePending.value,
      message: message.value,
      favoriteDialogOpen: favoriteDialogOpen.value,
      favoriteFolders: flattenFolders(favoriteStore.tree),
      selectedFavoriteNodeId: selectedFavoriteNodeId.value,
      alreadyFavorite: containsVideo(favoriteStore.tree, toValue(videoId)),
    })),
    actions: {
      load,
      play,
      autoplay,
      retryAutoplay: () => { autoplayAttempted = false; return autoplay() },
      deactivate: () => { playIntent++; autoplayAttempted = false; playPending.value = ''; playbackStarted.value = false; favoriteDialogOpen.value = false },
      resume: () => { if (playerStore.session?.videoId === toValue(videoId)) playbackStarted.value = true },
      stopPlayback: () => { playbackStarted.value = false },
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
