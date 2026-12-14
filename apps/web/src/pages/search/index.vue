<script setup lang="ts">
import { onActivated, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import SearchPageView from '@/pages/search/components/SearchPageView.vue'
import {
  normalizeSearchPubtimeRange,
  normalizeSearchTid,
  normalizeSearchUserOrder,
  normalizeSearchUserType,
  useSearchPage,
} from '@/pages/search/hooks/useSearchPage'
import { useServices } from '@/services/context'
import type {
  SearchPubtimeRange,
  SearchTab,
  SearchTid,
  SearchUserOrder,
  SearchUserType,
} from '@/types/app'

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
  tab?: SearchTab | ''
  tid?: SearchTid
  pubtimeRange?: SearchPubtimeRange
  userOrder?: SearchUserOrder
  userType?: SearchUserType
}) {
  if (route.path !== '/search') return
  const currentRawQ = typeof route.query.q === 'string' ? route.query.q.trim() : ''
  const hasRawQ = route.query.q !== undefined && route.query.q !== null && route.query.q !== ''
  const fallbackQ = vm.value.query.trim()
  const nextQ =
    patch.q !== undefined
      ? (patch.q ? patch.q.trim() : '')
      : (currentRawQ || fallbackQ)

  const currentRawTab = parseSearchTabQuery(route.query.tab)
  const hasRawTab = route.query.tab !== undefined && route.query.tab !== null && route.query.tab !== ''
  const nextTab: SearchTab | '' =
    patch.tab !== undefined
      ? (patch.tab === 'video' ? '' : patch.tab)
      : currentRawTab

  const currentTid = normalizeSearchTid(route.query.tid)
  const hasRawTid = route.query.tid !== undefined && route.query.tid !== null && route.query.tid !== ''
  const currentPubtime = normalizeSearchPubtimeRange(route.query.pubtime)
  const hasRawPubtime = route.query.pubtime !== undefined && route.query.pubtime !== null && route.query.pubtime !== ''
  const currentUserOrder = normalizeSearchUserOrder(route.query.uorder)
  const hasRawUserOrder = route.query.uorder !== undefined && route.query.uorder !== null && route.query.uorder !== ''
  const currentUserType = normalizeSearchUserType(route.query.utype)
  const hasRawUserType = route.query.utype !== undefined && route.query.utype !== null && route.query.utype !== ''

  const nextTid = patch.tid !== undefined ? patch.tid : currentTid
  // Never write orphan ?pubtime / ?uorder / ?utype without a non-empty q (S24-UX1-01)
  const requestedPubtime = patch.pubtimeRange !== undefined ? patch.pubtimeRange : currentPubtime
  const nextPubtime: SearchPubtimeRange = nextQ ? requestedPubtime : 'all'
  const requestedUserOrder = patch.userOrder !== undefined ? patch.userOrder : currentUserOrder
  const nextUserOrder: SearchUserOrder = nextQ ? requestedUserOrder : 'default'
  const requestedUserType = patch.userType !== undefined ? patch.userType : currentUserType
  const nextUserType: SearchUserType = nextQ ? requestedUserType : 0

  const qUnchanged = currentRawQ === nextQ && (nextQ !== '' || !hasRawQ)
  const tabUnchanged = currentRawTab === nextTab && (nextTab !== '' || !hasRawTab)
  const tidUnchanged = currentTid === nextTid && (nextTid !== 0 || !hasRawTid)
  const pubtimeUnchanged = currentPubtime === nextPubtime && (nextPubtime !== 'all' || !hasRawPubtime)
  const userOrderUnchanged = currentUserOrder === nextUserOrder && (nextUserOrder !== 'default' || !hasRawUserOrder)
  const userTypeUnchanged = currentUserType === nextUserType && (nextUserType !== 0 || !hasRawUserType)
  if (qUnchanged && tabUnchanged && tidUnchanged && pubtimeUnchanged && userOrderUnchanged && userTypeUnchanged) return

  const nextQuery: Record<string, string> = {}
  for (const [k, v] of Object.entries(route.query)) {
    if (k === 'q' || k === 'tab' || k === 'tid' || k === 'pubtime' || k === 'uorder' || k === 'utype') continue
    if (typeof v === 'string') nextQuery[k] = v
  }
  if (nextTab) {
    nextQuery.tab = nextTab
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
  if (nextUserOrder !== 'default') {
    nextQuery.uorder = nextUserOrder
  }
  if (nextUserType !== 0) {
    nextQuery.utype = String(nextUserType)
  }
  const rawTab = parseSearchTabQuery(nextQuery.tab)
  lastAppliedQueryKey = `${rawTab}|${nextQ}|${nextTid}|${nextPubtime}|${nextUserOrder}|${nextUserType}`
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
    syncFilterQuery({
      q: activeQ,
      tab: vm.value.activeTab,
      tid: vm.value.tid,
      pubtimeRange: vm.value.pubtimeRange,
      userOrder: vm.value.userOrder,
      userType: vm.value.userType,
    })
  }
}

function handleSelectKeyword(keyword: string) {
  const trimmed = keyword.trim()
  void actions.selectKeyword(trimmed)
  if (trimmed) {
    syncFilterQuery({
      q: trimmed,
      tab: vm.value.activeTab,
      tid: vm.value.tid,
      pubtimeRange: vm.value.pubtimeRange,
      userOrder: vm.value.userOrder,
      userType: vm.value.userType,
    })
  }
}

function handleClearQuery() {
  actions.clearQuery()
  void actions.resetFilters()
  void actions.resetUserFilters({ run: false })
  void actions.setActiveTab('video', { run: false })
  if (route.path === '/search') {
    lastAppliedQueryKey = '||0|all|default|0'
    if (Object.keys(route.query).length > 0) {
      void router.replace({ path: '/search', query: {} })
    }
  }
}

function handleTabChange(tab: SearchTab) {
  syncFilterQuery({ tab })
  void actions.setActiveTab(tab)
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

function handleUserOrderChange(order: SearchUserOrder) {
  const normalized = normalizeSearchUserOrder(order)
  syncFilterQuery({ tab: 'user', userOrder: normalized })
  void actions.setUserOrder(normalized)
}

function handleUserTypeChange(userType: SearchUserType) {
  const normalized = normalizeSearchUserType(userType)
  syncFilterQuery({ tab: 'user', userType: normalized })
  void actions.setUserType(normalized)
}

function handleResetUserFilters() {
  syncFilterQuery({ tab: 'user', userOrder: 'default', userType: 0 })
  void actions.resetUserFilters()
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
  const hasUserOrderQuery =
    route.query.uorder !== undefined && route.query.uorder !== null && route.query.uorder !== ''
  const rawUserOrder = normalizeSearchUserOrder(route.query.uorder)
  const hasUserTypeQuery =
    route.query.utype !== undefined && route.query.utype !== null && route.query.utype !== ''
  const rawUserType = normalizeSearchUserType(route.query.utype)

  if (!rawQ) {
    // Blank search route must never carry over or accept orphan ?pubtime / ?uorder / ?utype filters
    if (vm.value.pubtimeRange !== 'all') {
      void actions.setPubtimeRange('all', { run: false })
    }
    if (vm.value.userOrder !== 'default') {
      void actions.setUserOrder('default', { run: false })
    }
    if (vm.value.userType !== 0) {
      void actions.setUserType(0, { run: false })
    }
    const hadOrphanFilters = hasPubtimeQuery || hasUserOrderQuery || hasUserTypeQuery
    if (hadOrphanFilters) {
      syncFilterQuery({ q: '', tid: rawTid, pubtimeRange: 'all', userOrder: 'default', userType: 0 })
    }
    const blankKey = `${rawTab}||${rawTid}|all|default|0`
    if (!rawTab && !hasTidQuery && vm.value.tid === 0) {
      lastAppliedQueryKey = blankKey
      return
    }
    if (!hadOrphanFilters && blankKey === lastAppliedQueryKey) return
    lastAppliedQueryKey = blankKey
    if (rawTab) {
      void actions.setActiveTab(rawTab, { run: false })
    }
    if (hasTidQuery || vm.value.tid !== rawTid) {
      void actions.setTid(rawTid, { run: false })
    }
    return
  }

  const key = `${rawTab}|${rawQ}|${rawTid}|${rawPubtime}|${rawUserOrder}|${rawUserType}`
  if (key === lastAppliedQueryKey) return
  lastAppliedQueryKey = key

  void actions.setTid(rawTid, { run: false })
  void actions.setPubtimeRange(rawPubtime, { run: false })
  void actions.setUserOrder(rawUserOrder, { run: false })
  void actions.setUserType(rawUserType, { run: false })
  void actions.setActiveTab(rawTab || 'video', { run: false })
  void actions.selectKeyword(rawQ)
}

watch(
  [
    () => route.path,
    () => route.query.q,
    () => route.query.tab,
    () => route.query.tid,
    () => route.query.pubtime,
    () => route.query.uorder,
    () => route.query.utype,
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
      @tab-change="handleTabChange"
      @order-change="actions.setOrder"
      @duration-change="actions.setDuration"
      @pubtime-change="handlePubtimeChange"
      @tid-change="handleTidChange"
      @reset-filters="handleResetFilters"
      @user-order-change="handleUserOrderChange"
      @user-type-change="handleUserTypeChange"
      @reset-user-filters="handleResetUserFilters"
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
