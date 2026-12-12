<script setup lang="ts">
import { onDeactivated } from 'vue'
import { useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import FavoritesPageView from '@/pages/favorites/components/FavoritesPageView.vue'
import { useFavoritesPage } from '@/pages/favorites/hooks/useFavoritesPage'
import { useServices } from '@/services/context'

defineOptions({ name: 'FavoritesPage' })

const router = useRouter()
const { vm, actions } = useFavoritesPage(useServices(), (path) => {
  void router.push(path)
})
onDeactivated(() => {
  actions.closeCreate()
  actions.closeDelete()
  actions.clearNotice()
})
</script>

<template>
  <PageFrame>
    <FavoritesPageView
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
  </PageFrame>
</template>
