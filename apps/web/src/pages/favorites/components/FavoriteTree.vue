<script setup lang="ts">
import { ChevronRight, Folder } from '@lucide/vue'
import type { FavoriteNodeView } from '@/pages/favorites/types'

defineOptions({ name: 'FavoriteTree' })
defineProps<{ nodes: FavoriteNodeView[]; selectedNodeId: string; depth?: number }>()
const emit = defineEmits<{ select: [nodeId: string] }>()
</script>

<template>
  <div class="tree">
    <div v-for="node in nodes" :key="node.nodeId">
      <button :aria-label="`选择 ${node.label}`" :class="{ active: node.nodeId === selectedNodeId }" :style="{ '--depth': depth ?? 0 }" @click="emit('select', node.nodeId)"><ChevronRight v-if="node.nodes.length" /><Folder v-else /><span>{{ node.label }}</span><small>{{ node.videoIds.length }}</small></button>
      <FavoriteTree v-if="node.nodes.length" :nodes="node.nodes" :selected-node-id="selectedNodeId" :depth="(depth ?? 0) + 1" @select="emit('select', $event)" />
    </div>
  </div>
</template>

<style scoped>
button { width: 100%; min-height: 42px; display: grid; grid-template-columns: 16px 18px 1fr auto; align-items: center; gap: 7px; padding: 0 10px 0 calc(10px + var(--depth) * 16px); color: #596579; background: transparent; border: 0; border-radius: 10px; text-align: left; } button:hover { background: #f3f8ff; } button.active { color: var(--blue); background: var(--blue-soft); font-weight: 800; } svg { width: 16px; } small { color: var(--faint); }
@media (max-width: 750px) { button { min-height: 10.6667rem; grid-template-columns: 4rem 4.8rem 1fr auto; gap: 1.3333rem; padding: 0 2.1333rem 0 calc(2.1333rem + var(--depth) * 4.2667rem); border-radius: 2.1333rem; font-size: 3.4667rem; } svg { width: 4rem; height: 4rem; } small { font-size: 2.9333rem; } }
</style>
