<script setup lang="ts">
import { onActivated, onMounted, watch } from 'vue'
import { useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import LivePageView from '@/pages/live/components/LivePageView.vue'
import { useLivePage } from '@/pages/live/hooks/useLivePage'
import { useServices } from '@/services/context'
import { useAuthStore } from '@/stores/auth'

defineOptions({ name: 'LivePage' })

const router = useRouter()
const authStore = useAuthStore()
const { vm, actions } = useLivePage(useServices(), (path) => { void router.push(path) })

onMounted(() => { void actions.ensureLoaded() })
let firstActivation = true
onActivated(() => {
  if (firstActivation) { firstActivation = false; return }
  void actions.ensureLoaded()
})
watch(() => authStore.status, () => {
  void actions.ensureLoaded()
})
</script>

<template>
  <PageFrame wide :ready="vm.status !== 'loading' || vm.rooms.length > 0 || vm.requiresLogin">
    <LivePageView
      :model="vm"
      :refresh-handler="actions.refresh"
      :load-more-handler="actions.loadMore"
      @select-tab="actions.selectTab"
      @select-area="actions.selectArea"
      @refresh="actions.refresh"
      @load-more="actions.loadMore"
      @retry="actions.retry"
      @open-room="actions.openRoom"
      @open-anchor="actions.openAnchor"
      @go-login="actions.goLogin"
    />
  </PageFrame>
</template>
