<script setup lang="ts">
import { onActivated, onMounted, watch } from 'vue'
import { useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import FollowingPageView from '@/pages/following/components/FollowingPageView.vue'
import { useFollowingPage } from '@/pages/following/hooks/useFollowingPage'
import { useServices } from '@/services/context'
import { useAuthStore } from '@/stores/auth'

defineOptions({ name: 'FollowingPage' })

const router = useRouter()
const authStore = useAuthStore()
const { vm, actions } = useFollowingPage(useServices(), (to) => { void router.push(to) })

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
  <PageFrame wide :ready="vm.status !== 'loading' || vm.videos.length > 0 || vm.dynamics.length > 0 || !vm.loggedIn">
    <FollowingPageView
      :model="vm"
      :refresh-handler="actions.refresh"
      :load-more-handler="actions.loadMore"
      @select-up="actions.selectUp"
      @select-feed-type="actions.selectFeedType"
      @refresh="actions.refresh"
      @load-more="actions.loadMore"
      @retry="actions.retry"
      @open-video="actions.openVideo"
      @open-dynamic-video="actions.openDynamicVideo"
      @open-comments="actions.openComments"
      @open-user="actions.openUser"
      @open-live-room="actions.openLiveRoom"
      @like-dynamic="actions.toggleLike"
      @go-login="actions.goLogin"
    />
  </PageFrame>
</template>
