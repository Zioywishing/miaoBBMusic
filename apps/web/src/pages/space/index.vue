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
const { vm, actions } = useSpacePage(useServices(), toRef(props, 'mid'), (path) => { void router.push(path) })

onMounted(() => { void actions.load() })
</script>
<template>
  <PageFrame wide :ready="vm.profileStatus !== 'loading'">
    <SpacePageView
      :model="vm"
      :load-more-trigger="actions.setLoadMoreTrigger"
      @back="navigateBack(router)"
      @retry-profile="actions.retryProfile"
      @retry-videos="actions.retryVideos"
      @toggle-follow="actions.toggleFollow"
      @order-change="actions.setOrder"
      @keyword-change="actions.setKeyword"
      @search-videos="actions.searchVideos"
      @clear-keyword="actions.clearKeyword"
      @load-more="actions.loadMore"
      @open-video="actions.openVideo"
      @go-login="actions.goLogin"
    />
  </PageFrame>
</template>
