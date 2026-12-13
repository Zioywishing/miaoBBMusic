<script setup lang="ts">
import { onActivated, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import SearchPageView from '@/pages/search/components/SearchPageView.vue'
import { normalizeSearchTid, useSearchPage } from '@/pages/search/hooks/useSearchPage'
import { useServices } from '@/services/context'
import type { SearchTab, SearchTid } from '@/types/app'

defineOptions({ name: 'SearchPage' })

function parseSearchTabQuery(raw: unknown): SearchTab | '' {
  if (raw === 'video' || raw === 'bangumi' || raw === 'ft' || raw === 'live' || raw === 'user') return raw
  return ''
}

const route = useRoute()
const router = useRouter()
const { vm, actions } = useSearchPage(useServices(), (path) => { void router.push(path) })

let lastAppliedQueryKey = ''

function syncTidQuery(tid: SearchTid) {
  if (route.path !== '/search') return
  const currentTid = normalizeSearchTid(route.query.tid)
  const hasRawTid = route.query.tid !== undefined && route.query.tid !== null && route.query.tid !== ''
  if (currentTid === tid && (tid !== 0 || !hasRawTid)) return
  const nextQuery: Record<string, string> = {}
  for (const [k, v] of Object.entries(route.query)) {
    if (k === 'tid') continue
    if (typeof v === 'string') nextQuery[k] = v
  }
  if (tid !== 0) {
    nextQuery.tid = String(tid)
  }
  const rawQ = typeof nextQuery.q === 'string' ? nextQuery.q.trim() : ''
  const rawTab = parseSearchTabQuery(nextQuery.tab)
  lastAppliedQueryKey = `${rawTab}|${rawQ}|${tid}`
  void router.replace({ path: '/search', query: nextQuery })
}

function handleTidChange(tid: SearchTid) {
  const normalized = normalizeSearchTid(tid)
  syncTidQuery(normalized)
  void actions.setTid(normalized)
}

function handleResetFilters() {
  syncTidQuery(0)
  void actions.resetFilters()
}

function applyRouteQuery() {
  if (route.path !== '/search') return
  const rawQ = typeof route.query.q === 'string' ? route.query.q.trim() : ''
  const rawTab = parseSearchTabQuery(route.query.tab)
  const hasTidQuery = route.query.tid !== undefined && route.query.tid !== null && route.query.tid !== ''
  const rawTid = normalizeSearchTid(route.query.tid)
  if (!rawQ && !rawTab && !hasTidQuery && vm.value.tid === 0) return
  const key = `${rawTab}|${rawQ}|${rawTid}`
  if (key === lastAppliedQueryKey) return
  lastAppliedQueryKey = key

  if (rawQ) {
    void actions.setTid(rawTid, { run: false })
    if (rawTab) {
      void actions.setActiveTab(rawTab)
    }
    void actions.selectKeyword(rawQ)
    return
  }
  if (rawTab) {
    void actions.setActiveTab(rawTab)
  }
  if (hasTidQuery || vm.value.tid !== rawTid) {
    void actions.setTid(rawTid)
  }
}

watch(
  () => [route.path, route.query.q, route.query.tab, route.query.tid],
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
  if (
    vm.value.status === 'idle'
    && vm.value.bangumiStatus === 'idle'
    && vm.value.ftStatus === 'idle'
    && vm.value.liveStatus === 'idle'
    && vm.value.userStatus === 'idle'
  ) {
    void actions.loadMeta()
  }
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
      @tid-change="handleTidChange"
      @reset-filters="handleResetFilters"
      @open-video="actions.openVideo"
      @open-pgc="actions.openPgc"
      @open-live-room="actions.openLiveRoom"
      @open-quick-jump="actions.openQuickJump"
      @open-live-jump="actions.openLiveQuickJump"
      @resolve-short-link="actions.resolveShortLink"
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
