<script setup lang="ts">
import { computed, ref, type ComponentPublicInstance } from 'vue'
import { ArrowLeft, Cloud, Download, Folder, ListPlus, Lock, Play, RefreshCw, Search, X } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { EditorialTabs, UiButton, UiDialog, UiIconButton, UiProgress, UiSelect, UiSkeleton, UiTextField } from '@/components/ui'
import type { CloudFavoritesViewModel } from '@/pages/favorites/types'

const IMPORT_MODES = [
  { value: 'new', label: '新建本地文件夹' },
  { value: 'existing', label: '导入到已有文件夹' },
]

const props = defineProps<{
  model: CloudFavoritesViewModel
  loadMoreTrigger: (element: Element | ComponentPublicInstance | null) => void
}>()

const emit = defineEmits<{
  goLogin: []
  reloadFolders: []
  selectFolder: [folderId: number]
  backToList: []
  refreshFolder: []
  searchChange: [value: string]
  clearSearch: []
  loadMore: []
  playAll: []
  enqueueAll: []
  openVideo: [videoId: string]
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
      <UiButton @click="emit('reloadFolders')">刷新</UiButton>
    </div>

    <div v-else class="cloud-layout" :class="{ 'mobile-detail': model.mobileDetailOpen }">
      <aside class="folder-rail" aria-label="云端收藏夹列表">
        <div class="rail-header">
          <span class="rail-title">我的收藏夹 ({{ model.folders.length }})</span>
          <UiIconButton class="rail-refresh" aria-label="刷新云端收藏夹列表" @click="emit('reloadFolders')">
            <RefreshCw />
          </UiIconButton>
        </div>
        <div class="rail-list" role="list">
          <button
            v-for="folder in model.folders"
            :key="folder.id"
            type="button"
            class="folder-item"
            :class="{ active: folder.id === model.selectedFolderId }"
            :aria-current="folder.id === model.selectedFolderId ? 'true' : undefined"
            @click="emit('selectFolder', folder.id)"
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
      </aside>

      <div class="folder-detail" aria-label="收藏夹内容">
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
            <p class="detail-subtitle">共 {{ model.selectedFolder.mediaCount }} 个视频</p>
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
            <UiButton
              class="text-button ghost-action"
              :disabled="!model.selectedFolder.mediaCount || model.importProgress.active"
              @click="emit('openImport')"
            >
              <Download aria-hidden="true" />
              <span>导入到本地</span>
            </UiButton>
            <UiIconButton
              class="icon-button"
              aria-label="刷新当前收藏夹"
              :disabled="model.refreshing"
              @click="emit('refreshFolder')"
            >
              <RefreshCw />
            </UiIconButton>
          </div>
        </header>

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

        <p v-if="model.notice" class="notice-banner" role="status">{{ model.notice }}</p>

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
            <template v-for="video in model.videos" :key="video.videoId">
              <article
                v-if="video.invalid"
                class="invalid-tile"
                aria-disabled="true"
                data-testid="invalid-cloud-video"
              >
                <div class="invalid-cover">
                  <span class="invalid-label">已失效</span>
                </div>
                <div class="invalid-caption">
                  <strong>{{ video.title }}</strong>
                  <small>{{ video.authorName }}</small>
                </div>
              </article>
              <VideoTile
                v-else
                :video="video"
                :play-count-label="video.playCountLabel"
                :author-id="video.authorId"
                @open="emit('openVideo', $event)"
              />
            </template>
          </div>

          <div v-if="model.hasMore" :ref="loadMoreTrigger" class="cloud-footer">
            <UiButton class="text-button" :loading="model.loadingMore" @click="emit('loadMore')">
              {{ model.loadingMore ? '加载中…' : '加载更多' }}
            </UiButton>
          </div>
          <p v-else class="cloud-end">已加载全部 {{ model.videos.length }} 个条目</p>
        </template>
      </div>
    </div>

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
.cloud-favorites { display: grid; gap: 1.25rem; align-content: start; }
.login-gate { display: grid; justify-items: center; align-content: center; gap: .85rem; min-height: 45vh; padding: 2rem 1rem; text-align: center; }
.gate-icon { width: 2.25rem; height: 2.25rem; color: var(--muted); }
.login-gate p { color: var(--muted); font-size: .85rem; max-width: 24rem; }
.error-actions { display: flex; gap: .75rem; flex-wrap: wrap; justify-content: center; }
.cloud-layout { display: grid; grid-template-columns: 16rem minmax(0, 1fr); gap: 1.75rem; align-items: start; }
.folder-rail { display: grid; gap: .5rem; min-width: 0; border-right: 1px solid var(--line); padding-right: 1.15rem; }
.rail-header { display: flex; align-items: center; justify-content: space-between; gap: .5rem; padding-bottom: .35rem; }
.rail-title { font-size: .78rem; font-weight: 500; color: var(--muted); font-variant-numeric: tabular-nums; }
.rail-refresh { width: 2.5rem; min-width: 2.5rem; min-height: 2.5rem; padding: .4rem; color: var(--muted); }
.rail-refresh svg { width: .95rem; height: .95rem; }
.rail-skeletons { display: grid; gap: .5rem; }
.rail-list { display: grid; gap: .2rem; }
.folder-item { display: grid; grid-template-columns: 3.5rem minmax(0, 1fr); gap: .65rem; align-items: center; width: 100%; min-height: 3.5rem; padding: .45rem .55rem; border: 0; border-left: 2px solid transparent; border-radius: 0 .25rem .25rem 0; background: transparent; text-align: left; justify-content: start; transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing); }
.folder-item:hover { background: var(--soft); }
.folder-item:active:not(:disabled) { background: var(--soft); opacity: .78; }
.folder-item.active { background: var(--soft); border-left-color: var(--ink); }
.folder-thumb { display: grid; place-items: center; width: 3.5rem; aspect-ratio: 16/9; border-radius: .2rem; overflow: hidden; background: var(--soft); flex-shrink: 0; }
.folder-thumb img { display: block; width: 100%; height: 100%; object-fit: cover; }
.thumb-fallback { width: 1rem; height: 1rem; color: var(--muted); }
.folder-meta { display: grid; gap: .18rem; min-width: 0; }
.folder-title { font-size: .83rem; font-weight: 550; color: var(--ink); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.folder-sub { display: inline-flex; align-items: center; gap: .35rem; font-size: .72rem; color: var(--muted); font-variant-numeric: tabular-nums; }
.private-lock { width: .78rem; height: .78rem; color: var(--muted); flex-shrink: 0; }
.folder-detail { display: grid; gap: 1.25rem; min-width: 0; align-content: start; }
.mobile-back-row { display: none; }
.back-btn { justify-content: flex-start; gap: .35rem; font-size: .82rem; min-height: 2.75rem; }
.detail-header { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .85rem 1rem; padding-bottom: 1rem; border-bottom: 1px solid var(--line); }
.detail-title-block { display: grid; gap: .2rem; min-width: 0; }
.detail-title-row { display: flex; align-items: center; gap: .45rem; min-width: 0; }
.detail-title-row h2 { font-size: 1.05rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.detail-subtitle { font-size: .76rem; color: var(--muted); font-variant-numeric: tabular-nums; }
.detail-actions { display: flex; flex-wrap: wrap; align-items: center; gap: .4rem; }
.action-btn { min-height: 2.5rem; font-size: .8rem; padding: .35rem .8rem; }
.ghost-action { min-height: 2.5rem; font-size: .8rem; padding: .35rem .6rem; color: var(--muted); }
.ghost-action:hover:not(:disabled) { color: var(--ink); background: var(--soft); }
.action-btn svg, .ghost-action svg { width: .95rem; height: .95rem; }
.cloud-filter-row { display: flex; align-items: center; gap: .45rem; border-bottom: 1px solid var(--line); min-width: 0; transition: border-color var(--motion-duration) var(--motion-easing); }
.cloud-filter-row:focus-within { border-bottom-color: var(--ink); }
.filter-icon { width: .95rem; height: .95rem; color: var(--muted); flex-shrink: 0; }
.filter-input { flex: 1 1 auto; min-width: 0; min-height: 2.5rem; padding: .35rem 0; border: 0; background: transparent; color: var(--ink); font: inherit; font-size: .84rem; outline: none; }
.filter-input::placeholder { color: var(--muted); }
.filter-input::-webkit-search-cancel-button { -webkit-appearance: none; appearance: none; }
.filter-spinner { width: .88rem; height: .88rem; border: 1.5px solid var(--line); border-top-color: var(--ink); border-radius: 999px; flex-shrink: 0; animation: cloud-filter-spin .7s linear infinite; }
.filter-clear-btn { display: inline-flex; align-items: center; justify-content: center; width: 2.5rem; min-width: 2.5rem; min-height: 2.5rem; padding: 0; border: 0; border-radius: .25rem; background: transparent; color: var(--muted); cursor: pointer; flex-shrink: 0; }
.filter-clear-btn:hover { color: var(--ink); background: var(--soft); }
.filter-clear-btn:active:not(:disabled) { background: var(--soft); opacity: .78; }
.filter-clear-btn:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
.filter-clear-btn svg { width: .9rem; height: .9rem; }
.clear-filter-link { margin-top: .5rem; min-height: 2.5rem; font-size: .82rem; color: var(--ink); text-decoration: underline; text-underline-offset: .25rem; }
@keyframes cloud-filter-spin { to { transform: rotate(360deg); } }
.notice-banner { padding: .45rem 0; border-bottom: 1px solid var(--line); font-size: .8rem; color: var(--ink); }
.cloud-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr)); gap: 2rem 1.25rem; contain: layout style; }
.cloud-grid > :deep(.video-tile), .cloud-grid > .invalid-tile { content-visibility: auto; contain-intrinsic-size: auto 16rem; overflow-clip-margin: 6px; }
.cloud-skeleton { display: grid; gap: .6rem; min-width: 0; align-content: start; }
.invalid-tile { display: flex; flex-direction: column; min-width: 0; opacity: .55; filter: grayscale(1); cursor: default; }
.invalid-cover { position: relative; display: grid; place-items: center; width: 100%; aspect-ratio: 16/9; border-radius: .25rem; background: var(--soft); }
.invalid-label { color: var(--muted); font-size: .76rem; letter-spacing: .04em; }
.invalid-caption { display: grid; gap: .25rem; padding-top: .6rem; min-width: 0; }
.invalid-caption strong { font-size: .85rem; font-weight: 500; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.invalid-caption small { font-size: .74rem; color: var(--muted); }
.cloud-footer { display: flex; justify-content: center; padding: 1rem 0 .5rem; }
.cloud-end { text-align: center; padding: 1rem 0 .5rem; font-size: .75rem; color: var(--muted); font-variant-numeric: tabular-nums; }
.import-form { display: grid; gap: 1rem; }
.field-group { display: grid; gap: .4rem; font-size: .82rem; color: var(--muted); }
.import-progress { display: grid; gap: .45rem; }
.progress-text { font-size: .8rem; color: var(--ink); font-variant-numeric: tabular-nums; }
.dialog-actions { display: flex; justify-content: flex-end; gap: .5rem; margin-top: .5rem; }

@media (max-width: 899px) {
  .cloud-layout { grid-template-columns: 1fr; gap: 1rem; }
  .folder-rail { border-right: 0; padding-right: 0; }
  .cloud-layout:not(.mobile-detail) .folder-detail { display: none; }
  .cloud-layout.mobile-detail .folder-rail { display: none; }
  .cloud-layout.mobile-detail .mobile-back-row { display: flex; }
}

@media (max-width: 600px) {
  .action-btn, .ghost-action, .filter-input, .filter-clear-btn, .clear-filter-link { min-height: 2.75rem; }
  .filter-clear-btn { width: 2.75rem; min-width: 2.75rem; }
  .cloud-grid { grid-template-columns: 1fr; gap: 1.25rem; }
  .cloud-grid > :deep(.video-tile), .cloud-grid > .invalid-tile { contain-intrinsic-size: auto 5.5rem; }
  .cloud-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
  .invalid-tile { display: grid; grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
  .invalid-caption { padding-top: .1rem; }
  .detail-actions { width: 100%; }
}
</style>
