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

function syncFilterQuery(patch: {
  q?: string | null
  tid?: SearchTid
  pubtimeRange?: SearchPubtimeRange
}) {
  if (route.path !== '/search') return
  const currentRawQ = typeof route.query.q === 'string' ? route.query.q.trim() : ''
  const hasRawQ = route.query.q !== undefined && route.query.q !== null && route.query.q !== ''
  const fallbackQ = vm.value.query.trim()
  const nextQ =
    patch.q !== undefined
      ? (patch.q ? patch.q.trim() : '')
      : (currentRawQ || fallbackQ)

  const currentTid = normalizeSearchTid(route.query.tid)
  const hasRawTid = route.query.tid !== undefined && route.query.tid !== null && route.query.tid !== ''
  const currentPubtime = normalizeSearchPubtimeRange(route.query.pubtime)
  const hasRawPubtime = route.query.pubtime !== undefined && route.query.pubtime !== null && route.query.pubtime !== ''
  const nextTid = patch.tid !== undefined ? patch.tid : currentTid
  // Never write an orphan ?pubtime=... without a non-empty q
  const requestedPubtime = patch.pubtimeRange !== undefined ? patch.pubtimeRange : currentPubtime
  const nextPubtime: SearchPubtimeRange = nextQ ? requestedPubtime : 'all'

  const qUnchanged = currentRawQ === nextQ && (nextQ !== '' || !hasRawQ)
  const tidUnchanged = currentTid === nextTid && (nextTid !== 0 || !hasRawTid)
  const pubtimeUnchanged = currentPubtime === nextPubtime && (nextPubtime !== 'all' || !hasRawPubtime)
  if (qUnchanged && tidUnchanged && pubtimeUnchanged) return

  const nextQuery: Record<string, string> = {}
  for (const [k, v] of Object.entries(route.query)) {
    if (k === 'q' || k === 'tid' || k === 'pubtime') continue
    if (typeof v === 'string') nextQuery[k] = v
  }
  if (nextQ) {
    nextQuery.q = nextQ
  }
  if (nextTid !== 0) {
    nextQuery.tid = String(nextTid)
  }
  if (nextPubtime !== 'all') {
    nextQuery.pubtime = nextPubtime
  }
  const rawTab = parseSearchTabQuery(nextQuery.tab)
  lastAppliedQueryKey = `${rawTab}|${nextQ}|${nextTid}|${nextPubtime}`
  void router.replace({ path: '/search', query: nextQuery })
}

function handleSubmit() {
  const isDirectJump = Boolean(
    vm.value.quickJump?.isUrl
    || vm.value.liveQuickJump?.isUrl
    || vm.value.shortLink,
  )
  void actions.submitForm()
  if (isDirectJump) return
  const activeQ = vm.value.query.trim()
  if (activeQ) {
    syncFilterQuery({ q: activeQ, tid: vm.value.tid, pubtimeRange: vm.value.pubtimeRange })
  }
}

function handleSelectKeyword(keyword: string) {
  const trimmed = keyword.trim()
  void actions.selectKeyword(trimmed)
  if (trimmed) {
    syncFilterQuery({ q: trimmed, tid: vm.value.tid, pubtimeRange: vm.value.pubtimeRange })
  }
}

function handleClearQuery() {
  actions.clearQuery()
  void actions.setPubtimeRange('all', { run: false })
  syncFilterQuery({ q: '', pubtimeRange: 'all' })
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

  if (!rawQ) {
    // Blank search route must never carry over or accept an orphan ?pubtime=... filter
    if (vm.value.pubtimeRange !== 'all') {
      void actions.setPubtimeRange('all', { run: false })
    }
    if (hasPubtimeQuery) {
      syncFilterQuery({ q: '', tid: rawTid, pubtimeRange: 'all' })
    }
    const blankKey = `${rawTab}||${rawTid}|all`
    if (!rawTab && !hasTidQuery && vm.value.tid === 0) {
      lastAppliedQueryKey = blankKey
      return
    }
    if (blankKey === lastAppliedQueryKey) return
    lastAppliedQueryKey = blankKey
    if (rawTab) {
      void actions.setActiveTab(rawTab)
    }
    if (hasTidQuery || vm.value.tid !== rawTid) {
      void actions.setTid(rawTid)
    }
    return
  }

  const key = `${rawTab}|${rawQ}|${rawTid}|${rawPubtime}`
  if (key === lastAppliedQueryKey) return
  lastAppliedQueryKey = key

  void actions.setTid(rawTid, { run: false })
  void actions.setPubtimeRange(rawPubtime, { run: false })
  if (rawTab) {
    void actions.setActiveTab(rawTab)
  }
  void actions.selectKeyword(rawQ)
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
      @clear-query="handleClearQuery"
      @submit="handleSubmit"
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
      @select-keyword="handleSelectKeyword"
      @remove-history="actions.removeHistory"
      @clear-history="actions.clearHistory"
      @focus-input="actions.focusInput"
      @dismiss-suggestions="actions.dismissSuggestions"
      @move-suggestion="actions.moveSuggestion"
    />
  </PageFrame>
</template>
