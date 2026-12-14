<script setup lang="ts">
import { onActivated, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import LivePageView from '@/pages/live/components/LivePageView.vue'
import { useLivePage, type LiveHubTab } from '@/pages/live/hooks/useLivePage'
import { useServices } from '@/services/context'
import { useAuthStore } from '@/stores/auth'

defineOptions({ name: 'LivePage' })

function parsePositiveInt(raw: unknown): number {
  const str = typeof raw === 'string' ? raw.trim() : Array.isArray(raw) && typeof raw[0] === 'string' ? raw[0].trim() : ''
  if (!/^\d+$/.test(str)) return 0
  const num = Number.parseInt(str, 10)
  return Number.isSafeInteger(num) && num > 0 ? num : 0
}

const route = useRoute()
const router = useRouter()
const authStore = useAuthStore()
const { vm, actions } = useLivePage(useServices(), (path) => { void router.push(path) })

let lastAppliedQueryKey = ''

function syncAreaRouteQuery(tab: LiveHubTab, parentAreaId: number, subAreaId: number) {
  if (route.path !== '/live') return
  const nextParent = tab === 'popular' && parentAreaId > 0 ? parentAreaId : 0
  const nextSub = nextParent > 0 && subAreaId > 0 ? subAreaId : 0

  const currentParent = parsePositiveInt(route.query.area)
  const hasRawArea = route.query.area !== undefined && route.query.area !== null && route.query.area !== ''
  const currentSub = parsePositiveInt(route.query.subArea)
  const hasRawSub = route.query.subArea !== undefined && route.query.subArea !== null && route.query.subArea !== ''

  const parentUnchanged = currentParent === nextParent && (nextParent > 0 || !hasRawArea)
  const subUnchanged = currentSub === nextSub && (nextSub > 0 || !hasRawSub)
  if (parentUnchanged && subUnchanged) return

  const nextQuery: Record<string, string> = {}
  for (const [key, value] of Object.entries(route.query)) {
    if (key === 'area' || key === 'subArea') continue
    if (typeof value === 'string') nextQuery[key] = value
  }
  if (nextParent > 0) {
    nextQuery.area = String(nextParent)
    if (nextSub > 0) {
      nextQuery.subArea = String(nextSub)
    }
  }
  lastAppliedQueryKey = `${nextParent}:${nextSub}`
  void router.replace({ path: '/live', query: nextQuery })
}

function applyRouteQuery(): boolean {
  if (route.path !== '/live') return false
  const hasRawArea = route.query.area !== undefined && route.query.area !== null && route.query.area !== ''
  const hasRawSub = route.query.subArea !== undefined && route.query.subArea !== null && route.query.subArea !== ''
  const rawParent = parsePositiveInt(route.query.area)
  const rawSub = parsePositiveInt(route.query.subArea)

  if (rawParent <= 0) {
    lastAppliedQueryKey = '0:0'
    if (hasRawArea || hasRawSub) {
      // Strip orphan ?subArea=... or invalid ?area=0
      syncAreaRouteQuery(vm.value.activeTab, 0, 0)
    }
    if (vm.value.activeTab === 'popular' && (vm.value.activeAreaId > 0 || vm.value.activeSubAreaId > 0)) {
      void actions.selectArea(0)
      return true
    }
    return false
  }

  const key = `${rawParent}:${rawSub}`
  if (key === lastAppliedQueryKey) return true
  lastAppliedQueryKey = key
  void actions.applyAreaSelection(rawParent, rawSub).then(() => {
    if (route.path !== '/live') return
    const currentArea = parsePositiveInt(route.query.area)
    const currentSub = parsePositiveInt(route.query.subArea)
    if (
      currentArea === rawParent
      && currentSub === rawSub
      && rawSub > 0
      && vm.value.activeTab === 'popular'
      && vm.value.activeAreaId === rawParent
      && vm.value.activeSubAreaId === 0
    ) {
      syncAreaRouteQuery('popular', rawParent, 0)
    }
  })
  return true
}

function handleSelectTab(tab: LiveHubTab) {
  void actions.selectTab(tab)
  if (tab === 'followed') {
    syncAreaRouteQuery('followed', 0, 0)
  } else {
    syncAreaRouteQuery('popular', vm.value.activeAreaId, vm.value.activeSubAreaId)
  }
}

function handleSelectArea(areaId: number) {
  syncAreaRouteQuery('popular', areaId, 0)
  void actions.selectArea(areaId)
}

function handleSelectSubArea(subAreaId: number) {
  syncAreaRouteQuery('popular', vm.value.activeAreaId, subAreaId)
  void actions.selectSubArea(subAreaId)
}

onMounted(() => {
  if (!applyRouteQuery()) {
    void actions.ensureLoaded()
  }
})

let firstActivation = true
onActivated(() => {
  if (firstActivation) { firstActivation = false; return }
  if (!applyRouteQuery()) {
    void actions.ensureLoaded()
  }
})

watch(
  [() => route.path, () => route.query.area, () => route.query.subArea] as const,
  () => {
    applyRouteQuery()
  },
)

watch(
  [() => vm.value.activeTab, () => vm.value.activeAreaId, () => vm.value.activeSubAreaId] as const,
  ([tab, areaId, subAreaId]) => {
    if (route.path !== '/live') return
    if (tab === 'popular' && areaId > 0 && subAreaId === 0) {
      const routeArea = parsePositiveInt(route.query.area)
      const routeSub = parsePositiveInt(route.query.subArea)
      if (routeArea === areaId && routeSub > 0) {
        syncAreaRouteQuery('popular', areaId, 0)
      }
    }
  },
)

watch(() => authStore.status, () => {
  void actions.ensureLoaded()
})
</script>

<template>
  <PageFrame wide :ready="vm.status !== 'loading' || vm.rooms.length > 0 || vm.requiresLogin">
    <LivePageView
      :model="vm"
      :refresh-handler="actions.refresh"
      :load-more-handler="actions.loadMore"
      @select-tab="handleSelectTab"
      @select-area="handleSelectArea"
      @select-sub-area="handleSelectSubArea"
      @refresh="actions.refresh"
      @load-more="actions.loadMore"
      @retry="actions.retry"
      @open-room="actions.openRoom"
      @open-anchor="actions.openAnchor"
      @go-login="actions.goLogin"
    />
  </PageFrame>
</template>
