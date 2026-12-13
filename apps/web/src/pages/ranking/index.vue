<script setup lang="ts">
import { onActivated, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import RankingPageView from '@/pages/ranking/components/RankingPageView.vue'
import {
  normalizeRankingBoard,
  parseWeeklyIssueNumber,
  useRankingPage,
} from '@/pages/ranking/hooks/useRankingPage'
import { useServices } from '@/services/context'
import type { RankingBoardId } from '@/types/ranking'

defineOptions({ name: 'RankingPage' })

const route = useRoute()
const router = useRouter()
const initialBoard = normalizeRankingBoard(route.query.board)
const initialIssue = initialBoard === 'weekly' ? parseWeeklyIssueNumber(route.query.issue) : null
const { vm, actions } = useRankingPage(
  useServices(),
  (to) => { void router.push(to) },
  initialBoard,
  initialIssue,
)

function handleSelectBoard(board: RankingBoardId) {
  void actions.selectBoard(board)
  const nextQuery: Record<string, string> = { board }
  if (board === 'weekly' && vm.value.selectedWeeklyNumber) {
    nextQuery.issue = String(vm.value.selectedWeeklyNumber)
  }
  const curBoard = typeof route.query.board === 'string' ? route.query.board : ''
  const curIssue = typeof route.query.issue === 'string' ? route.query.issue : ''
  if (curBoard !== nextQuery.board || curIssue !== (nextQuery.issue ?? '')) {
    void router.replace({ path: '/ranking', query: nextQuery })
  }
}

function handleSelectWeeklyIssue(issueNumber: number) {
  void actions.selectWeeklyIssue(issueNumber)
  const nextIssue = String(issueNumber)
  if (route.query.board !== 'weekly' || route.query.issue !== nextIssue) {
    void router.replace({ path: '/ranking', query: { board: 'weekly', issue: nextIssue } })
  }
}

watch(
  () => [route.query.board, route.query.issue],
  ([rawBoard, rawIssue]) => {
    if (route.path !== '/ranking') return
    const nextBoard = normalizeRankingBoard(rawBoard)
    const nextIssue = nextBoard === 'weekly' ? parseWeeklyIssueNumber(rawIssue) : null
    if (
      nextBoard === 'weekly'
      && nextIssue !== null
      && (vm.value.activeBoard !== 'weekly' || vm.value.selectedWeeklyNumber !== nextIssue)
    ) {
      void actions.selectWeeklyIssue(nextIssue)
      return
    }
    if (nextBoard !== vm.value.activeBoard) {
      void actions.selectBoard(nextBoard)
    }
  },
)

onMounted(() => { void actions.ensureLoaded() })
onActivated(() => {
  const fromQuery = route.query.board ? normalizeRankingBoard(route.query.board) : vm.value.activeBoard
  const issueFromQuery = fromQuery === 'weekly' ? parseWeeklyIssueNumber(route.query.issue) : null
  if (fromQuery === 'weekly' && issueFromQuery !== null && issueFromQuery !== vm.value.selectedWeeklyNumber) {
    void actions.selectWeeklyIssue(issueFromQuery)
    return
  }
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
      @select-weekly-issue="handleSelectWeeklyIssue"
      @refresh="actions.refresh"
      @load-more="actions.loadMore"
      @retry="actions.retry"
      @open-video="actions.openVideo"
      @play-chart="actions.playChart"
    />
  </PageFrame>
</template>
