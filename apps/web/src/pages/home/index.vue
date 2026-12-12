<script setup lang="ts">
import { onActivated, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import HomePageView from '@/pages/home/components/HomePageView.vue'
import { useHomePage } from '@/pages/home/hooks/useHomePage'
import { useServices } from '@/services/context'
import type { FeedCategory } from '@/types/feed'

defineOptions({ name: 'HomePage' })

const route = useRoute()
const router = useRouter()
const { vm, actions } = useHomePage(useServices(), (path) => { void router.push(path) })

function syncCategoryFromRoute() {
  if (route.path !== '/home') return
  if (route.query.category) {
    void actions.applyRouteCategory(route.query.category)
  } else {
    void actions.applyRouteCategory(null)
    void actions.ensureLoaded()
  }
}

onMounted(() => {
  if (route.query.category) {
    void actions.applyRouteCategory(route.query.category)
  } else {
    void actions.ensureLoaded()
  }
})

watch(() => route.query.category, () => {
  syncCategoryFromRoute()
})

let firstActivation = true
onActivated(() => {
  if (firstActivation) {
    firstActivation = false
    return
  }
  syncCategoryFromRoute()
})

function onSelectCategory(category: FeedCategory) {
  void actions.selectCategory(category)
  if (route.query.category) {
    const nextQuery = { ...route.query }
    if (category === 'rcmd') {
      delete nextQuery.category
    } else {
      nextQuery.category = category
    }
    void router.replace({ query: nextQuery })
  }
}

function onExitChart() {
  void actions.exitChartView()
  if (route.query.category) {
    const nextQuery = { ...route.query }
    delete nextQuery.category
    void router.replace({ query: nextQuery })
  }
}
</script>
<template>
  <PageFrame wide :ready="vm.status !== 'loading' || vm.videos.length > 0">
    <HomePageView
      :model="vm"
      :refresh-handler="actions.refresh"
      :load-more-handler="actions.loadMore"
      @select-category="onSelectCategory"
      @play-chart="actions.playChart"
      @exit-chart="onExitChart"
      @refresh="actions.refresh"
      @load-more="actions.loadMore"
      @retry="actions.retry"
      @open-video="actions.openVideo"
    />
  </PageFrame>
</template>
