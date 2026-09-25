<script setup lang="ts">
import { useRouter } from 'vue-router'
import SearchPageView from '@/pages/search/components/SearchPageView.vue'
import { useSearchPage } from '@/pages/search/hooks/useSearchPage'
import { useServices } from '@/services/context'

const router = useRouter()
const { vm, actions } = useSearchPage(useServices(), (path) => { void router.push(path) })
</script>

<template>
  <SearchPageView :model="vm" :load-more-trigger="actions.setLoadMoreTrigger" @query-change="actions.setQuery" @submit="actions.search" @open-video="actions.openVideo" @retry="actions.retry" />
</template>
