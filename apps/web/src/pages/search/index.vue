<script setup lang="ts">
import { onActivated, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import SearchPageView from '@/pages/search/components/SearchPageView.vue'
import { useSearchPage } from '@/pages/search/hooks/useSearchPage'
import { useServices } from '@/services/context'

defineOptions({ name: 'SearchPage' })

const route = useRoute()
const router = useRouter()
const { vm, actions } = useSearchPage(useServices(), (path) => { void router.push(path) })

let lastAppliedQueryKey = ''

function applyRouteQuery() {
  if (route.path !== '/search') return
  const rawQ = typeof route.query.q === 'string' ? route.query.q.trim() : ''
  const rawTab = route.query.tab === 'user' ? 'user' : route.query.tab === 'video' ? 'video' : ''
  if (!rawQ && !rawTab) return
  const key = `${rawTab}|${rawQ}`
  if (key === lastAppliedQueryKey) return
  lastAppliedQueryKey = key

  if (rawTab) {
    void actions.setActiveTab(rawTab)
  }
  if (rawQ) {
    void actions.selectKeyword(rawQ)
  }
}

watch(
  () => [route.path, route.query.q, route.query.tab],
  () => { applyRouteQuery() },
)

onMounted(() => {
  void actions.loadMeta()
  applyRouteQuery()
})

let firstActivation = true
onActivated(() => {
  if (firstActivation) { firstActivation = false; return }
  applyRouteQuery()
  if (vm.value.status === 'idle' && vm.value.userStatus === 'idle') void actions.loadMeta()
})
</script>

<template>
  <PageFrame wide>
    <SearchPageView
      :model="vm"
      :load-more-handler="actions.loadMore"
      @query-change="actions.setQuery"
      @clear-query="actions.clearQuery"
      @submit="actions.submitForm"
      @tab-change="actions.setActiveTab"
      @order-change="actions.setOrder"
      @duration-change="actions.setDuration"
      @reset-filters="actions.resetFilters"
      @open-video="actions.openVideo"
      @open-quick-jump="actions.openQuickJump"
      @open-space="actions.openSpace"
      @toggle-follow-user="actions.toggleFollowUser"
      @go-login="actions.goLogin"
      @retry="actions.retry"
      @load-more="actions.loadMore"
      @select-keyword="actions.selectKeyword"
      @remove-history="actions.removeHistory"
      @clear-history="actions.clearHistory"
      @focus-input="actions.focusInput"
      @dismiss-suggestions="actions.dismissSuggestions"
      @move-suggestion="actions.moveSuggestion"
    />
  </PageFrame>
</template>
