<script setup lang="ts">
import { onActivated, onDeactivated, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import { UiSegmented } from '@/components/ui'
import CloudFavoritesView from '@/pages/favorites/components/CloudFavoritesView.vue'
import FavoritesPageView from '@/pages/favorites/components/FavoritesPageView.vue'
import { useCloudFavoritesPage } from '@/pages/favorites/hooks/useCloudFavoritesPage'
import { useFavoritesPage } from '@/pages/favorites/hooks/useFavoritesPage'
import type { FavoritesTab } from '@/pages/favorites/types'
import { useServices } from '@/services/context'

defineOptions({ name: 'FavoritesPage' })

const FAVORITES_TABS = [
  { value: 'local', label: '本地收藏' },
  { value: 'cloud', label: 'B 站收藏夹' },
]

const router = useRouter()
const services = useServices()
const activeTab = ref<FavoritesTab>('local')

const { vm, actions } = useFavoritesPage(services, (path) => {
  void router.push(path)
})
const cloud = useCloudFavoritesPage(services, (path) => {
  void router.push(path)
})

function onTabChange(value: string | number) {
  activeTab.value = value === 'cloud' ? 'cloud' : 'local'
}

watch(activeTab, (tab) => {
  if (tab === 'cloud') {
    void cloud.actions.loadFolders()
  }
})

onActivated(() => {
  if (activeTab.value === 'cloud') {
    void cloud.actions.loadFolders()
  }
})

onDeactivated(() => {
  actions.closeCreate()
  actions.closeDelete()
  actions.clearNotice()
  cloud.actions.clearNotice()
})
</script>

<template>
  <PageFrame :wide="activeTab === 'cloud'">
    <div class="favorites-shell">
      <div class="favorites-tabs-bar">
        <UiSegmented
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
      />

      <CloudFavoritesView
        v-if="activeTab === 'cloud'"
        :model="cloud.vm.value"
        :load-more-trigger="cloud.actions.setLoadMoreTrigger"
        @go-login="cloud.actions.goLogin"
        @reload-folders="cloud.actions.loadFolders(true)"
        @select-folder="cloud.actions.selectFolder"
        @back-to-list="cloud.actions.backToFolderList"
        @refresh-folder="cloud.actions.refreshFolder"
        @load-more="cloud.actions.loadMore"
        @play-all="cloud.actions.playAll"
        @enqueue-all="cloud.actions.enqueueAll"
        @open-video="cloud.actions.openVideo"
        @open-import="cloud.actions.openImportDialog"
        @close-import="cloud.actions.closeImportDialog"
        @cancel-import="cloud.actions.cancelImport"
        @import-mode-change="cloud.actions.setImportMode"
        @import-folder-name-change="cloud.actions.setImportFolderName"
        @import-parent-change="cloud.actions.setImportParentNodeId"
        @import-target-change="cloud.actions.setImportTargetNodeId"
        @confirm-import="cloud.actions.confirmImport"
      />
    </div>
  </PageFrame>
</template>

<style scoped>
.favorites-shell { display: grid; gap: 1.5rem; align-content: start; }
.favorites-tabs-bar { display: flex; align-items: center; }
.favorites-tabs { width: min(100%, 18rem); font-size: .82rem; }
@media (max-width: 600px) {
  .favorites-tabs { width: 100%; }
}
</style>
