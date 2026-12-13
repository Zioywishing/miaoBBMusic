import { computed, getCurrentInstance, onActivated, onBeforeUnmount, onDeactivated, ref, watch, type ComponentPublicInstance } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useCloudFavoriteStore } from '@/stores/cloudFavorites'
import { useFavoriteStore } from '@/stores/favorites'
import { useMediaStore } from '@/stores/media'
import { useQueueStore } from '@/stores/queue'
import { AppError, type FavoriteTreeNode } from '@/types/app'
import type { CloudFavoriteResourceItem } from '@/types/cloudFavorites'
import type { QueueItem } from '@/types/queue'
import type {
  CloudFavoritesViewModel,
  CloudFolderView,
  CloudImportProgress,
  CloudVideoView,
  LocalFolderOption,
} from '@/pages/favorites/types'

const PAGE_SIZE = 20
const MAX_IMPORT_PAGES = 50

function isInvalidItem(item: CloudFavoriteResourceItem): boolean {
  return item.invalid || !item.bvid || item.title === '已失效视频'
}

function flattenLocalFolders(node: FavoriteTreeNode, path = ''): LocalFolderOption[] {
  const label = path ? `${path} / ${node.label}` : node.label
  return [{ nodeId: node.nodeId, label }, ...node.nodes.flatMap((child) => flattenLocalFolders(child, label))]
}

export function useCloudFavoritesPage(services: NativeServices, navigate: (path: string) => void) {
  const authStore = useAuthStore()
  const cloudStore = useCloudFavoriteStore()
  const favoriteStore = useFavoriteStore()
  const queueStore = useQueueStore()
  const mediaStore = useMediaStore()

  const mobileDetailOpen = ref(false)
  const foldersAuthExpired = ref(false)
  const loadingMoreFolderId = ref<number | null>(null)
  const refreshingFolderId = ref<number | null>(null)
  const searchingFolderId = ref<number | null>(null)
  const loadMoreError = ref<string | null>(null)
  const searchQuery = ref('')
  const notice = ref('')

  const importDialogOpen = ref(false)
  const importMode = ref<'new' | 'existing'>('new')
  const importFolderName = ref('')
  const importParentNodeId = ref(favoriteStore.tree.nodeId)
  const importTargetNodeId = ref(favoriteStore.tree.nodeId)
  const importError = ref('')
  const importProgress = ref<CloudImportProgress>({
    active: false,
    phase: 'fetching',
    done: 0,
    total: 0,
    skipped: 0,
  })

  let foldersToken = 0
  const resourceTokens = new Map<number, number>()
  const inFlightAppendFolders = new Set<number>()
  let searchTimer: ReturnType<typeof setTimeout> | undefined
  let importCancelled = false
  let observer: IntersectionObserver | null = null
  let trigger: Element | null = null
  let active = true

  function clearSearchTimer() {
    if (searchTimer !== undefined) {
      clearTimeout(searchTimer)
      searchTimer = undefined
    }
  }

  function disconnect() {
    observer?.disconnect()
    observer = null
  }

  function nextResourceToken(folderId: number): number {
    const token = (resourceTokens.get(folderId) ?? 0) + 1
    resourceTokens.set(folderId, token)
    return token
  }

  async function loadFolderResources(
    folderId: number,
    mode: 'initial' | 'refresh' | 'append' | 'search',
    keywordOverride?: string,
  ) {
    // Gate concurrency strictly on 'append' so debounced 'search'/'refresh' ALWAYS supersede stale calls (UXO #5)
    if (mode === 'append' && inFlightAppendFolders.has(folderId)) return
    const existing = cloudStore.bucket(folderId)
    if (mode === 'append' && existing && !existing.hasMore) return

    const keyword = (keywordOverride ?? (mode === 'append' ? existing?.keyword ?? searchQuery.value : searchQuery.value)).trim()
    const token = nextResourceToken(folderId)
    if (mode === 'append') inFlightAppendFolders.add(folderId)
    const nextPage = mode === 'append' ? Math.max(1, existing?.page ?? 1) + 1 : 1

    if (
      mode === 'initial'
      || ((mode === 'refresh' || mode === 'search') && (!existing || existing.items.length === 0))
    ) {
      cloudStore.beginResources(folderId, false, keyword)
    }
    loadMoreError.value = null
    if (mode === 'refresh') refreshingFolderId.value = folderId
    if (mode === 'search') searchingFolderId.value = folderId
    if (mode === 'append') loadingMoreFolderId.value = folderId

    try {
      const result = await services.cloudFavorites.resources({
        folderId,
        page: nextPage,
        pageSize: PAGE_SIZE,
        keyword: keyword || undefined,
      })
      if (resourceTokens.get(folderId) !== token) return
      cloudStore.completeResources(result, mode === 'append', keyword)
    } catch (error) {
      if (resourceTokens.get(folderId) !== token) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
      const text = appError.code === 'AUTH_REQUIRED'
        ? '登录状态已失效，请重新登录'
        : '暂时无法加载收藏夹内容，请重试'
      if (mode === 'append' && existing && existing.items.length > 0) {
        loadMoreError.value = text
      } else {
        cloudStore.failResources(folderId, text)
      }
    } finally {
      if (mode === 'append') inFlightAppendFolders.delete(folderId)
      if (resourceTokens.get(folderId) === token) {
        if (refreshingFolderId.value === folderId) refreshingFolderId.value = null
        if (searchingFolderId.value === folderId) searchingFolderId.value = null
        if (loadingMoreFolderId.value === folderId) loadingMoreFolderId.value = null
      }
    }
  }

  function validQueueItemsForSelected(): QueueItem[] {
    const bucket = cloudStore.selectedBucket
    if (!bucket) return []
    return bucket.items
      .filter((item) => !isInvalidItem(item))
      .map((item) => ({
        videoId: item.bvid || item.videoId,
        partId: '',
        title: item.title,
        authorName: item.authorName,
        coverId: item.coverId,
        durationMs: item.durationMs,
      }))
  }

  const actions = {
    async loadFolders(force = false) {
      if (authStore.status !== 'authenticated') return
      if (!force && cloudStore.foldersStatus === 'ready' && cloudStore.folders.length > 0) {
        const current = cloudStore.selectedFolder
        if (current) {
          const bucket = cloudStore.bucket(current.id)
          if (!bucket || bucket.status === 'idle') {
            await loadFolderResources(current.id, 'initial', '')
          }
        }
        return
      }
      const token = ++foldersToken
      foldersAuthExpired.value = false
      cloudStore.beginFolders()
      try {
        const result = await services.cloudFavorites.folders()
        if (token !== foldersToken) return
        cloudStore.setFolders(result.mid, result.folders)
        const selected = cloudStore.selectedFolder
        if (selected) {
          const bucket = cloudStore.bucket(selected.id)
          if (force || !bucket || bucket.status === 'idle' || bucket.status === 'error') {
            await loadFolderResources(selected.id, force ? 'refresh' : 'initial', searchQuery.value)
          }
        }
      } catch (error) {
        if (token !== foldersToken) return
        const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
        if (appError.code === 'AUTH_REQUIRED') {
          foldersAuthExpired.value = true
          cloudStore.failFolders('登录状态已失效，请重新登录')
        } else {
          cloudStore.failFolders('暂时无法加载 B 站收藏夹，请重试')
        }
      }
    },
    async selectFolder(folderId: number) {
      clearSearchTimer()
      searchQuery.value = ''
      cloudStore.selectFolder(folderId)
      mobileDetailOpen.value = true
      notice.value = ''
      const bucket = cloudStore.bucket(folderId)
      if (!bucket || bucket.status === 'idle' || bucket.status === 'error' || bucket.keyword !== '') {
        await loadFolderResources(folderId, 'initial', '')
      }
    },
    setSearchQuery(value: string) {
      searchQuery.value = value
      clearSearchTimer()
      const folder = cloudStore.selectedFolder
      if (!folder) return
      const trimmed = value.trim()
      searchTimer = setTimeout(() => {
        searchTimer = undefined
        const current = cloudStore.selectedFolder
        if (!current || current.id !== folder.id) return
        void loadFolderResources(current.id, 'search', trimmed)
      }, 250)
    },
    async clearSearch() {
      clearSearchTimer()
      const hadQuery = searchQuery.value.length > 0
      searchQuery.value = ''
      const folder = cloudStore.selectedFolder
      if (!folder) return
      const bucket = cloudStore.bucket(folder.id)
      if (hadQuery || (bucket && bucket.keyword !== '') || searchingFolderId.value === folder.id) {
        await loadFolderResources(folder.id, 'search', '')
      }
    },
    backToFolderList() {
      mobileDetailOpen.value = false
    },
    async refreshFolder() {
      const folder = cloudStore.selectedFolder
      if (!folder) return
      notice.value = ''
      await loadFolderResources(folder.id, 'refresh', searchQuery.value)
    },
    async loadMore() {
      const folder = cloudStore.selectedFolder
      if (!folder) return
      const bucket = cloudStore.bucket(folder.id)
      if (!bucket || !bucket.hasMore || bucket.status === 'loading' || inFlightAppendFolders.has(folder.id)) return
      await loadFolderResources(folder.id, 'append', bucket.keyword)
    },
    playAll() {
      const items = validQueueItemsForSelected()
      if (!items.length) {
        notice.value = '当前收藏夹没有可播放的有效视频'
        return
      }
      queueStore.setQueue(items, 0)
      const first = items[0]!
      mediaStore.remember({
        mediaKey: first.videoId,
        title: first.title,
        authorName: first.authorName,
        coverUrl: first.coverId ?? '',
      })
      notice.value = ''
      navigate(`/video/${encodeURIComponent(first.videoId)}`)
    },
    enqueueAll() {
      const items = validQueueItemsForSelected()
      if (!items.length) {
        notice.value = '当前收藏夹没有可加入队列的有效视频'
        return
      }
      queueStore.enqueueAll(items)
      notice.value = `已加入 ${items.length} 个视频到播放队列`
    },
    openVideo(videoId: string) {
      const bucket = cloudStore.selectedBucket
      const found = bucket?.items.find((item) => (item.bvid || item.videoId) === videoId || item.videoId === videoId)
      if (found && isInvalidItem(found)) return
      if (found) {
        const key = found.bvid || found.videoId
        mediaStore.remember({
          mediaKey: key,
          title: found.title,
          authorName: found.authorName,
          coverUrl: found.coverId,
        })
        navigate(`/video/${encodeURIComponent(key)}`)
        return
      }
      navigate(`/video/${encodeURIComponent(videoId)}`)
    },
    goLogin() {
      navigate('/login')
    },
    openImportDialog() {
      const folder = cloudStore.selectedFolder
      if (!folder || importProgress.value.active) return
      importMode.value = 'new'
      importFolderName.value = folder.title
      importParentNodeId.value = favoriteStore.tree.nodeId
      importTargetNodeId.value = favoriteStore.tree.nodes[0]?.nodeId ?? favoriteStore.tree.nodeId
      importError.value = ''
      importProgress.value = { active: false, phase: 'fetching', done: 0, total: folder.mediaCount, skipped: 0 }
      importDialogOpen.value = true
    },
    closeImportDialog() {
      if (importProgress.value.active) {
        importCancelled = true
        return
      }
      importDialogOpen.value = false
      importError.value = ''
    },
    cancelImport() {
      if (importProgress.value.active) {
        importCancelled = true
      }
    },
    setImportMode(mode: 'new' | 'existing') {
      importMode.value = mode
      importError.value = ''
    },
    setImportFolderName(value: string) {
      importFolderName.value = value
    },
    setImportParentNodeId(nodeId: string) {
      importParentNodeId.value = nodeId
    },
    setImportTargetNodeId(nodeId: string) {
      importTargetNodeId.value = nodeId
    },
    async confirmImport() {
      const folder = cloudStore.selectedFolder
      if (!folder || importProgress.value.active) return

      const trimmedName = importFolderName.value.trim()
      if (importMode.value === 'new' && !trimmedName) {
        importError.value = '请输入本地收藏夹名称'
        return
      }

      importCancelled = false
      importError.value = ''
      importProgress.value = {
        active: true,
        phase: 'fetching',
        done: 0,
        total: folder.mediaCount,
        skipped: 0,
      }

      try {
        // Step 1: Gather all items across pages (reusing loaded pages when possible)
        const existingBucket = cloudStore.bucket(folder.id)
        const collected: CloudFavoriteResourceItem[] = []
        const seenKeys = new Set<string>()
        const pushUnique = (items: CloudFavoriteResourceItem[]) => {
          for (const item of items) {
            const key = item.bvid || item.videoId || String(item.aid ?? '')
            if (!key || seenKeys.has(key)) continue
            seenKeys.add(key)
            collected.push(item)
          }
        }

        let startPage = 1
        let hasMore = true
        if (existingBucket && existingBucket.status === 'ready' && existingBucket.items.length > 0 && !existingBucket.keyword) {
          pushUnique(existingBucket.items)
          startPage = existingBucket.page + 1
          hasMore = existingBucket.hasMore
        }

        let page = startPage
        let guard = 0
        while (hasMore && !importCancelled && guard < MAX_IMPORT_PAGES) {
          guard += 1
          const res = await services.cloudFavorites.resources({
            folderId: folder.id,
            page,
            pageSize: PAGE_SIZE,
          })
          pushUnique(res.items)
          importProgress.value = {
            ...importProgress.value,
            total: Math.max(res.mediaCount, collected.length),
            done: collected.length,
          }
          hasMore = res.hasMore && res.items.length > 0
          page += 1
        }

        if (importCancelled) {
          notice.value = '已取消导入'
          importDialogOpen.value = false
          return
        }

        const validItems = collected.filter((item) => !isInvalidItem(item))
        const skippedCount = collected.length - validItems.length
        if (!validItems.length) {
          notice.value = skippedCount > 0
            ? `没有可导入的有效视频，已跳过 ${skippedCount} 个已失效`
            : '该收藏夹暂无可导入的视频'
          importDialogOpen.value = false
          return
        }

        // Step 2: Resolve or create destination local folder
        let targetNodeId = importTargetNodeId.value
        let targetLabel = flattenLocalFolders(favoriteStore.tree).find((opt) => opt.nodeId === targetNodeId)?.label ?? '本地收藏'
        if (importMode.value === 'new') {
          const created = await services.favorites.createFolder({
            label: trimmedName,
            parentNodeId: importParentNodeId.value || favoriteStore.tree.nodeId,
          })
          targetNodeId = created.nodeId
          targetLabel = trimmedName
        }

        // Step 3: Import valid videos with live progress
        importProgress.value = {
          active: true,
          phase: 'importing',
          done: 0,
          total: validItems.length,
          skipped: skippedCount,
        }

        let imported = 0
        for (const item of validItems) {
          if (importCancelled) break
          await services.favorites.addVideo({
            nodeId: targetNodeId,
            videoId: item.bvid || item.videoId,
          })
          imported += 1
          importProgress.value = {
            active: true,
            phase: 'importing',
            done: imported,
            total: validItems.length,
            skipped: skippedCount,
          }
        }

        if (importCancelled) {
          notice.value = `已取消导入（已导入 ${imported} 个视频到本地「${targetLabel}」）`
        } else {
          notice.value = skippedCount > 0
            ? `已导入 ${imported} 个视频到本地「${targetLabel}」，跳过 ${skippedCount} 个已失效`
            : `已导入 ${imported} 个视频到本地「${targetLabel}」`
        }
        importDialogOpen.value = false
      } catch {
        importError.value = '导入过程中出现错误，请重试。'
      } finally {
        importProgress.value = { ...importProgress.value, active: false }
      }
    },
    clearNotice() {
      notice.value = ''
    },
    setLoadMoreTrigger(element: Element | ComponentPublicInstance | null) {
      disconnect()
      trigger = element instanceof Element ? element : null
      if (!trigger || !active || typeof IntersectionObserver === 'undefined') return
      observer = new IntersectionObserver((entries) => {
        const bucket = cloudStore.selectedBucket
        const folder = cloudStore.selectedFolder
        if (
          active
          && folder
          && bucket
          && entries.some((entry) => entry.isIntersecting)
          && bucket.hasMore
          && bucket.status === 'ready'
          && !inFlightAppendFolders.has(folder.id)
        ) {
          void actions.loadMore()
        }
      }, { rootMargin: '360px 0px' })
      observer.observe(trigger)
    },
  }

  watch(
    () => authStore.status,
    (status) => {
      if (status !== 'authenticated') {
        clearSearchTimer()
        searchQuery.value = ''
        cloudStore.reset()
        mobileDetailOpen.value = false
        foldersAuthExpired.value = false
      }
    },
  )

  if (getCurrentInstance()) {
    onActivated(() => {
      active = true
      actions.setLoadMoreTrigger(trigger)
    })
    onDeactivated(() => {
      active = false
      clearSearchTimer()
      disconnect()
    })
    onBeforeUnmount(() => {
      clearSearchTimer()
      disconnect()
    })
  }

  const vm = computed<CloudFavoritesViewModel>(() => {
    const folders: CloudFolderView[] = cloudStore.folders.map((folder) => ({
      id: folder.id,
      title: folder.title,
      coverUrl: folder.coverId,
      mediaCount: folder.mediaCount,
      isPrivate: folder.isPrivate,
      isDefault: folder.isDefault,
    }))
    const selectedFolder = folders.find((f) => f.id === cloudStore.selectedFolder?.id) ?? null
    const bucket = cloudStore.selectedBucket
    const videos: CloudVideoView[] = (bucket?.items ?? []).map((item) => {
      const invalid = isInvalidItem(item)
      return {
        videoId: item.bvid || item.videoId,
        bvid: item.bvid,
        title: invalid ? (item.title || '已失效视频') : item.title,
        authorName: item.authorName || '未知 UP 主',
        authorId: invalid ? undefined : (item.authorId ?? undefined),
        coverUrl: invalid ? '' : item.coverId,
        durationLabel: invalid ? '' : formatDuration(item.durationMs),
        playCountLabel: invalid ? '' : formatCount(item.plays),
        danmakuLabel: !invalid && typeof item.danmakuCount === 'number' && item.danmakuCount > 0 ? formatCount(item.danmakuCount) : undefined,
        invalid,
      }
    })
    const validCount = videos.filter((item) => !item.invalid).length

    return {
      loggedIn: authStore.status === 'authenticated',
      foldersStatus: cloudStore.foldersStatus,
      foldersError: cloudStore.foldersError,
      foldersAuthExpired: foldersAuthExpired.value,
      folders,
      selectedFolderId: selectedFolder?.id ?? null,
      selectedFolder,
      mobileDetailOpen: mobileDetailOpen.value,
      resourcesStatus: bucket?.status ?? 'idle',
      resourcesError: bucket?.error ?? null,
      loadMoreError: loadMoreError.value,
      videos,
      validCount,
      hasMore: bucket?.hasMore ?? false,
      loadingMore: selectedFolder !== null && loadingMoreFolderId.value === selectedFolder.id,
      refreshing: selectedFolder !== null && refreshingFolderId.value === selectedFolder.id,
      searchQuery: searchQuery.value,
      activeKeyword: bucket?.keyword ?? '',
      showSearch: (selectedFolder?.mediaCount ?? 0) >= 12 || searchQuery.value.trim().length > 0,
      searching: selectedFolder !== null && searchingFolderId.value === selectedFolder.id,
      notice: notice.value,
      importDialogOpen: importDialogOpen.value,
      importMode: importMode.value,
      importFolderName: importFolderName.value,
      importParentNodeId: importParentNodeId.value,
      importTargetNodeId: importTargetNodeId.value,
      localFolderOptions: flattenLocalFolders(favoriteStore.tree),
      importProgress: importProgress.value,
      importError: importError.value,
    }
  })

  return { vm, actions }
}

function formatDuration(value: number): string {
  const totalSeconds = Math.max(0, Math.floor(value / 1_000))
  const hours = Math.floor(totalSeconds / 3_600)
  const minutes = Math.floor((totalSeconds % 3_600) / 60)
  const seconds = totalSeconds % 60
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
  }
  return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
}

function formatCount(value: number): string {
  if (!Number.isFinite(value) || value < 0) return '0'
  if (value >= 100_000_000) return `${(value / 100_000_000).toFixed(1)}亿`
  if (value >= 10_000) return `${(value / 10_000).toFixed(1)}万`
  return String(Math.floor(value))
}
