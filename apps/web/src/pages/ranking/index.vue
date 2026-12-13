<script setup lang="ts">
import { onActivated, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import RankingPageView from '@/pages/ranking/components/RankingPageView.vue'
import { normalizeRankingBoard, useRankingPage } from '@/pages/ranking/hooks/useRankingPage'
import { useServices } from '@/services/context'
import type { RankingBoardId } from '@/types/ranking'

defineOptions({ name: 'RankingPage' })

const route = useRoute()
const router = useRouter()
const initialBoard = normalizeRankingBoard(route.query.board)
const { vm, actions } = useRankingPage(
  useServices(),
  (to) => { void router.push(to) },
  initialBoard,
)

function handleSelectBoard(board: RankingBoardId) {
  void actions.selectBoard(board)
  if (route.query.board !== board) {
    void router.replace({ path: '/ranking', query: { board } })
  }
}

watch(
  () => route.query.board,
  (raw) => {
    if (route.path !== '/ranking') return
    const next = normalizeRankingBoard(raw)
    if (next !== vm.value.activeBoard) {
      void actions.selectBoard(next)
    }
  },
)

onMounted(() => { void actions.ensureLoaded() })
onActivated(() => {
  const fromQuery = route.query.board ? normalizeRankingBoard(route.query.board) : vm.value.activeBoard
  void actions.ensureLoaded(fromQuery)
})
</script>

<template>
  <PageFrame wide :ready="vm.status !== 'loading' || vm.items.length > 0">
    <RankingPageView
      :model="vm"
      :refresh-handler="actions.refresh"
      :load-more-handler="actions.loadMore"
      @select-board="handleSelectBoard"
      @refresh="actions.refresh"
      @load-more="actions.loadMore"
      @retry="actions.retry"
      @open-video="actions.openVideo"
      @play-chart="actions.playChart"
    />
  </PageFrame>
</template>
