<script setup lang="ts">
import { onActivated, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import SearchPageView from '@/pages/search/components/SearchPageView.vue'
import {
  normalizeSearchPubtimeRange,
  normalizeSearchTid,
  useSearchPage,
} from '@/pages/search/hooks/useSearchPage'
import { useServices } from '@/services/context'
import type { SearchPubtimeRange, SearchTab, SearchTid } from '@/types/app'

defineOptions({ name: 'SearchPage' })

function parseSearchTabQuery(raw: unknown): SearchTab | '' {
  if (raw === 'video' || raw === 'bangumi' || raw === 'ft' || raw === 'live' || raw === 'user') return raw
  return ''
}

const route = useRoute()
const router = useRouter()
const { vm, actions } = useSearchPage(useServices(), (path) => { void router.push(path) })

let lastAppliedQueryKey = ''

function syncFilterQuery(patch: { tid?: SearchTid; pubtimeRange?: SearchPubtimeRange }) {
  if (route.path !== '/search') return
  const currentTid = normalizeSearchTid(route.query.tid)
  const hasRawTid = route.query.tid !== undefined && route.query.tid !== null && route.query.tid !== ''
  const currentPubtime = normalizeSearchPubtimeRange(route.query.pubtime)
  const hasRawPubtime = route.query.pubtime !== undefined && route.query.pubtime !== null && route.query.pubtime !== ''
  const nextTid = patch.tid !== undefined ? patch.tid : currentTid
  const nextPubtime = patch.pubtimeRange !== undefined ? patch.pubtimeRange : currentPubtime
  const tidUnchanged = currentTid === nextTid && (nextTid !== 0 || !hasRawTid)
  const pubtimeUnchanged = currentPubtime === nextPubtime && (nextPubtime !== 'all' || !hasRawPubtime)
  if (tidUnchanged && pubtimeUnchanged) return

  const nextQuery: Record<string, string> = {}
  for (const [k, v] of Object.entries(route.query)) {
    if (k === 'tid' || k === 'pubtime') continue
    if (typeof v === 'string') nextQuery[k] = v
  }
  if (nextTid !== 0) {
    nextQuery.tid = String(nextTid)
  }
  if (nextPubtime !== 'all') {
    nextQuery.pubtime = nextPubtime
  }
  const rawQ = typeof nextQuery.q === 'string' ? nextQuery.q.trim() : ''
  const rawTab = parseSearchTabQuery(nextQuery.tab)
  lastAppliedQueryKey = `${rawTab}|${rawQ}|${nextTid}|${nextPubtime}`
  void router.replace({ path: '/search', query: nextQuery })
}

function handleTidChange(tid: SearchTid) {
  const normalized = normalizeSearchTid(tid)
  syncFilterQuery({ tid: normalized })
  void actions.setTid(normalized)
}

function handlePubtimeChange(range: SearchPubtimeRange) {
  const normalized = normalizeSearchPubtimeRange(range)
  syncFilterQuery({ pubtimeRange: normalized })
  void actions.setPubtimeRange(normalized)
}

function handleResetFilters() {
  syncFilterQuery({ tid: 0, pubtimeRange: 'all' })
  void actions.resetFilters()
}

function applyRouteQuery() {
  if (route.path !== '/search') return
  const rawQ = typeof route.query.q === 'string' ? route.query.q.trim() : ''
  const rawTab = parseSearchTabQuery(route.query.tab)
  const hasTidQuery = route.query.tid !== undefined && route.query.tid !== null && route.query.tid !== ''
  const rawTid = normalizeSearchTid(route.query.tid)
  const hasPubtimeQuery =
    route.query.pubtime !== undefined && route.query.pubtime !== null && route.query.pubtime !== ''
  const rawPubtime = normalizeSearchPubtimeRange(route.query.pubtime)
  if (
    !rawQ
    && !rawTab
    && !hasTidQuery
    && !hasPubtimeQuery
    && vm.value.tid === 0
    && vm.value.pubtimeRange === 'all'
  ) {
    return
  }
  const key = `${rawTab}|${rawQ}|${rawTid}|${rawPubtime}`
  if (key === lastAppliedQueryKey) return
  lastAppliedQueryKey = key

  if (rawQ) {
    void actions.setTid(rawTid, { run: false })
    void actions.setPubtimeRange(rawPubtime, { run: false })
    if (rawTab) {
      void actions.setActiveTab(rawTab)
    }
    void actions.selectKeyword(rawQ)
    return
  }
  if (rawTab) {
    void actions.setActiveTab(rawTab)
  }
  const tidChanged = hasTidQuery || vm.value.tid !== rawTid
  const pubtimeChanged = hasPubtimeQuery || vm.value.pubtimeRange !== rawPubtime
  if (tidChanged && pubtimeChanged) {
    void actions.setTid(rawTid, { run: false })
    void actions.setPubtimeRange(rawPubtime)
  } else if (tidChanged) {
    void actions.setTid(rawTid)
  } else if (pubtimeChanged) {
    void actions.setPubtimeRange(rawPubtime)
  }
}

watch(
  [
    () => route.path,
    () => route.query.q,
    () => route.query.tab,
    () => route.query.tid,
    () => route.query.pubtime,
  ] as const,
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
      @pubtime-change="handlePubtimeChange"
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
