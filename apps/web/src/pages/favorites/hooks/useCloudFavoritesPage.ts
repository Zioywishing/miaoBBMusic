import { computed, getCurrentInstance, onActivated, onBeforeUnmount, onDeactivated, ref, watch, type ComponentPublicInstance } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useCloudFavoriteStore } from '@/stores/cloudFavorites'
import { useFavoriteStore } from '@/stores/favorites'
import { useMediaStore } from '@/stores/media'
import { useQueueStore } from '@/stores/queue'
import { AppError, type FavoriteTreeNode } from '@/types/app'
import type {
  CloudFavoriteOwnership,
  CloudFavoriteResourceItem,
  CloudFavoriteSortOrder,
} from '@/types/cloudFavorites'
import type { QueueItem } from '@/types/queue'
import type { CloudImportProgress, LocalFolderOption } from '@/pages/favorites/types'
import { humanizeAppError } from '@/utils/errorMessage'

export const CLOUD_FOLDER_TITLE_MAX = 20
export const CLOUD_FOLDER_INTRO_MAX = 200

export interface CloudFolderView {
  id: number
  title: string
  intro: string
  coverUrl: string | null
  mediaCount: number
  isPrivate: boolean
  isDefault: boolean
  ownership: CloudFavoriteOwnership
  ownerName: string | null
}

export interface CloudVideoView {
  videoId: string
  bvid: string
  aid: number | null
  title: string
  authorName: string
  authorId?: string
  coverUrl: string
  durationLabel: string
  playCountLabel: string
  danmakuLabel?: string
  invalid: boolean
}

export interface CloudFolderDialogState {
  open: boolean
  mode: 'create' | 'edit'
  folderId: number | null
  isDefault: boolean
  title: string
  intro: string
  isPrivate: boolean
  pending: boolean
  error: string
}

export interface CloudDeleteDialogState {
  open: boolean
  folderId: number | null
  title: string
  pending: boolean
  error: string
}

export interface CloudUnsubscribeDialogState {
  open: boolean
  folderId: number | null
  title: string
  pending: boolean
  error: string
}

export interface CloudCleanInvalidDialogState {
  open: boolean
  folderId: number | null
  title: string
  pending: boolean
  error: string
}

export interface CloudMoveCopyDialogState {
  open: boolean
  mode: 'move' | 'copy'
  srcFolderId: number | null
  video: CloudVideoView | null
  pendingTargetId: number | null
  error: string
}

export interface CloudFavoritesViewModel {
  loggedIn: boolean
  foldersStatus: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  foldersError: string | null
  foldersAuthExpired: boolean
  folders: CloudFolderView[]
  createdFolders: CloudFolderView[]
  collectedFolders: CloudFolderView[]
  selectedFolderId: number | null
  selectedFolder: CloudFolderView | null
  mobileDetailOpen: boolean
  resourcesStatus: 'idle' | 'loading' | 'ready' | 'empty' | 'error'
  resourcesError: string | null
  loadMoreError?: string | null
  videos: CloudVideoView[]
  validCount: number
  hasMore: boolean
  loadingMore: boolean
  refreshing: boolean
  removingVideoKey: string
  searchQuery: string
  activeKeyword: string
  showSearch: boolean
  searching: boolean
  sortOrder: CloudFavoriteSortOrder
  showSort: boolean
  notice: string
  noticeIsError: boolean
  folderDialog: CloudFolderDialogState
  deleteDialog: CloudDeleteDialogState
  unsubscribeDialog: CloudUnsubscribeDialogState
  cleanInvalidDialog?: CloudCleanInvalidDialogState
  moveCopyDialog?: CloudMoveCopyDialogState
  importDialogOpen: boolean
  importMode: 'new' | 'existing'
  importFolderName: string
  importParentNodeId: string
  importTargetNodeId: string
  localFolderOptions: LocalFolderOption[]
  importProgress: CloudImportProgress
  importError: string
}

const PAGE_SIZE = 20
const MAX_IMPORT_PAGES = 50

function isInvalidItem(item: CloudFavoriteResourceItem): boolean {
  return item.invalid || !item.bvid || item.title === '已失效视频'
}

function charCount(value: string): number {
  return Array.from(value).length
}

function resolveVideoKey(video: { videoId: string; bvid: string; aid?: number | null }): string {
  return video.bvid || video.videoId || (video.aid && video.aid > 0 ? `aid-${video.aid}` : '')
}

function formatMutationError(error: unknown, fallback: string): string {
  if (error instanceof AppError && error.code === 'AUTH_REQUIRED') {
    return '登录状态已失效，请重新登录'
  }
  return humanizeAppError(error, fallback)
}

function flattenLocalFolders(node: FavoriteTreeNode, path = ''): LocalFolderOption[] {
  const label = path ? `${path} / ${node.label}` : node.label
  return [{ nodeId: node.nodeId, label }, ...node.nodes.flatMap((child) => flattenLocalFolders(child, label))]
}

function createInitialFolderDialog(): CloudFolderDialogState {
  return {
    open: false,
    mode: 'create',
    folderId: null,
    isDefault: false,
    title: '',
    intro: '',
    isPrivate: false,
    pending: false,
    error: '',
  }
}

function createInitialDeleteDialog(): CloudDeleteDialogState {
  return {
    open: false,
    folderId: null,
    title: '',
    pending: false,
    error: '',
  }
}

function createInitialUnsubscribeDialog(): CloudUnsubscribeDialogState {
  return {
    open: false,
    folderId: null,
    title: '',
    pending: false,
    error: '',
  }
}

function createInitialCleanInvalidDialog(): CloudCleanInvalidDialogState {
  return {
    open: false,
    folderId: null,
    title: '',
    pending: false,
    error: '',
  }
}

function createInitialMoveCopyDialog(): CloudMoveCopyDialogState {
  return {
    open: false,
    mode: 'move',
    srcFolderId: null,
    video: null,
    pendingTargetId: null,
    error: '',
  }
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
  const removingVideoKey = ref('')
  const loadMoreError = ref<string | null>(null)
  const searchQuery = ref('')
  const notice = ref('')
  const noticeIsError = ref(false)

  const folderDialog = ref<CloudFolderDialogState>(createInitialFolderDialog())
  const deleteDialog = ref<CloudDeleteDialogState>(createInitialDeleteDialog())
  const unsubscribeDialog = ref<CloudUnsubscribeDialogState>(createInitialUnsubscribeDialog())
  const cleanInvalidDialog = ref<CloudCleanInvalidDialogState>(createInitialCleanInvalidDialog())
  const moveCopyDialog = ref<CloudMoveCopyDialogState>(createInitialMoveCopyDialog())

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

  function setNotice(message: string, isError = false) {
    notice.value = message
    noticeIsError.value = isError
  }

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
    mode: 'initial' | 'refresh' | 'append' | 'search' | 'sort',
    keywordOverride?: string,
    orderOverride?: CloudFavoriteSortOrder,
  ) {
    // Gate concurrency strictly on 'append' so debounced 'search'/'refresh'/'sort' ALWAYS supersede stale calls (UXO #5)
    if (mode === 'append' && inFlightAppendFolders.has(folderId)) return
    const existing = cloudStore.bucket(folderId)
    if (mode === 'append' && existing && !existing.hasMore) return

    const keyword = (keywordOverride ?? (mode === 'append' ? existing?.keyword ?? searchQuery.value : searchQuery.value)).trim()
    const order: CloudFavoriteSortOrder =
      orderOverride ?? (mode === 'append' ? (existing?.sortOrder ?? cloudStore.sortOrder) : cloudStore.sortOrder)
    const token = nextResourceToken(folderId)
    if (mode === 'append') inFlightAppendFolders.add(folderId)
    const nextPage = mode === 'append' ? Math.max(1, existing?.page ?? 1) + 1 : 1

    if (
      mode === 'initial'
      || mode === 'sort'
      || ((mode === 'refresh' || mode === 'search') && (!existing || existing.items.length === 0))
    ) {
      cloudStore.beginResources(folderId, false, keyword, order)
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
        order,
      })
      if (resourceTokens.get(folderId) !== token) return
      cloudStore.completeResources(result, mode === 'append', keyword, order)
    } catch (error) {
      if (resourceTokens.get(folderId) !== token) return
      const text = error instanceof AppError && error.code === 'AUTH_REQUIRED'
        ? '登录状态已失效，请重新登录'
        : humanizeAppError(error, '暂时无法加载收藏夹内容，请重试')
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
      const shouldRefresh = force || cloudStore.stale
      if (!shouldRefresh && cloudStore.foldersStatus === 'ready' && cloudStore.folders.length > 0) {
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
      if (force || cloudStore.foldersStatus !== 'ready' || cloudStore.folders.length === 0) {
        cloudStore.beginFolders()
      }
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
        if (error instanceof AppError && error.code === 'AUTH_REQUIRED') {
          foldersAuthExpired.value = true
          cloudStore.failFolders('登录状态已失效，请重新登录')
        } else {
          cloudStore.failFolders(humanizeAppError(error, '暂时无法加载 B 站收藏夹，请重试'))
        }
      }
    },
    async selectFolder(folderId: number) {
      clearSearchTimer()
      searchQuery.value = ''
      cloudStore.selectFolder(folderId)
      mobileDetailOpen.value = true
      setNotice('')
      const bucket = cloudStore.bucket(folderId)
      if (
        !bucket
        || bucket.status === 'idle'
        || bucket.status === 'error'
        || bucket.keyword !== ''
        || bucket.sortOrder !== 'mtime'
      ) {
        await loadFolderResources(folderId, 'initial', '', 'mtime')
      }
    },
    async setSortOrder(order: CloudFavoriteSortOrder) {
      const normalized: CloudFavoriteSortOrder =
        order === 'view' || order === 'pubtime' ? order : 'mtime'
      const folder = cloudStore.selectedFolder
      if (!folder) {
        cloudStore.setSortOrder(normalized)
        return
      }
      const bucket = cloudStore.bucket(folder.id)
      const currentKeyword = searchQuery.value.trim()
      if (
        cloudStore.sortOrder === normalized
        && bucket
        && bucket.sortOrder === normalized
        && bucket.keyword === currentKeyword
        && (bucket.status === 'ready' || bucket.status === 'empty')
      ) {
        return
      }
      clearSearchTimer()
      cloudStore.setSortOrder(normalized)
      await loadFolderResources(folder.id, 'sort', currentKeyword, normalized)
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
      setNotice('')
      await loadFolderResources(folder.id, 'refresh', searchQuery.value)
    },
    async loadMore() {
      const folder = cloudStore.selectedFolder
      if (!folder) return
      const bucket = cloudStore.bucket(folder.id)
      if (!bucket || !bucket.hasMore || bucket.status === 'loading' || inFlightAppendFolders.has(folder.id)) return
      await loadFolderResources(folder.id, 'append', bucket.keyword, bucket.sortOrder)
    },
    playAll() {
      const items = validQueueItemsForSelected()
      if (!items.length) {
        setNotice('当前收藏夹没有可播放的有效视频')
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
      setNotice('')
      navigate(`/video/${encodeURIComponent(first.videoId)}`)
    },
    enqueueAll() {
      const items = validQueueItemsForSelected()
      if (!items.length) {
        setNotice('当前收藏夹没有可加入队列的有效视频')
        return
      }
      queueStore.enqueueAll(items)
      setNotice(`已加入 ${items.length} 个视频到播放队列`)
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
    openCreateDialog() {
      if (authStore.status !== 'authenticated' || folderDialog.value.pending) return
      folderDialog.value = {
        open: true,
        mode: 'create',
        folderId: null,
        isDefault: false,
        title: '',
        intro: '',
        isPrivate: false,
        pending: false,
        error: '',
      }
    },
    openEditDialog(folderId?: number) {
      if (authStore.status !== 'authenticated' || folderDialog.value.pending) return
      const target = folderId !== undefined
        ? cloudStore.folders.find((item) => item.id === folderId) ?? null
        : cloudStore.selectedFolder
      if (!target || (target.ownership ?? 'created') === 'collected') return
      folderDialog.value = {
        open: true,
        mode: 'edit',
        folderId: target.id,
        isDefault: target.isDefault,
        title: target.title,
        intro: target.intro ?? '',
        isPrivate: target.isPrivate,
        pending: false,
        error: '',
      }
    },
    closeFolderDialog() {
      if (folderDialog.value.pending) return
      folderDialog.value = { ...folderDialog.value, open: false, error: '' }
    },
    setFolderDialogTitle(value: string) {
      if (folderDialog.value.isDefault && folderDialog.value.mode === 'edit') return
      folderDialog.value = { ...folderDialog.value, title: value, error: '' }
    },
    setFolderDialogIntro(value: string) {
      folderDialog.value = { ...folderDialog.value, intro: value, error: '' }
    },
    setFolderDialogPrivate(value: boolean) {
      folderDialog.value = { ...folderDialog.value, isPrivate: value, error: '' }
    },
    async submitFolderDialog() {
      const dialog = folderDialog.value
      if (!dialog.open || dialog.pending) return

      const existingTarget = dialog.mode === 'edit' && dialog.folderId !== null
        ? cloudStore.folders.find((item) => item.id === dialog.folderId) ?? null
        : null
      if (dialog.mode === 'edit') {
        if (!existingTarget || (existingTarget.ownership ?? 'created') === 'collected') {
          folderDialog.value = { ...dialog, error: '订阅的他人收藏夹仅支持只读浏览' }
          return
        }
      }

      const effectiveTitle = (
        dialog.mode === 'edit' && existingTarget?.isDefault
          ? existingTarget.title
          : dialog.title
      ).trim()
      const trimmedIntro = dialog.intro.trim()
      const titleLength = charCount(effectiveTitle)
      const introLength = charCount(trimmedIntro)

      if (titleLength < 1) {
        folderDialog.value = { ...dialog, error: '请输入收藏夹名称' }
        return
      }
      if (titleLength > CLOUD_FOLDER_TITLE_MAX) {
        folderDialog.value = { ...dialog, error: `收藏夹名称不能超过 ${CLOUD_FOLDER_TITLE_MAX} 个字符` }
        return
      }
      if (introLength > CLOUD_FOLDER_INTRO_MAX) {
        folderDialog.value = { ...dialog, error: `收藏夹简介不能超过 ${CLOUD_FOLDER_INTRO_MAX} 个字符` }
        return
      }

      folderDialog.value = { ...dialog, pending: true, error: '' }
      try {
        if (dialog.mode === 'create') {
          const created = await services.cloudFavorites.create({
            title: effectiveTitle,
            intro: trimmedIntro || undefined,
            isPrivate: dialog.isPrivate,
          })
          cloudStore.upsertFolder({
            ...created,
            intro: trimmedIntro || created.intro || null,
            ownership: 'created',
            isDefault: false,
          })
          clearSearchTimer()
          searchQuery.value = ''
          cloudStore.selectFolder(created.id)
          folderDialog.value = createInitialFolderDialog()
          setNotice(`已创建收藏夹「${created.title}」`)
          await loadFolderResources(created.id, 'initial', '')
        } else if (existingTarget) {
          const updated = await services.cloudFavorites.edit({
            folderId: existingTarget.id,
            title: effectiveTitle,
            intro: trimmedIntro,
            isPrivate: dialog.isPrivate,
            ownership: 'created',
            isDefault: existingTarget.isDefault,
          })
          cloudStore.upsertFolder({
            ...updated,
            title: effectiveTitle,
            intro: trimmedIntro || null,
            isPrivate: dialog.isPrivate,
            isDefault: existingTarget.isDefault,
            ownership: 'created',
          })
          folderDialog.value = createInitialFolderDialog()
          setNotice(`已更新收藏夹「${effectiveTitle}」`)
        }
      } catch (error) {
        const message = formatMutationError(
          error,
          dialog.mode === 'create' ? '创建收藏夹失败，请重试' : '保存收藏夹失败，请重试',
        )
        folderDialog.value = { ...folderDialog.value, pending: false, error: message }
      }
    },
    openDeleteDialog(folderId?: number) {
      if (authStore.status !== 'authenticated' || deleteDialog.value.pending) return
      const target = folderId !== undefined
        ? cloudStore.folders.find((item) => item.id === folderId) ?? null
        : cloudStore.selectedFolder
      if (!target || (target.ownership ?? 'created') === 'collected' || target.isDefault) return
      deleteDialog.value = {
        open: true,
        folderId: target.id,
        title: target.title,
        pending: false,
        error: '',
      }
    },
    closeDeleteDialog() {
      if (deleteDialog.value.pending) return
      deleteDialog.value = { ...deleteDialog.value, open: false, error: '' }
    },
    async confirmDeleteFolder() {
      const dialog = deleteDialog.value
      if (!dialog.open || dialog.pending || dialog.folderId === null) return
      const target = cloudStore.folders.find((item) => item.id === dialog.folderId) ?? null
      if (!target || (target.ownership ?? 'created') === 'collected' || target.isDefault) {
        deleteDialog.value = { ...dialog, error: '该收藏夹不支持删除' }
        return
      }

      deleteDialog.value = { ...dialog, pending: true, error: '' }
      try {
        await services.cloudFavorites.delete({
          folderId: target.id,
          ownership: 'created',
          isDefault: false,
        })
        const deletedTitle = target.title
        clearSearchTimer()
        searchQuery.value = ''
        cloudStore.removeFolder(target.id)
        deleteDialog.value = createInitialDeleteDialog()
        setNotice(`已删除收藏夹「${deletedTitle}」`)
        const nextSelected = cloudStore.selectedFolder
        if (nextSelected) {
          const nextBucket = cloudStore.bucket(nextSelected.id)
          if (!nextBucket || nextBucket.status === 'idle' || nextBucket.status === 'error') {
            await loadFolderResources(nextSelected.id, 'initial', '')
          }
        } else {
          mobileDetailOpen.value = false
        }
      } catch (error) {
        const message = formatMutationError(error, '删除收藏夹失败，请重试')
        deleteDialog.value = { ...deleteDialog.value, pending: false, error: message }
      }
    },
    openUnsubscribeDialog(folderId?: number) {
      if (authStore.status !== 'authenticated' || unsubscribeDialog.value.pending) return
      const target = folderId !== undefined
        ? cloudStore.folders.find((item) => item.id === folderId) ?? null
        : cloudStore.selectedFolder
      if (!target || (target.ownership ?? 'created') !== 'collected') return
      unsubscribeDialog.value = {
        open: true,
        folderId: target.id,
        title: target.title,
        pending: false,
        error: '',
      }
    },
    closeUnsubscribeDialog() {
      if (unsubscribeDialog.value.pending) return
      unsubscribeDialog.value = { ...unsubscribeDialog.value, open: false, error: '' }
    },
    async confirmUnsubscribeFolder() {
      const dialog = unsubscribeDialog.value
      if (!dialog.open || dialog.pending || dialog.folderId === null) return
      const target = cloudStore.folders.find((item) => item.id === dialog.folderId) ?? null
      if (!target || (target.ownership ?? 'created') !== 'collected') {
        unsubscribeDialog.value = { ...dialog, error: '该收藏夹不支持取消订阅' }
        return
      }

      unsubscribeDialog.value = { ...dialog, pending: true, error: '' }
      const targetTitle = target.title
      const snapshot = cloudStore.removeFolderLocal(target.id)
      try {
        await services.cloudFavorites.unsubscribe(target.id)
        clearSearchTimer()
        searchQuery.value = ''
        unsubscribeDialog.value = createInitialUnsubscribeDialog()
        setNotice(`已取消订阅「${targetTitle}」`)
        const nextSelected = cloudStore.selectedFolder
        if (nextSelected) {
          const nextBucket = cloudStore.bucket(nextSelected.id)
          if (!nextBucket || nextBucket.status === 'idle' || nextBucket.status === 'error') {
            await loadFolderResources(nextSelected.id, 'initial', '')
          }
        } else {
          mobileDetailOpen.value = false
        }
      } catch (error) {
        if (snapshot) {
          cloudStore.restoreFolderLocal(snapshot)
        }
        const message = formatMutationError(error, '取消订阅失败，请重试')
        unsubscribeDialog.value = { ...unsubscribeDialog.value, pending: false, error: message }
        setNotice(message, true)
      }
    },
    async removeVideoFromFolder(video: CloudVideoView) {
      const folder = cloudStore.selectedFolder
      if (!folder || (folder.ownership ?? 'created') === 'collected') return
      if (removingVideoKey.value) return
      const targetKey = resolveVideoKey(video)
      if (!targetKey) return

      const snapshot = cloudStore.removeResourceOptimistic(folder.id, {
        aid: video.aid,
        videoId: video.bvid || video.videoId,
      })
      if (!snapshot) return

      removingVideoKey.value = targetKey
      setNotice('')
      try {
        await services.cloudFavorites.deal({
          ...(video.aid && video.aid > 0 ? { aid: video.aid } : {}),
          ...(video.bvid || video.videoId ? { videoId: video.bvid || video.videoId } : {}),
          addFolderIds: [],
          delFolderIds: [folder.id],
        })
        setNotice(video.invalid ? '已移出失效视频' : `已从「${folder.title}」移出`)
      } catch (error) {
        cloudStore.restoreResource(folder.id, snapshot)
        setNotice(formatMutationError(error, '移出视频失败，请重试'), true)
      } finally {
        removingVideoKey.value = ''
      }
    },
    openCleanInvalidDialog() {
      const folder = cloudStore.selectedFolder
      if (!folder || (folder.ownership ?? 'created') !== 'created' || folder.mediaCount <= 0) return
      cleanInvalidDialog.value = {
        open: true,
        folderId: folder.id,
        title: folder.title,
        pending: false,
        error: '',
      }
    },
    closeCleanInvalidDialog() {
      if (cleanInvalidDialog.value.pending) return
      cleanInvalidDialog.value = createInitialCleanInvalidDialog()
    },
    async confirmCleanInvalid() {
      const dialog = cleanInvalidDialog.value
      if (!dialog.open || dialog.pending || dialog.folderId === null) return
      const target = cloudStore.folders.find((item) => item.id === dialog.folderId) ?? null
      if (!target || (target.ownership ?? 'created') !== 'created') {
        cleanInvalidDialog.value = { ...dialog, error: '仅支持清理自建收藏夹内的失效视频' }
        return
      }
      cleanInvalidDialog.value = { ...dialog, pending: true, error: '' }
      setNotice('')
      try {
        await services.cloudFavorites.cleanInvalid(target.id)
        cleanInvalidDialog.value = createInitialCleanInvalidDialog()
        try {
          const refreshed = await services.cloudFavorites.folders()
          cloudStore.setFolders(refreshed.mid, refreshed.folders)
        } catch {
          // Non-fatal: bucket refresh below will still update current folder count
        }
        await loadFolderResources(target.id, 'refresh', searchQuery.value)
        setNotice('已清理当前收藏夹内的失效视频')
      } catch (error) {
        const message = formatMutationError(error, '清理失效视频失败，请重试')
        cleanInvalidDialog.value = { ...cleanInvalidDialog.value, pending: false, error: message }
        setNotice(message, true)
      }
    },
    openMoveCopyDialog(mode: 'move' | 'copy', video: CloudVideoView) {
      const folder = cloudStore.selectedFolder
      if (!folder || (folder.ownership ?? 'created') !== 'created') return
      if (video.invalid || typeof video.aid !== 'number' || video.aid <= 0) return
      const createdCount = cloudStore.folders.filter((item) => (item.ownership ?? 'created') === 'created').length
      if (createdCount < 2) return
      moveCopyDialog.value = {
        open: true,
        mode,
        srcFolderId: folder.id,
        video,
        pendingTargetId: null,
        error: '',
      }
    },
    closeMoveCopyDialog() {
      if (moveCopyDialog.value.pendingTargetId !== null) return
      moveCopyDialog.value = createInitialMoveCopyDialog()
    },
    async confirmMoveCopy(targetFolderId: number) {
      const dialog = moveCopyDialog.value
      if (
        !dialog.open
        || dialog.pendingTargetId !== null
        || dialog.srcFolderId === null
        || !dialog.video
        || typeof dialog.video.aid !== 'number'
        || dialog.video.aid <= 0
        || targetFolderId === dialog.srcFolderId
      ) {
        return
      }
      const target = cloudStore.folders.find((item) => item.id === targetFolderId) ?? null
      if (!target || (target.ownership ?? 'created') !== 'created') {
        moveCopyDialog.value = { ...dialog, error: '请选择有效的目标收藏夹' }
        return
      }

      const srcFolderId = dialog.srcFolderId
      const aid = dialog.video.aid
      const videoId = dialog.video.bvid || dialog.video.videoId
      moveCopyDialog.value = { ...dialog, pendingTargetId: targetFolderId, error: '' }
      setNotice('')

      if (dialog.mode === 'move') {
        const snapshot = cloudStore.removeResourceOptimistic(srcFolderId, { aid, videoId })
        try {
          await services.cloudFavorites.moveResources({
            srcFolderId,
            targetFolderId,
            aids: [aid],
          })
          cloudStore.recordTargetAddition(targetFolderId, 1)
          moveCopyDialog.value = createInitialMoveCopyDialog()
          setNotice(`已移至「${target.title}」`)
        } catch (error) {
          if (snapshot) {
            cloudStore.restoreResource(srcFolderId, snapshot)
          }
          const message = formatMutationError(error, '移动视频失败，请重试')
          moveCopyDialog.value = { ...moveCopyDialog.value, pendingTargetId: null, error: message }
          setNotice(message, true)
        }
        return
      }

      try {
        await services.cloudFavorites.copyResources({
          srcFolderId,
          targetFolderId,
          aids: [aid],
        })
        cloudStore.recordTargetAddition(targetFolderId, 1)
        moveCopyDialog.value = createInitialMoveCopyDialog()
        setNotice(`已复制到「${target.title}」`)
      } catch (error) {
        const message = formatMutationError(error, '复制视频失败，请重试')
        moveCopyDialog.value = { ...moveCopyDialog.value, pendingTargetId: null, error: message }
        setNotice(message, true)
      }
    },
    closeDialogs() {
      if (!folderDialog.value.pending) {
        folderDialog.value = { ...folderDialog.value, open: false, error: '' }
      }
      if (!deleteDialog.value.pending) {
        deleteDialog.value = { ...deleteDialog.value, open: false, error: '' }
      }
      if (!unsubscribeDialog.value.pending) {
        unsubscribeDialog.value = { ...unsubscribeDialog.value, open: false, error: '' }
      }
      if (!cleanInvalidDialog.value.pending) {
        cleanInvalidDialog.value = createInitialCleanInvalidDialog()
      }
      if (moveCopyDialog.value.pendingTargetId === null) {
        moveCopyDialog.value = createInitialMoveCopyDialog()
      }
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
        if (existingBucket && existingBucket.status === 'ready' && existingBucket.items.length > 0 && !existingBucket.keyword && existingBucket.sortOrder === 'mtime') {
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
          setNotice('已取消导入')
          importDialogOpen.value = false
          return
        }

        const validItems = collected.filter((item) => !isInvalidItem(item))
        const skippedCount = collected.length - validItems.length
        if (!validItems.length) {
          setNotice(
            skippedCount > 0
              ? `没有可导入的有效视频，已跳过 ${skippedCount} 个已失效`
              : '该收藏夹暂无可导入的视频',
          )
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
          setNotice(`已取消导入（已导入 ${imported} 个视频到本地「${targetLabel}」）`)
        } else {
          setNotice(
            skippedCount > 0
              ? `已导入 ${imported} 个视频到本地「${targetLabel}」，跳过 ${skippedCount} 个已失效`
              : `已导入 ${imported} 个视频到本地「${targetLabel}」`,
          )
        }
        importDialogOpen.value = false
      } catch {
        importError.value = '导入过程中出现错误，请重试。'
      } finally {
        importProgress.value = { ...importProgress.value, active: false }
      }
    },
    clearNotice() {
      setNotice('')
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
        folderDialog.value = createInitialFolderDialog()
        deleteDialog.value = createInitialDeleteDialog()
        unsubscribeDialog.value = createInitialUnsubscribeDialog()
        removingVideoKey.value = ''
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
      intro: folder.intro?.trim() ?? '',
      coverUrl: folder.coverId,
      mediaCount: folder.mediaCount,
      isPrivate: folder.isPrivate,
      isDefault: folder.isDefault,
      ownership: folder.ownership ?? 'created',
      ownerName: folder.ownerName?.trim() || null,
    }))
    const createdFolders = folders.filter((folder) => folder.ownership === 'created')
    const collectedFolders = folders.filter((folder) => folder.ownership === 'collected')
    const selectedFolder = folders.find((f) => f.id === cloudStore.selectedFolder?.id) ?? null
    const bucket = cloudStore.selectedBucket
    const videos: CloudVideoView[] = (bucket?.items ?? []).map((item) => {
      const invalid = isInvalidItem(item)
      const aid = typeof item.aid === 'number' && item.aid > 0 ? item.aid : null
      return {
        videoId: item.bvid || item.videoId || (aid ? `aid-${aid}` : ''),
        bvid: item.bvid,
        aid,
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
      createdFolders,
      collectedFolders,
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
      removingVideoKey: removingVideoKey.value,
      searchQuery: searchQuery.value,
      activeKeyword: bucket?.keyword ?? '',
      showSearch: (selectedFolder?.mediaCount ?? 0) >= 12 || searchQuery.value.trim().length > 0,
      searching: selectedFolder !== null && searchingFolderId.value === selectedFolder.id,
      sortOrder: cloudStore.sortOrder,
      showSort:
        authStore.status === 'authenticated'
        && selectedFolder !== null
        && (selectedFolder.mediaCount > 0 || searchQuery.value.trim().length > 0 || (bucket?.keyword ?? '').length > 0),
      notice: notice.value,
      noticeIsError: noticeIsError.value,
      folderDialog: folderDialog.value,
      deleteDialog: deleteDialog.value,
      unsubscribeDialog: unsubscribeDialog.value,
      cleanInvalidDialog: cleanInvalidDialog.value,
      moveCopyDialog: moveCopyDialog.value,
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
