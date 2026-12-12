<script setup lang="ts">
import { watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import { UiSkeleton } from '@/components/ui'
import { usePlayerStore } from '@/stores/player'
const router = useRouter(), route = useRoute(), player = usePlayerStore()
watch(() => player.session, session => {
  if (!session) return
  const base = `/video/${encodeURIComponent(session.videoId)}`
  void router.replace({ path: route.params.pluginId ? `${base}/plugins/${encodeURIComponent(String(route.params.pluginId))}` : base, query: { play: '1' } })
}, { immediate: true })
</script>
<template><PageFrame><UiSkeleton v-if="player.session" cover /><section v-else class="empty-state"><h1>还没有正在播放的视频</h1><button @click="router.replace('/search')">去搜索</button></section></PageFrame></template>
