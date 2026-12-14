<script setup lang="ts">
import { computed, inject, nextTick, ref, watch, type ComponentPublicInstance } from 'vue'
import { ArrowLeft, BookmarkMinus, Cloud, Download, Eraser, Folder, ListPlus, Lock, MoreHorizontal, Pencil, Play, Plus, RefreshCw, Search, Trash2, X } from '@lucide/vue'
import { PAGE_SCROLLER_KEY } from '@/components/app-shell/PageFrame.vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { EditorialTabs, UiButton, UiDialog, UiIconButton, UiPopover, UiProgress, UiSelect, UiSkeleton, UiSpinner, UiTextField } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { findClosestScrollSurface, scrollElementWithinContainer } from '@/utils/scrollSurface'
import CloudFolderDialog from '@/pages/favorites/components/CloudFolderDialog.vue'
import CloudFolderMoveDialog from '@/pages/favorites/components/CloudFolderMoveDialog.vue'
import type { CloudFavoritesViewModel, CloudVideoView } from '@/pages/favorites/hooks/useCloudFavoritesPage'
import type { CloudFavoriteSortOrder } from '@/types/cloudFavorites'

const IMPORT_MODES = [
  { value: 'new', label: '新建本地文件夹' },
  { value: 'existing', label: '导入到已有文件夹' },
]

const SORT_OPTIONS = [
  { value: 'mtime', label: '最近收藏' },
  { value: 'view', label: '最多播放' },
  { value: 'pubtime', label: '最新投稿' },
] as const

const props = defineProps<{
  model: CloudFavoritesViewModel
  loadMoreTrigger?: (element: Element | ComponentPublicInstance | null) => void
}>()

const emit = defineEmits<{
  goLogin: []
  reloadFolders: []
  selectFolder: [folderId: number]
  backToList: []
  refreshFolder: []
  searchChange: [value: string]
  clearSearch: []
  sortChange: [order: CloudFavoriteSortOrder]
  loadMore: []
  playAll: []
  enqueueAll: []
  openVideo: [videoId: string]
  openCreate: []
  openEdit: []
  closeFolderDialog: []
  folderTitleChange: [value: string]
  folderIntroChange: [value: string]
  folderPrivateChange: [value: boolean]
  submitFolderDialog: []
  openDelete: []
  closeDeleteDialog: []
  confirmDeleteFolder: []
  openUnsubscribe: []
  closeUnsubscribeDialog: []
  confirmUnsubscribe: []
  openCleanInvalid: []
  closeCleanInvalidDialog: []
  confirmCleanInvalid: []
  openMoveVideo: [video: CloudVideoView]
  openCopyVideo: [video: CloudVideoView]
  closeMoveCopyDialog: []
  confirmMoveCopy: [targetFolderId: number]
  removeVideo: [video: CloudVideoView]
  openImport: []
  closeImport: []
  cancelImport: []
  importModeChange: [mode: 'new' | 'existing']
  importFolderNameChange: [value: string]
  importParentChange: [nodeId: string]
  importTargetChange: [nodeId: string]
  confirmImport: []
}>()

const brokenCovers = ref<Record<number, boolean>>({})
const cancelUnsubBtnRef = ref<ComponentPublicInstance | HTMLElement | null>(null)
const cancelCleanBtnRef = ref<ComponentPublicInstance | HTMLElement | null>(null)
const folderDetailRef = ref<HTMLElement | null>(null)
const pageScroller = inject(PAGE_SCROLLER_KEY, undefined)

function onSelectFolder(folderId: number) {
  const detailEl = folderDetailRef.value
  if (detailEl && typeof window !== 'undefined') {
    const scroller = pageScroller?.value ?? findClosestScrollSurface(detailEl, 'y')
    if (scroller) {
      const detailRect = detailEl.getBoundingClientRect()
      const frameRect = scroller.getBoundingClientRect()
      if (detailRect.width > 0 && detailRect.top < frameRect.top) {
        scrollElementWithinContainer(detailEl, scroller, {
          block: 'start',
          behavior: 'smooth',
          paddingTop: 12,
        })
      }
    }
  }
  emit('selectFolder', folderId)
}

function onSortChange(value: string | number) {
  if (value === 'mtime' || value === 'view' || value === 'pubtime') {
    emit('sortChange', value)
  }
}

const isSelectedCreated = computed(() => props.model.selectedFolder?.ownership === 'created')
const canOrganizeAcrossFolders = computed(
  () => isSelectedCreated.value && props.model.createdFolders.length >= 2,
)

function focusCancelButton(raw: ComponentPublicInstance | HTMLElement | null) {
  const btn = raw instanceof HTMLElement ? raw : (raw?.$el as HTMLElement | undefined)
  btn?.focus({ preventScroll: true })
}

watch(
  () => props.model.unsubscribeDialog?.open,
  (isOpen) => {
    if (!isOpen) return
    void nextTick(() => focusCancelButton(cancelUnsubBtnRef.value))
  },
  { immediate: true },
)

watch(
  () => props.model.cleanInvalidDialog?.open,
  (isOpen) => {
    if (!isOpen) return
    void nextTick(() => focusCancelButton(cancelCleanBtnRef.value))
  },
  { immediate: true },
)

const localSelectItems = computed(() =>
  props.model.localFolderOptions.map((item) => ({ value: item.nodeId, label: item.label })),
)

const importStatusText = computed(() => {
  const progress = props.model.importProgress
  if (!progress.active) return ''
  if (progress.phase === 'fetching') {
    return progress.total > 0
      ? `正在拉取收藏夹内容 (${progress.done} / ${progress.total})…`
      : '正在拉取收藏夹内容…'
  }
  return `正在导入 ${progress.done} / ${progress.total}…`
})

function videoKey(video: CloudVideoView): string {
  return video.bvid || video.videoId || (video.aid && video.aid > 0 ? `aid-${video.aid}` : '')
}

function markCoverBroken(folderId: number) {
  brokenCovers.value = { ...brokenCovers.value, [folderId]: true }
}

function onImportModeChange(value: string | number) {
  emit('importModeChange', value === 'existing' ? 'existing' : 'new')
}

function onSearchEscape(event: KeyboardEvent) {
  if (props.model.searchQuery) {
    event.preventDefault()
    event.stopPropagation()
    emit('clearSearch')
  }
}

const infinite = useInfiniteScroll({
  hasMore: () => props.model.hasMore && !props.model.loadMoreError,
  loading: () => props.model.loadingMore || props.model.resourcesStatus === 'loading',
  refreshing: () => props.model.refreshing,
  onLoadMore: () => emit('loadMore'),
})
</script>

<template>
  <section class="cloud-favorites" aria-label="B 站收藏夹">
    <div v-if="!model.loggedIn" class="login-gate" data-testid="cloud-fav-login-gate">
      <Cloud class="gate-icon" aria-hidden="true" />
      <h2>未登录 B 站账号</h2>
      <p>登录后可同步浏览 B 站云端收藏夹、一键播放或导入本地</p>
      <UiButton class="primary" @click="emit('goLogin')">去登录</UiButton>
    </div>

    <div v-else-if="model.foldersStatus === 'loading' && !model.folders.length" class="cloud-layout" aria-busy="true" aria-label="正在加载 B 站收藏夹">
      <aside class="folder-rail">
        <div class="rail-skeletons">
          <UiSkeleton v-for="idx in 4" :key="idx" height="3.5rem" />
        </div>
      </aside>
      <div class="folder-detail">
        <div class="cloud-grid">
          <article v-for="idx in 6" :key="idx" class="cloud-skeleton">
            <UiSkeleton cover />
            <UiSkeleton :lines="2" />
          </article>
        </div>
      </div>
    </div>

    <div v-else-if="model.foldersStatus === 'error' && !model.folders.length" class="empty-state" role="alert">
      <p>{{ model.foldersError || '暂时无法加载 B 站收藏夹' }}</p>
      <div class="error-actions">
        <UiButton v-if="model.foldersAuthExpired" class="primary" @click="emit('goLogin')">去登录</UiButton>
        <UiButton @click="emit('reloadFolders')">重试</UiButton>
      </div>
    </div>

    <div v-else-if="model.foldersStatus === 'empty'" class="empty-state">
      <p>还没有创建 B 站收藏夹</p>
      <div class="error-actions">
        <UiButton class="primary" data-testid="cloud-fav-empty-create-btn" @click="emit('openCreate')">新建收藏夹</UiButton>
        <UiButton @click="emit('reloadFolders')">刷新</UiButton>
      </div>
    </div>

    <div v-else class="cloud-layout" :class="{ 'mobile-detail': model.mobileDetailOpen }">
      <aside class="folder-rail" aria-label="云端收藏夹列表">
        <div class="rail-header">
          <span class="rail-title">我的收藏夹 ({{ model.createdFolders.length }})</span>
          <div class="rail-header-actions">
            <UiIconButton
              v-if="model.loggedIn"
              class="rail-action-btn"
              aria-label="新建 B 站收藏夹"
              data-testid="cloud-fav-create-btn"
              @click="emit('openCreate')"
            >
              <Plus />
            </UiIconButton>
            <UiIconButton
              class="rail-action-btn"
              aria-label="刷新云端收藏夹列表"
              @click="emit('reloadFolders')"
            >
              <RefreshCw />
            </UiIconButton>
          </div>
        </div>
        <div class="rail-scroll" data-scroll-surface="y">
          <div class="rail-list" role="list" data-testid="cloud-fav-created-list">
            <button
              v-for="folder in model.createdFolders"
              :key="folder.id"
              type="button"
              class="folder-item"
              :class="{ active: folder.id === model.selectedFolderId }"
              :aria-current="folder.id === model.selectedFolderId ? 'true' : undefined"
              @click="onSelectFolder(folder.id)"
            >
              <span class="folder-thumb" aria-hidden="true">
                <img
                  v-if="folder.coverUrl && !brokenCovers[folder.id]"
                  :src="folder.coverUrl"
                  alt=""
                  loading="lazy"
                  @error="markCoverBroken(folder.id)"
                />
                <Folder v-else class="thumb-fallback" />
              </span>
              <span class="folder-meta">
                <strong class="folder-title">{{ folder.title }}</strong>
                <span class="folder-sub">
                  <span>{{ folder.mediaCount }} 个视频</span>
                  <Lock v-if="folder.isPrivate" class="private-lock" aria-label="私密收藏夹" title="私密收藏夹" />
                </span>
              </span>
            </button>
          </div>

          <template v-if="model.collectedFolders.length > 0">
            <div class="rail-sub-header" data-testid="cloud-fav-collected-header">
              <span>订阅的收藏夹 ({{ model.collectedFolders.length }})</span>
            </div>
            <div class="rail-list" role="list" data-testid="cloud-fav-collected-list">
              <button
                v-for="folder in model.collectedFolders"
                :key="folder.id"
                type="button"
                class="folder-item"
                :class="{ active: folder.id === model.selectedFolderId }"
                :aria-current="folder.id === model.selectedFolderId ? 'true' : undefined"
                @click="onSelectFolder(folder.id)"
              >
                <span class="folder-thumb" aria-hidden="true">
                  <img
                    v-if="folder.coverUrl && !brokenCovers[folder.id]"
                    :src="folder.coverUrl"
                    alt=""
                    loading="lazy"
                    @error="markCoverBroken(folder.id)"
                  />
                  <Folder v-else class="thumb-fallback" />
                </span>
                <span class="folder-meta">
                  <strong class="folder-title">{{ folder.title }}</strong>
                  <span class="folder-sub">
                    <span>{{ folder.mediaCount }} 个视频</span>
                    <Lock v-if="folder.isPrivate" class="private-lock" aria-label="私密收藏夹" title="私密收藏夹" />
                  </span>
                </span>
              </button>
            </div>
          </template>
        </div>
      </aside>

      <div ref="folderDetailRef" class="folder-detail" aria-label="收藏夹内容">
        <div class="mobile-back-row">
          <UiButton class="text-button back-btn" @click="emit('backToList')">
            <ArrowLeft aria-hidden="true" />
            <span>返回收藏夹</span>
          </UiButton>
        </div>

        <header v-if="model.selectedFolder" class="detail-header">
          <div class="detail-title-block">
            <div class="detail-title-row">
              <h2>{{ model.selectedFolder.title }}</h2>
              <Lock v-if="model.selectedFolder.isPrivate" class="private-lock" aria-label="私密收藏夹" title="私密收藏夹" />
            </div>
            <p class="detail-subtitle">
              共 {{ model.selectedFolder.mediaCount }} 个视频<template v-if="model.selectedFolder.ownership === 'collected'"> · 订阅<template v-if="model.selectedFolder.ownerName"> · {{ model.selectedFolder.ownerName }}</template></template>
            </p>
            <p v-if="model.selectedFolder.intro" class="detail-intro">{{ model.selectedFolder.intro }}</p>
          </div>

          <div class="detail-actions">
            <UiButton
              class="primary action-btn"
              :disabled="model.validCount === 0"
              @click="emit('playAll')"
            >
              <Play aria-hidden="true" />
              <span>播放全部</span>
            </UiButton>
            <UiButton
              class="text-button ghost-action"
              :disabled="model.validCount === 0"
              @click="emit('enqueueAll')"
            >
              <ListPlus aria-hidden="true" />
              <span>加入队列</span>
            </UiButton>

            <UiPopover
              class="cloud-more-popover"
              label="收藏夹更多操作"
              align="right"
              data-testid="cloud-fav-more-popover"
            >
              <template #trigger>
                <MoreHorizontal aria-hidden="true" />
              </template>
              <UiButton
                class="popover-menu-item"
                aria-label="导入到本地"
                :disabled="!model.selectedFolder.mediaCount || model.importProgress.active"
                @click="emit('openImport')"
              >
                <Download aria-hidden="true" />
                <span>导入到本地</span>
              </UiButton>
              <UiButton
                class="popover-menu-item"
                aria-label="刷新收藏夹"
                :disabled="model.refreshing"
                @click="emit('refreshFolder')"
              >
                <RefreshCw aria-hidden="true" />
                <span>刷新收藏夹</span>
              </UiButton>
              <template v-if="isSelectedCreated">
                <hr class="popover-divider" />
                <UiButton
                  class="popover-menu-item"
                  aria-label="编辑收藏夹"
                  data-testid="cloud-fav-edit-btn"
                  @click="emit('openEdit')"
                >
                  <Pencil aria-hidden="true" />
                  <span>编辑收藏夹</span>
                </UiButton>
                <UiButton
                  class="popover-menu-item"
                  aria-label="清理失效视频"
                  data-testid="cloud-fav-clean-invalid-btn"
                  :disabled="!model.selectedFolder.mediaCount || Boolean(model.cleanInvalidDialog?.pending)"
                  @click="emit('openCleanInvalid')"
                >
                  <Eraser aria-hidden="true" />
                  <span>清理失效视频</span>
                </UiButton>
                <UiButton
                  v-if="!model.selectedFolder.isDefault"
                  class="popover-menu-item is-danger"
                  aria-label="删除收藏夹"
                  data-testid="cloud-fav-delete-btn"
                  @click="emit('openDelete')"
                >
                  <Trash2 aria-hidden="true" />
                  <span>删除收藏夹</span>
                </UiButton>
              </template>
              <template v-else-if="model.selectedFolder.ownership === 'collected'">
                <hr class="popover-divider" />
                <UiButton
                  class="popover-menu-item is-danger"
                  aria-label="取消订阅"
                  data-testid="cloud-fav-unsubscribe-btn"
                  @click="emit('openUnsubscribe')"
                >
                  <BookmarkMinus aria-hidden="true" />
                  <span>取消订阅</span>
                </UiButton>
              </template>
            </UiPopover>
          </div>
        </header>

        <div v-if="model.showSort || model.showSearch" class="cloud-controls-bar">
          <EditorialTabs
            v-if="model.showSort"
            class="cloud-sort-tabs"
            variant="pill"
            compact
            borderless
            aria-label="收藏夹排序"
            data-testid="cloud-fav-sort"
            :model-value="model.sortOrder"
            :items="SORT_OPTIONS"
            @change="onSortChange"
          />

          <div v-if="model.showSearch" class="cloud-filter-row" data-testid="cloud-fav-search">
            <Search class="filter-icon" aria-hidden="true" />
            <input
              type="search"
              class="filter-input"
              aria-label="搜索当前云端收藏夹"
              placeholder="搜收藏夹…"
              :value="model.searchQuery"
              @input="emit('searchChange', ($event.target as HTMLInputElement).value)"
              @keydown.escape="onSearchEscape"
            />
            <span v-if="model.searching" class="filter-spinner" role="status" aria-label="正在搜索" />
            <button
              v-if="model.searchQuery"
              type="button"
              class="filter-clear-btn"
              aria-label="清除搜索"
              @click="emit('clearSearch')"
            >
              <X aria-hidden="true" />
            </button>
          </div>
        </div>

        <p
          v-if="model.notice"
          class="notice-banner"
          :class="{ 'is-error': model.noticeIsError }"
          :role="model.noticeIsError ? 'alert' : 'status'"
        >
          {{ model.notice }}
        </p>

        <div v-if="model.resourcesStatus === 'loading' && !model.videos.length" class="cloud-grid" aria-busy="true" aria-label="正在加载收藏夹视频">
          <article v-for="idx in 6" :key="`res-skel-${idx}`" class="cloud-skeleton">
            <UiSkeleton cover />
            <UiSkeleton :lines="2" />
          </article>
        </div>

        <div v-else-if="model.resourcesStatus === 'error' && !model.videos.length" class="empty-state" role="alert">
          <p>{{ model.resourcesError || '暂时无法加载收藏夹视频' }}</p>
          <UiButton @click="emit('refreshFolder')">重试</UiButton>
        </div>

        <div v-else-if="model.resourcesStatus === 'empty'" class="empty-state">
          <template v-if="model.activeKeyword">
            <p>未找到包含「{{ model.activeKeyword }}」的收藏视频</p>
            <UiButton class="text-button clear-filter-link" @click="emit('clearSearch')">清除搜索</UiButton>
          </template>
          <p v-else>这个收藏夹还是空的</p>
        </div>

        <template v-else-if="model.videos.length">
          <div class="cloud-grid" :aria-busy="model.refreshing || model.loadingMore" aria-label="云端收藏夹视频列表">
            <template v-for="video in model.videos" :key="videoKey(video)">
              <article
                v-if="video.invalid"
                class="invalid-tile"
                :class="{ 'is-removing': model.removingVideoKey === videoKey(video) }"
                data-testid="invalid-cloud-video"
              >
                <div class="invalid-cover" aria-hidden="true">
                  <span class="invalid-label">已失效</span>
                </div>
                <div class="invalid-caption">
                  <div class="invalid-caption-head">
                    <strong class="invalid-title">{{ video.title }}</strong>
                    <button
                      v-if="isSelectedCreated"
                      type="button"
                      class="invalid-remove-btn"
                      :disabled="Boolean(model.removingVideoKey)"
                      :aria-label="`移出失效视频 ${video.title}`"
                      data-testid="invalid-cloud-remove-btn"
                      @click="emit('removeVideo', video)"
                    >
                      <X aria-hidden="true" />
                    </button>
                  </div>
                  <small>{{ video.authorName }}</small>
                </div>
              </article>
              <VideoTile
                v-else
                :class="{ 'is-removing': model.removingVideoKey === videoKey(video) }"
                :video="video"
                :play-count-label="video.playCountLabel"
                :author-id="video.authorId"
                :menu-move-label="canOrganizeAcrossFolders && video.aid && video.aid > 0 ? '移至其他收藏夹' : ''"
                :menu-copy-label="canOrganizeAcrossFolders && video.aid && video.aid > 0 ? '复制到收藏夹' : ''"
                :menu-remove-label="isSelectedCreated ? '移出此收藏夹' : ''"
                @open="emit('openVideo', $event)"
                @menu-move="emit('openMoveVideo', video)"
                @menu-copy="emit('openCopyVideo', video)"
                @menu-remove="emit('removeVideo', video)"
              />
            </template>
          </div>

          <div v-if="model.loadMoreError" class="cloud-load-error" role="alert">
            <span>{{ model.loadMoreError }}</span>
            <button type="button" class="retry-inline" @click="emit('loadMore')">点击重试</button>
          </div>
          <div v-else-if="model.loadingMore" class="cloud-loading" role="status" aria-label="正在加载更多">
            <UiSpinner class="cloud-spinner" />
          </div>
          <div v-if="model.hasMore" :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" data-testid="cloud-load-more-sentinel" />
          <p v-else class="cloud-end">已加载全部 {{ model.videos.length }} 个条目</p>
        </template>
      </div>
    </div>

    <CloudFolderDialog
      :folder-dialog="model.folderDialog"
      :delete-dialog="model.deleteDialog"
      @close-folder="emit('closeFolderDialog')"
      @update-title="emit('folderTitleChange', $event)"
      @update-intro="emit('folderIntroChange', $event)"
      @update-private="emit('folderPrivateChange', $event)"
      @submit-folder="emit('submitFolderDialog')"
      @close-delete="emit('closeDeleteDialog')"
      @confirm-delete="emit('confirmDeleteFolder')"
    />

    <Transition name="dialog-motion">
      <UiDialog
        v-if="model.unsubscribeDialog?.open"
        title="取消订阅收藏夹"
        data-testid="cloud-fav-unsubscribe-dialog"
        @close="emit('closeUnsubscribeDialog')"
      >
        <div class="unsubscribe-confirm">
          <p class="unsubscribe-confirm-copy">
            确定取消订阅「{{ model.unsubscribeDialog.title }}」吗？取消后将从你的订阅收藏夹列表中移除。
          </p>
          <p
            v-if="model.unsubscribeDialog.error"
            class="message error"
            role="alert"
            data-testid="cloud-fav-unsubscribe-error"
          >
            {{ model.unsubscribeDialog.error }}
          </p>
          <div class="dialog-actions">
            <UiButton
              ref="cancelUnsubBtnRef"
              autofocus
              data-testid="cloud-fav-unsubscribe-cancel"
              :disabled="model.unsubscribeDialog.pending"
              @click="emit('closeUnsubscribeDialog')"
            >
              取消
            </UiButton>
            <UiButton
              class="danger confirm-unsubscribe-btn"
              data-testid="cloud-fav-unsubscribe-confirm"
              :loading="model.unsubscribeDialog.pending"
              @click="emit('confirmUnsubscribe')"
            >
              确认取消订阅
            </UiButton>
          </div>
        </div>
      </UiDialog>
    </Transition>

    <Transition name="dialog-motion">
      <UiDialog
        v-if="model.cleanInvalidDialog?.open"
        title="清理失效视频"
        data-testid="cloud-fav-clean-invalid-dialog"
        @close="emit('closeCleanInvalidDialog')"
      >
        <div class="unsubscribe-confirm">
          <p class="unsubscribe-confirm-copy">
            将从「{{ model.cleanInvalidDialog.title }}」中永久移除全部已失效视频，此操作不可撤销。
          </p>
          <p
            v-if="model.cleanInvalidDialog.error"
            class="message error"
            role="alert"
            data-testid="cloud-fav-clean-invalid-error"
          >
            {{ model.cleanInvalidDialog.error }}
          </p>
          <div class="dialog-actions">
            <UiButton
              ref="cancelCleanBtnRef"
              autofocus
              data-testid="cloud-fav-clean-invalid-cancel"
              :disabled="model.cleanInvalidDialog.pending"
              @click="emit('closeCleanInvalidDialog')"
            >
              取消
            </UiButton>
            <UiButton
              class="danger confirm-unsubscribe-btn"
              data-testid="cloud-fav-clean-invalid-confirm"
              :loading="model.cleanInvalidDialog.pending"
              @click="emit('confirmCleanInvalid')"
            >
              确认清理
            </UiButton>
          </div>
        </div>
      </UiDialog>
    </Transition>

    <CloudFolderMoveDialog
      v-if="model.moveCopyDialog"
      :dialog="model.moveCopyDialog"
      :folders="model.createdFolders"
      @close="emit('closeMoveCopyDialog')"
      @select-target="emit('confirmMoveCopy', $event)"
    />

    <Transition name="dialog-motion">
      <UiDialog v-if="model.importDialogOpen" title="导入到本地收藏夹" @close="emit('closeImport')">
        <form class="import-form" @submit.prevent="emit('confirmImport')">
          <EditorialTabs
            stretch
            compact
            aria-label="导入方式"
            :disabled="model.importProgress.active"
            :model-value="model.importMode"
            :items="IMPORT_MODES"
            @change="onImportModeChange"
          />

          <template v-if="model.importMode === 'new'">
            <label class="field-group">
              <span>新建收藏夹名称</span>
              <UiTextField
                autofocus
                :disabled="model.importProgress.active"
                :model-value="model.importFolderName"
                placeholder="输入收藏夹名称"
                @update:model-value="emit('importFolderNameChange', $event)"
              />
            </label>
            <label class="field-group">
              <span>创建位置</span>
              <UiSelect
                aria-label="父收藏夹"
                :disabled="model.importProgress.active"
                :model-value="model.importParentNodeId"
                :items="localSelectItems"
                @change="(value) => emit('importParentChange', String(value))"
              />
            </label>
          </template>

          <label v-else class="field-group">
            <span>目标本地收藏夹</span>
            <UiSelect
              aria-label="目标本地收藏夹"
              :disabled="model.importProgress.active"
              :model-value="model.importTargetNodeId"
              :items="localSelectItems"
              @change="(value) => emit('importTargetChange', String(value))"
            />
          </label>

          <div v-if="model.importProgress.active" class="import-progress" role="status">
            <p class="progress-text">{{ importStatusText }}</p>
            <UiProgress :value="model.importProgress.done" :max="Math.max(1, model.importProgress.total)" />
          </div>

          <p v-if="model.importError" class="message error" role="alert">{{ model.importError }}</p>

          <div class="dialog-actions">
            <UiButton @click="model.importProgress.active ? emit('cancelImport') : emit('closeImport')">
              {{ model.importProgress.active ? '取消导入' : '取消' }}
            </UiButton>
            <UiButton
              type="submit"
              class="primary"
              :loading="model.importProgress.active"
              :disabled="model.importMode === 'new' && !model.importFolderName.trim()"
            >
              开始导入
            </UiButton>
          </div>
        </form>
      </UiDialog>
    </Transition>
  </section>
</template>

<style scoped>
.cloud-favorites {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1.25rem;
  align-content: start;
  min-width: 0;
}

.login-gate {
  width: min(100%, 28rem);
  margin: 2rem auto;
  display: grid;
  justify-items: center;
  align-content: center;
  gap: 0.85rem;
  padding: 2.5rem 1.75rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  text-align: center;
}

.gate-icon {
  width: 2.15rem;
  height: 2.15rem;
  color: var(--muted);
}

.login-gate h2 {
  margin: 0;
  font-size: var(--text-section, 0.9375rem);
  font-weight: 600;
  color: var(--ink);
}

.login-gate p {
  margin: 0;
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.55;
  max-width: 22rem;
}

.empty-state {
  display: grid;
  justify-items: center;
  gap: 0.75rem;
  padding: 3rem 1.25rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  text-align: center;
  color: var(--muted);
  font-size: var(--text-body, 0.875rem);
}

.error-actions {
  display: flex;
  gap: 0.65rem;
  flex-wrap: wrap;
  justify-content: center;
}

.cloud-layout {
  display: grid;
  grid-template-columns: 16.5rem minmax(0, 1fr);
  gap: 1.5rem;
  align-items: start;
}

.folder-rail {
  position: sticky;
  top: 0;
  align-self: start;
  max-height: calc(100svh - var(--bar-height, 3.75rem) - var(--bottom-chrome-offset, var(--mini-player-offset, 0px)) - 5.25rem);
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  padding: 0.85rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  min-width: 0;
  overflow: clip;
}

.rail-header {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding: 0 0.25rem 0.25rem;
}

.rail-title {
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.rail-header-actions {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  flex-shrink: 0;
}

.rail-action-btn {
  width: 2rem;
  min-width: 2rem;
  min-height: 2rem;
  padding: 0.3rem;
  border-radius: var(--radius-pill, 999px);
  color: var(--muted);
}

.rail-action-btn:hover:not(:disabled) {
  background: var(--surface-2);
  color: var(--ink);
}

.rail-action-btn svg {
  width: 0.92rem;
  height: 0.92rem;
}

.rail-sub-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-top: 0.5rem;
  padding: 0.75rem 0.25rem 0.25rem;
  border-top: 1px solid var(--border-subtle);
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.rail-skeletons {
  display: grid;
  gap: 0.5rem;
}

.rail-scroll {
  flex: 1 1 auto;
  min-height: 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-content: start;
  gap: 0.5rem;
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
}

.rail-list {
  display: grid;
  gap: 0.25rem;
}

.folder-item {
  display: grid;
  grid-template-columns: 3.5rem minmax(0, 1fr);
  gap: 0.65rem;
  align-items: center;
  width: 100%;
  min-height: 3.4rem;
  padding: 0.45rem 0.55rem;
  border: 1px solid transparent;
  border-radius: var(--radius-sm, 10px);
  background: transparent;
  text-align: left;
  justify-content: start;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.folder-item:hover {
  background: var(--surface-hover);
}

.folder-item:active:not(:disabled) {
  opacity: 0.78;
}

.folder-item.active {
  background: var(--surface-2);
  border-color: var(--border-subtle);
}

.folder-item:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: -2px;
}

.folder-thumb {
  display: grid;
  place-items: center;
  width: 3.5rem;
  aspect-ratio: 16 / 9;
  border-radius: 7px;
  overflow: hidden;
  background: var(--surface-2);
  box-shadow: inset 0 0 0 1px var(--border-inner);
  flex-shrink: 0;
}

.folder-thumb img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.thumb-fallback {
  width: 1rem;
  height: 1rem;
  color: var(--muted);
}

.folder-meta {
  display: grid;
  gap: 0.18rem;
  min-width: 0;
}

.folder-title {
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.folder-item.active .folder-title {
  font-weight: 600;
}

.folder-sub {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  font-size: 0.72rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.private-lock {
  width: 0.78rem;
  height: 0.78rem;
  color: var(--muted);
  flex-shrink: 0;
}

.folder-detail {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1.15rem;
  min-width: 0;
  align-content: start;
}

.mobile-back-row {
  display: none;
}

.back-btn {
  justify-content: flex-start;
  gap: 0.35rem;
  font-size: var(--text-meta, 0.8125rem);
  min-height: 2.5rem;
}

.detail-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.85rem 1rem;
  padding: 0.9rem 1.1rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
}

.detail-title-block {
  display: grid;
  gap: 0.2rem;
  min-width: 0;
  flex: 1 1 12rem;
}

.detail-title-row {
  display: flex;
  align-items: center;
  gap: 0.45rem;
  min-width: 0;
}

.detail-title-row h2 {
  margin: 0;
  font-size: 1rem;
  font-weight: 600;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.detail-title-row .private-lock {
  width: 0.875rem;
  height: 0.875rem;
}

.detail-subtitle {
  margin: 0;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.detail-intro {
  margin: 0.15rem 0 0;
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.5;
  color: var(--ink-secondary);
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.detail-actions {
  display: flex;
  flex-wrap: nowrap;
  align-items: center;
  gap: 0.45rem;
  flex-shrink: 0;
}

.action-btn {
  min-height: var(--ui-control-height, 2.25rem);
  font-size: var(--text-meta, 0.8125rem);
  padding: 0.35rem 0.95rem;
  white-space: nowrap;
}

.ghost-action {
  min-height: var(--ui-control-height, 2.25rem);
  font-size: var(--text-meta, 0.8125rem);
  padding: 0.35rem 0.75rem;
  color: var(--ink-secondary);
  white-space: nowrap;
}

.action-btn svg,
.ghost-action svg {
  width: 0.9rem;
  height: 0.9rem;
  flex-shrink: 0;
}

.cloud-more-popover :deep(.ui-popover-content) {
  min-width: 10.5rem;
}

.popover-menu-item {
  gap: 0.55rem;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  white-space: nowrap;
}

.popover-menu-item svg {
  width: 0.92rem;
  height: 0.92rem;
  flex-shrink: 0;
}

.cloud-more-popover :deep(.popover-menu-item.is-danger) {
  color: var(--danger);
}

.cloud-more-popover :deep(.popover-menu-item.is-danger:hover:not(:disabled)) {
  background: var(--danger-soft);
  color: var(--danger);
}

.popover-divider {
  margin: 0.25rem 0.35rem;
  border: 0;
  border-top: 1px solid var(--border-subtle);
}

.cloud-controls-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.65rem 1rem;
  min-width: 0;
}

.cloud-sort-tabs {
  flex: 0 1 auto;
  min-width: 0;
  max-width: 100%;
}

@media (pointer: coarse) {
  .cloud-controls-bar .cloud-sort-tabs.editorial-tabs.is-pill :deep(.editorial-tab) {
    min-height: 2.75rem;
  }
}

:root[data-appearance="dark"] .cloud-sort-tabs :deep(.editorial-tab.is-active) {
  background: var(--surface-3, #272932);
  border-color: var(--border-strong);
}

@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .cloud-sort-tabs :deep(.editorial-tab.is-active) {
    background: var(--surface-3, #272932);
    border-color: var(--border-strong);
  }
}

.cloud-filter-row {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  flex: 0 1 18rem;
  min-width: min(100%, 13rem);
  max-width: 24rem;
  min-height: 2.35rem;
  padding: 0 0.35rem 0 0.9rem;
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  min-width: 0;
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.cloud-filter-row:focus-within {
  border-color: var(--focus);
  background: var(--surface-1);
}

.filter-icon {
  width: 0.92rem;
  height: 0.92rem;
  color: var(--muted);
  flex-shrink: 0;
}

.filter-input {
  flex: 1 1 0;
  min-width: 0;
  min-height: 2.25rem;
  padding: 0.25rem 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  outline: none;
}

.filter-input::placeholder {
  color: var(--ink-tertiary);
}

.filter-input::-webkit-search-cancel-button,
.filter-input::-webkit-search-decoration {
  -webkit-appearance: none;
  appearance: none;
  display: none;
}

.filter-spinner {
  width: 0.88rem;
  height: 0.88rem;
  border: 1.5px solid var(--border-strong);
  border-top-color: var(--ink);
  border-radius: 50%;
  flex-shrink: 0;
  animation: cloud-filter-spin 0.7s linear infinite;
}

.filter-clear-btn {
  display: grid;
  place-items: center;
  width: 1.85rem;
  height: 1.85rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  flex-shrink: 0;
}

.filter-clear-btn:hover {
  color: var(--ink);
  background: var(--surface-hover);
}

.filter-clear-btn:active:not(:disabled) {
  opacity: 0.78;
}

.filter-clear-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.filter-clear-btn svg {
  width: 0.88rem;
  height: 0.88rem;
}

.clear-filter-link {
  margin-top: 0.25rem;
  font-size: var(--text-meta, 0.8125rem);
}

@keyframes cloud-filter-spin {
  to {
    transform: rotate(360deg);
  }
}

.notice-banner {
  margin: 0;
  padding: 0.65rem 1rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink);
}

.notice-banner.is-error {
  background: var(--danger-soft);
  border-color: color-mix(in srgb, var(--danger) 30%, transparent);
  color: var(--danger);
  box-shadow: none;
}

.cloud-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(13.5rem, 1fr));
  gap: 1.35rem 1rem;
  contain: style;
}

:deep(.video-tile.is-removing),
.invalid-tile.is-removing {
  opacity: 0.42;
  pointer-events: none;
}

.cloud-skeleton {
  display: grid;
  gap: 0.6rem;
  min-width: 0;
  align-content: start;
}

.invalid-tile {
  display: flex;
  flex-direction: column;
  min-width: 0;
  cursor: default;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.invalid-cover {
  position: relative;
  display: grid;
  place-items: center;
  width: 100%;
  aspect-ratio: 16 / 9;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  box-shadow: inset 0 0 0 1px var(--border-inner);
  opacity: 0.84;
}

.invalid-label {
  padding: 0.2rem 0.65rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1);
  border: 1px solid var(--border-strong);
  color: var(--ink-secondary);
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
}

.invalid-caption {
  display: grid;
  gap: 0.25rem;
  padding-top: 0.6rem;
  min-width: 0;
}

.invalid-caption-head {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: start;
  gap: 0.25rem;
  min-width: 0;
}

.invalid-title {
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  line-height: 1.45;
  color: var(--ink-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.invalid-remove-btn {
  display: grid;
  place-items: center;
  width: 2rem;
  min-width: 2rem;
  min-height: 2rem;
  margin: -0.2rem -0.25rem 0 0;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  flex-shrink: 0;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.invalid-remove-btn:hover:not(:disabled) {
  background: var(--danger-soft);
  color: var(--danger);
}

.invalid-remove-btn:active:not(:disabled) {
  opacity: 0.78;
}

.invalid-remove-btn:disabled {
  opacity: 0.42;
  cursor: default;
}

.invalid-remove-btn svg {
  width: 0.92rem;
  height: 0.92rem;
}

.invalid-caption small {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

.infinite-sentinel {
  height: 1px;
  width: 100%;
  pointer-events: none;
}

.cloud-loading {
  display: flex;
  align-items: center;
  justify-content: center;
  height: 2rem;
  padding: 0.5rem 0;
}

.cloud-spinner {
  width: 0.9rem;
  height: 0.9rem;
  border-width: 1.5px;
  color: var(--muted);
  opacity: 0.75;
}

.cloud-load-error {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 0.5rem;
  min-height: 2.75rem;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.retry-inline {
  min-height: 2.25rem;
  padding: 0 0.75rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
}

.retry-inline:hover {
  background: var(--surface-hover);
}

.cloud-end {
  text-align: center;
  padding: 1rem 0 0.5rem;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.import-form {
  display: grid;
  gap: 1rem;
}

.field-group {
  display: grid;
  gap: 0.4rem;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.import-progress {
  display: grid;
  gap: 0.45rem;
}

.progress-text {
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink);
  font-variant-numeric: tabular-nums;
}

.dialog-actions {
  display: flex;
  justify-content: flex-end;
  gap: 0.5rem;
  margin-top: 0.5rem;
}

@media (max-width: 899px) {
  .cloud-layout {
    grid-template-columns: 1fr;
    gap: 1rem;
  }
  .folder-rail {
    position: static;
    max-height: none;
    overflow: visible;
  }
  .rail-scroll {
    overflow-y: visible;
    overflow-x: clip;
    overscroll-behavior: auto;
  }
  .cloud-layout:not(.mobile-detail) .folder-detail {
    display: none;
  }
  .cloud-layout.mobile-detail .folder-rail {
    display: none;
  }
  .cloud-layout.mobile-detail .mobile-back-row {
    display: flex;
  }
}

@media (max-width: 600px) {
  .rail-action-btn {
    width: 2.5rem;
    min-width: 2.5rem;
    min-height: 2.5rem;
  }
  .detail-header {
    padding: 0.8rem 0.9rem;
  }
  .cloud-controls-bar {
    flex-direction: column;
    align-items: stretch;
    gap: 0.55rem;
  }
  .cloud-filter-row {
    order: 1;
    flex: 0 0 auto;
    width: 100%;
    max-width: none;
    min-width: 0;
    min-height: 2.65rem;
  }
  .cloud-sort-tabs {
    order: 2;
    align-self: flex-start;
  }
  .cloud-controls-bar .cloud-sort-tabs.editorial-tabs.is-pill {
    gap: 0.25rem;
  }
  .cloud-controls-bar .cloud-sort-tabs.editorial-tabs.is-pill :deep(.editorial-tab) {
    min-height: 2.75rem;
    padding: 0 0.65rem;
    font-size: var(--text-meta, 0.8125rem);
  }
  .action-btn,
  .ghost-action,
  .filter-input,
  .clear-filter-link,
  .retry-inline {
    min-height: 2.5rem;
  }
  .filter-clear-btn {
    width: 2.25rem;
    height: 2.25rem;
  }
  .cloud-grid {
    grid-template-columns: 1fr;
    gap: 1.15rem;
  }
  .cloud-skeleton {
    grid-template-columns: 7.5rem minmax(0, 1fr);
    gap: 0.75rem;
    align-items: start;
  }
  .invalid-tile {
    display: grid;
    grid-template-columns: 7.5rem minmax(0, 1fr);
    gap: 0.75rem;
    align-items: start;
  }
  .invalid-cover {
    border-radius: 8px;
  }
  .invalid-caption {
    padding-top: 0;
  }
  .invalid-remove-btn {
    width: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
    margin: -0.45rem -0.5rem 0 0;
  }
}

.unsubscribe-confirm {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.9rem;
  min-width: 0;
}

.unsubscribe-confirm-copy {
  margin: 0;
  font-size: var(--text-body, 0.875rem);
  line-height: 1.6;
  color: var(--ink-secondary);
}

.confirm-unsubscribe-btn {
  border: 1px solid color-mix(in srgb, var(--danger) 28%, transparent);
}

@media (max-width: 380px) {
  .detail-actions {
    gap: 0.35rem;
  }
  .action-btn {
    padding: 0.35rem 0.85rem;
    font-size: 0.8125rem;
  }
  .ghost-action {
    padding: 0.35rem 0.7rem;
    font-size: 0.8125rem;
  }
}
</style>
