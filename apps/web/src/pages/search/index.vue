<script setup lang="ts">
import { onActivated, onMounted } from 'vue'
import { useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import SearchPageView from '@/pages/search/components/SearchPageView.vue'
import { useSearchPage } from '@/pages/search/hooks/useSearchPage'
import { useServices } from '@/services/context'

defineOptions({ name: 'SearchPage' })

const router = useRouter()
const { vm, actions } = useSearchPage(useServices(), (path) => { void router.push(path) })
onMounted(() => { void actions.loadMeta() })
let firstActivation = true
onActivated(() => {
  if (firstActivation) { firstActivation = false; return }
  if (vm.value.status === 'idle') void actions.loadMeta()
})
</script>

<template>
  <PageFrame wide>
    <SearchPageView
      :model="vm"
      :load-more-trigger="actions.setLoadMoreTrigger"
      @query-change="actions.setQuery"
      @clear-query="actions.clearQuery"
      @submit="actions.submitForm"
      @open-video="actions.openVideo"
      @retry="actions.retry"
      @select-keyword="actions.selectKeyword"
      @remove-history="actions.removeHistory"
      @clear-history="actions.clearHistory"
      @focus-input="actions.focusInput"
      @dismiss-suggestions="actions.dismissSuggestions"
      @move-suggestion="actions.moveSuggestion"
    />
  </PageFrame>
</template>
