<script setup lang="ts">
import { onMounted } from 'vue'
import { useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import HomePageView from '@/pages/home/components/HomePageView.vue'
import { useHomePage } from '@/pages/home/hooks/useHomePage'
import { useServices } from '@/services/context'

defineOptions({ name: 'HomePage' })

const router = useRouter()
const { vm, actions } = useHomePage(useServices(), (path) => { void router.push(path) })
onMounted(() => { void actions.ensureLoaded() })
</script>
<template>
  <PageFrame wide :ready="vm.status !== 'loading' || vm.videos.length > 0">
    <HomePageView
      :model="vm"
      :refresh-handler="actions.refresh"
      :load-more-handler="actions.loadMore"
      @select-category="actions.selectCategory"
      @refresh="actions.refresh"
      @load-more="actions.loadMore"
      @retry="actions.retry"
      @open-video="actions.openVideo"
    />
  </PageFrame>
</template>
