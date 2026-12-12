<script setup lang="ts">
import { onActivated, onMounted } from 'vue'
import { useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import HistoryPageView from '@/pages/history/components/HistoryPageView.vue'
import { useHistoryPage } from '@/pages/history/hooks/useHistoryPage'
import { useServices } from '@/services/context'

defineOptions({ name: 'HistoryPage' })

const router = useRouter()
const { vm, actions } = useHistoryPage(useServices(), (path) => { void router.push(path) })
onMounted(() => { void actions.load() })
let firstActivation = true
onActivated(() => {
  if (firstActivation) { firstActivation = false; return }
  void actions.load()
})
</script>
<template>
  <PageFrame :ready="vm.loaded || !!vm.errorMessage">
    <HistoryPageView
      :model="vm"
      @keyword-change="actions.setKeyword"
      @clear-keyword="actions.clearKeyword"
      @open-video="actions.openVideo"
      @remove="actions.remove"
      @open-clear="actions.openClearDialog"
      @close-clear="actions.closeClearDialog"
      @confirm-clear="actions.confirmClear"
      @retry="actions.load"
    />
  </PageFrame>
</template>
