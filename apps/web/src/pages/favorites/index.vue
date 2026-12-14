<script setup lang="ts">
import { onActivated, onDeactivated, ref, watch } from 'vue'
import { useRoute, useRouter, type LocationQueryRaw } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import { EditorialTabs } from '@/components/ui'
import CloudFavoritesView from '@/pages/favorites/components/CloudFavoritesView.vue'
import FavoritesPageView from '@/pages/favorites/components/FavoritesPageView.vue'
import PgcFollowView from '@/pages/favorites/components/PgcFollowView.vue'
import WatchLaterView from '@/pages/favorites/components/WatchLaterView.vue'
import { useCloudFavoritesPage } from '@/pages/favorites/hooks/useCloudFavoritesPage'
import { useFavoritesPage } from '@/pages/favorites/hooks/useFavoritesPage'
import { usePgcFollowPage } from '@/pages/favorites/hooks/usePgcFollowPage'
import { usePgcTimeline } from '@/pages/favorites/hooks/usePgcTimeline'
import { useWatchLaterPage } from '@/pages/favorites/hooks/useWatchLaterPage'
import type { FavoritesTab } from '@/pages/favorites/types'
import { useServices } from '@/services/context'

defineOptions({ name: 'FavoritesPage' })

const FAVORITES_TABS = [
  { value: 'local', label: '本地收藏' },
  { value: 'cloud', label: 'B 站收藏' },
  { value: 'watch-later', label: '稍后再看' },
  { value: 'pgc-follow', label: '追番追剧' },
]

function parseTab(raw: unknown): FavoritesTab {
  if (raw === 'cloud') return 'cloud'
  if (raw === 'watch-later') return 'watch-later'
  if (raw === 'pgc-follow' || raw === 'bangumi' || raw === 'pgc') return 'pgc-follow'
  return 'local'
}

type PgcSubView = 'follow' | 'timeline'

function parsePgcView(raw: unknown): PgcSubView {
  return raw === 'timeline' ? 'timeline' : 'follow'
}

const route = useRoute()
const router = useRouter()
const services = useServices()
const activeTab = ref<FavoritesTab>(parseTab(route.query.tab))
const pgcView = ref<PgcSubView>(parsePgcView(route.query.view))

const { vm, actions } = useFavoritesPage(services, (path) => {
  void router.push(path)
})
const cloud = useCloudFavoritesPage(services, (path) => {
  void router.push(path)
})
const watchLater = useWatchLaterPage(services, (path) => {
  void router.push(path)
})
const pgcFollow = usePgcFollowPage(services, (path) => {
  void router.push(path)
})
const pgcTimeline = usePgcTimeline(services, (path) => {
  void router.push(path)
})

function loadActivePgcSubView() {
  if (pgcView.value === 'timeline') {
    void pgcTimeline.actions.ensureLoaded()
  } else {
    void pgcFollow.actions.ensureLoaded()
  }
}

function onTabChange(value: string | number) {
  const next = parseTab(value)
  if (next === activeTab.value) return
  activeTab.value = next
  const nextQuery = { ...route.query }
  if (next === 'local') {
    delete nextQuery.tab
  } else {
    nextQuery.tab = next
  }
  if (next !== 'pgc-follow') {
    delete nextQuery.view
  } else if (pgcView.value === 'timeline') {
    nextQuery.view = 'timeline'
  }
  void router.replace({ query: nextQuery })
}

function onSelectPgcView(view: PgcSubView) {
  if (pgcView.value === view) return
  pgcView.value = view
  const nextQuery: LocationQueryRaw = { ...route.query, tab: 'pgc-follow' }
  if (view === 'timeline') {
    nextQuery.view = 'timeline'
  } else {
    delete nextQuery.view
  }
  void router.replace({ query: nextQuery })
  if (activeTab.value === 'pgc-follow') {
    loadActivePgcSubView()
  }
}

watch(
  () => [route.query.tab, route.query.view] as const,
  ([tabQuery, viewQuery]) => {
    if (route.path !== '/favorites') return
    const parsedTab = parseTab(tabQuery)
    const parsedView = parsePgcView(viewQuery)
    const viewChanged = parsedView !== pgcView.value
    pgcView.value = parsedView
    if (parsedTab !== activeTab.value) {
      activeTab.value = parsedTab
      return
    }
    if (viewChanged && activeTab.value === 'pgc-follow') {
      loadActivePgcSubView()
    }
  },
)

watch(
  activeTab,
  (tab) => {
    if (tab === 'cloud') {
      void cloud.actions.loadFolders()
    } else if (tab === 'watch-later') {
      void watchLater.actions.load()
    } else if (tab === 'pgc-follow') {
      loadActivePgcSubView()
    }
  },
  { immediate: true },
)

let firstActivation = true
onActivated(() => {
  if (firstActivation) {
    firstActivation = false
    return
  }
  const parsedTab = parseTab(route.query.tab)
  const parsedView = parsePgcView(route.query.view)
  pgcView.value = parsedView
  if (route.query.tab && parsedTab !== activeTab.value) {
    activeTab.value = parsedTab
    return
  }
  if (activeTab.value === 'cloud') {
    void cloud.actions.loadFolders()
  } else if (activeTab.value === 'watch-later') {
    void watchLater.actions.load()
  } else if (activeTab.value === 'pgc-follow') {
    loadActivePgcSubView()
  }
})

onDeactivated(() => {
  actions.closeCreate()
  actions.closeDelete()
  actions.clearNotice()
  cloud.actions.closeDialogs()
  cloud.actions.clearNotice()
  watchLater.actions.clearNotice()
  pgcFollow.actions.clearNotice()
})
</script>

<template>
  <PageFrame :wide="activeTab !== 'local'">
    <div class="favorites-shell">
      <div class="favorites-tabs-bar">
        <EditorialTabs
          class="favorites-tabs"
          aria-label="收藏来源"
          :model-value="activeTab"
          :items="FAVORITES_TABS"
          @change="onTabChange"
        />
      </div>

      <FavoritesPageView
        v-show="activeTab === 'local'"
        :tree="vm.tree"
        :selected-node="vm.selectedNode"
        :selected-videos="vm.selectedVideos"
        :selected-node-id="vm.selectedNodeId"
        :total-video-count="vm.totalVideoCount"
        :show-local-controls="vm.showLocalControls"
        :local-query="vm.localQuery"
        :local-sort="vm.localSort"
        :dialog-open="vm.dialogOpen"
        :dialog-mode="vm.dialogMode"
        :delete-dialog-open="vm.deleteDialogOpen"
        :folder-name="vm.folderName"
        :pending="vm.pending"
        :message="vm.message"
        :notice="vm.notice"
        @select="actions.selectNode"
        @open-create="actions.openCreate"
        @open-rename="actions.openRename"
        @open-delete="actions.openDelete"
        @close-dialog="actions.closeCreate"
        @close-delete="actions.closeDelete"
        @folder-name-change="actions.setFolderName"
        @submit-folder="actions.submitFolder"
        @confirm-delete="actions.confirmDelete"
        @remove-video="actions.removeVideo(vm.selectedNodeId, $event)"
        @open-video="router.push(`/video/${$event}`)"
        @play-all="actions.playAll"
        @enqueue-all="actions.enqueueAll"
        @export-json="actions.exportJson"
        @import-json="actions.importJson"
        @local-query-change="actions.setLocalQuery"
        @clear-local-query="actions.clearLocalQuery"
        @local-sort-change="actions.setLocalSort"
      />

      <CloudFavoritesView
        v-if="activeTab === 'cloud'"
        :model="cloud.vm.value"
        @go-login="cloud.actions.goLogin"
        @reload-folders="cloud.actions.loadFolders(true)"
        @select-folder="cloud.actions.selectFolder"
        @back-to-list="cloud.actions.backToFolderList"
        @refresh-folder="cloud.actions.refreshFolder"
        @search-change="cloud.actions.setSearchQuery"
        @clear-search="cloud.actions.clearSearch"
        @sort-change="cloud.actions.setSortOrder"
        @load-more="cloud.actions.loadMore"
        @play-all="cloud.actions.playAll"
        @enqueue-all="cloud.actions.enqueueAll"
        @open-video="cloud.actions.openVideo"
        @open-create="cloud.actions.openCreateDialog"
        @open-edit="cloud.actions.openEditDialog"
        @close-folder-dialog="cloud.actions.closeFolderDialog"
        @folder-title-change="cloud.actions.setFolderDialogTitle"
        @folder-intro-change="cloud.actions.setFolderDialogIntro"
        @folder-private-change="cloud.actions.setFolderDialogPrivate"
        @submit-folder-dialog="cloud.actions.submitFolderDialog"
        @open-delete="cloud.actions.openDeleteDialog"
        @close-delete-dialog="cloud.actions.closeDeleteDialog"
        @confirm-delete-folder="cloud.actions.confirmDeleteFolder"
        @open-unsubscribe="cloud.actions.openUnsubscribeDialog"
        @close-unsubscribe-dialog="cloud.actions.closeUnsubscribeDialog"
        @confirm-unsubscribe="cloud.actions.confirmUnsubscribeFolder"
        @open-clean-invalid="cloud.actions.openCleanInvalidDialog"
        @close-clean-invalid-dialog="cloud.actions.closeCleanInvalidDialog"
        @confirm-clean-invalid="cloud.actions.confirmCleanInvalid"
        @open-move-video="cloud.actions.openMoveCopyDialog('move', $event)"
        @open-copy-video="cloud.actions.openMoveCopyDialog('copy', $event)"
        @close-move-copy-dialog="cloud.actions.closeMoveCopyDialog"
        @confirm-move-copy="cloud.actions.confirmMoveCopy"
        @remove-video="cloud.actions.removeVideoFromFolder"
        @open-import="cloud.actions.openImportDialog"
        @close-import="cloud.actions.closeImportDialog"
        @cancel-import="cloud.actions.cancelImport"
        @import-mode-change="cloud.actions.setImportMode"
        @import-folder-name-change="cloud.actions.setImportFolderName"
        @import-parent-change="cloud.actions.setImportParentNodeId"
        @import-target-change="cloud.actions.setImportTargetNodeId"
        @confirm-import="cloud.actions.confirmImport"
      />

      <WatchLaterView
        v-if="activeTab === 'watch-later'"
        :model="watchLater.vm.value"
        :refresh-handler="watchLater.actions.refresh"
        @open-video="watchLater.actions.openVideo"
        @remove="watchLater.actions.remove"
        @play-all="watchLater.actions.playAll"
        @enqueue-all="watchLater.actions.enqueueAll"
        @clear-viewed="watchLater.actions.clearViewed"
        @open-clear-all="watchLater.actions.openClearAllDialog"
        @close-clear-all="watchLater.actions.closeClearAllDialog"
        @confirm-clear-all="watchLater.actions.confirmClearAll"
        @retry="watchLater.actions.retry"
        @go-login="watchLater.actions.goLogin"
      />

      <PgcFollowView
        v-if="activeTab === 'pgc-follow'"
        :model="pgcFollow.vm.value"
        :refresh-handler="pgcFollow.actions.refresh"
        :active-view="pgcView"
        :timeline-model="pgcTimeline.vm.value"
        :timeline-refresh-handler="pgcTimeline.actions.refresh"
        @select-view="onSelectPgcView"
        @select-type="pgcFollow.actions.selectType"
        @select-status="pgcFollow.actions.selectStatus"
        @update-status="pgcFollow.actions.updateFollowStatus"
        @open-season="pgcFollow.actions.openSeason"
        @unfollow="pgcFollow.actions.unfollow"
        @load-more="pgcFollow.actions.loadMore"
        @retry="pgcFollow.actions.retry"
        @go-discover="pgcFollow.actions.goDiscover"
        @go-login="pgcFollow.actions.goLogin"
        @select-timeline-type="pgcTimeline.actions.selectType"
        @select-timeline-date="pgcTimeline.actions.selectDate"
        @open-timeline-episode="pgcTimeline.actions.openEpisode"
        @retry-timeline="pgcTimeline.actions.retry"
      />
    </div>
  </PageFrame>
</template>

<style scoped>
.favorites-shell {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1.25rem;
  align-content: start;
  min-width: 0;
}

.favorites-tabs-bar {
  display: flex;
  align-items: center;
  min-width: 0;
  max-width: 100%;
}

.favorites-tabs {
  max-width: 100%;
}

@media (max-width: 420px) {
  .favorites-tabs-bar :deep(.editorial-tabs.is-pill) {
    gap: 0.15rem;
    width: 100%;
  }

  .favorites-tabs-bar :deep(.editorial-tabs.is-pill .editorial-tab) {
    flex: 1 1 auto;
    min-width: 0;
    min-height: 2.25rem;
    padding: 0 0.4rem;
    font-size: 0.78rem;
  }
}

@media (max-width: 360px) {
  .favorites-tabs-bar :deep(.editorial-tabs.is-pill) {
    gap: 0.1rem;
    padding: 0.15rem 0;
    width: 100%;
  }

  .favorites-tabs-bar :deep(.editorial-tabs.is-pill .editorial-tab) {
    flex: 1 1 auto;
    min-width: 0;
    min-height: 2.25rem;
    padding: 0 0.18rem;
    font-size: 0.72rem;
  }
}
</style>
