<script setup lang="ts">
import { onActivated, onDeactivated, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import { EditorialTabs } from '@/components/ui'
import CloudHistoryView from '@/pages/history/components/CloudHistoryView.vue'
import HistoryPageView from '@/pages/history/components/HistoryPageView.vue'
import { useCloudHistoryPage } from '@/pages/history/hooks/useCloudHistoryPage'
import { useHistoryPage } from '@/pages/history/hooks/useHistoryPage'
import type { HistoryTab } from '@/pages/history/types'
import { useServices } from '@/services/context'

defineOptions({ name: 'HistoryPage' })

const HISTORY_TABS = [
  { value: 'local', label: '本地记录' },
  { value: 'cloud', label: 'B 站云端历史' },
]

function parseTab(raw: unknown): HistoryTab {
  return raw === 'cloud' ? 'cloud' : 'local'
}

const route = useRoute()
const router = useRouter()
const services = useServices()
const activeTab = ref<HistoryTab>(parseTab(route.query.tab))

const { vm, actions } = useHistoryPage(services, (path) => {
  void router.push(path)
})
const cloud = useCloudHistoryPage(services, (path) => {
  void router.push(path)
})

function onTabChange(value: string | number) {
  const next = parseTab(value)
  if (next === activeTab.value) return
  activeTab.value = next
  const nextQuery = { ...route.query }
  if (next === 'local') {
    delete nextQuery.tab
  } else {
    nextQuery.tab = next
  }
  void router.replace({ query: nextQuery })
}

watch(
  () => route.query.tab,
  (tabQuery) => {
    if (route.path !== '/history') return
    const parsed = parseTab(tabQuery)
    if (parsed !== activeTab.value) {
      activeTab.value = parsed
    }
  },
)

watch(
  activeTab,
  (tab) => {
    if (tab === 'cloud') {
      void cloud.actions.load()
    }
  },
  { immediate: true },
)

onMounted(() => {
  void actions.load()
})

let firstActivation = true
onActivated(() => {
  if (firstActivation) {
    firstActivation = false
    return
  }
  const parsed = parseTab(route.query.tab)
  if (route.query.tab && parsed !== activeTab.value) {
    activeTab.value = parsed
    return
  }
  if (activeTab.value === 'cloud') {
    void cloud.actions.load()
  } else {
    void actions.load()
  }
})

onDeactivated(() => {
  cloud.actions.deactivate()
})
</script>

<template>
  <PageFrame
    :wide="activeTab === 'cloud'"
    :ready="activeTab === 'cloud' ? true : (vm.loaded || !!vm.errorMessage)"
  >
    <div class="history-shell">
      <div class="history-tabs-bar">
        <EditorialTabs
          class="history-tabs"
          aria-label="历史来源"
          :model-value="activeTab"
          :items="HISTORY_TABS"
          @change="onTabChange"
        />
      </div>

      <HistoryPageView
        v-show="activeTab === 'local'"
        :model="vm"
        @keyword-change="actions.setKeyword"
        @clear-keyword="actions.clearKeyword"
        @open-video="actions.openVideo"
        @remove="actions.remove"
        @open-clear="actions.openClearDialog"
        @close-clear="actions.closeClearDialog"
        @confirm-clear="actions.confirmClear"
        @retry="actions.load"
      />

      <CloudHistoryView
        v-if="activeTab === 'cloud'"
        :model="cloud.vm.value"
        :refresh-handler="cloud.actions.refresh"
        :load-more-handler="cloud.actions.loadMore"
        @open-item="cloud.actions.openItem"
        @remove="cloud.actions.remove"
        @retry="cloud.actions.retry"
        @go-login="cloud.actions.goLogin"
        @filter-type-change="cloud.actions.setFilterType"
        @search-query-change="cloud.actions.setSearchQuery"
        @submit-search="cloud.actions.submitSearch"
        @clear-search="cloud.actions.clearSearch"
        @toggle-shadow="cloud.actions.toggleShadow"
        @open-clear="cloud.actions.openClearDialog"
        @close-clear="cloud.actions.closeClearDialog"
        @confirm-clear="cloud.actions.confirmClear"
      />
    </div>
  </PageFrame>
</template>

<style scoped>
.history-shell {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1.25rem;
  align-content: start;
  min-width: 0;
}

.history-tabs-bar {
  display: flex;
  align-items: center;
  min-width: 0;
}

.history-tabs {
  max-width: 100%;
}
</style>
