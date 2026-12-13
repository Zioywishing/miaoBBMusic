<script setup lang="ts">
import { onMounted, toRef } from 'vue'
import { useRouter } from 'vue-router'
import { navigateBack } from '@/app/navigation/back'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import SpacePageView from '@/pages/space/components/SpacePageView.vue'
import { useSpacePage } from '@/pages/space/hooks/useSpacePage'
import { useServices } from '@/services/context'

defineOptions({ name: 'SpacePage' })

const props = defineProps<{ mid: string }>()
const router = useRouter()
const { vm, actions } = useSpacePage(useServices(), toRef(props, 'mid'), (to) => { void router.push(to) })

onMounted(() => { void actions.load() })
</script>
<template>
  <PageFrame wide :ready="vm.profileStatus !== 'loading'">
    <SpacePageView
      :model="vm"
      :load-more-trigger="actions.setLoadMoreTrigger"
      :refresh-dynamics-handler="actions.refreshDynamics"
      @back="navigateBack(router)"
      @tab-change="actions.setTab"
      @retry-profile="actions.retryProfile"
      @retry-videos="actions.retryVideos"
      @toggle-follow="actions.toggleFollow"
      @unblock-up="actions.unblockUp"
      @order-change="actions.setOrder"
      @keyword-change="actions.setKeyword"
      @search-videos="actions.searchVideos"
      @clear-keyword="actions.clearKeyword"
      @load-more="actions.loadMore"
      @open-video="actions.openVideo"
      @open-dynamic-video="actions.openDynamicVideo"
      @open-dynamic-comments="actions.openDynamicComments"
      @open-user="actions.openUser"
      @retry-collections="actions.retryCollections"
      @load-more-collections="actions.loadMoreCollections"
      @open-collection="actions.openCollection"
      @close-collection="actions.closeCollection"
      @retry-collection-archives="actions.retryCollectionArchives"
      @load-more-collection-archives="actions.loadMoreCollectionArchives"
      @play-all-collection="actions.playAllCollection"
      @enqueue-collection="actions.enqueueCollection"
      @refresh-dynamics="actions.refreshDynamics"
      @retry-dynamics="actions.retryDynamics"
      @load-more-dynamics="actions.loadMoreDynamics"
      @like-dynamic="actions.toggleDynamicLike"
      @go-login="actions.goLogin"
    />
  </PageFrame>
</template>
