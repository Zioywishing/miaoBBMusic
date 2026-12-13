<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { ChevronRight, ArrowUp, ArrowDown } from '@lucide/vue'
import { UiAccordion, UiIconButton, UiSkeleton, UiInlineMessage } from '@/components/ui'
import { useServices } from '@/services/context'
import type { InstalledPlugin } from '@contracts/plugin-methods'
import type { ProcessingNodeSelection } from '@contracts/player'
const props = defineProps<{ nodes: ProcessingNodeSelection[]; applyNodes: (nodes: ProcessingNodeSelection[]) => Promise<void>; entryPath?: string }>()
const items = ref<InstalledPlugin[]>([]), message = ref(''), busy = ref(false), loaded = ref(false)
const services = useServices()
const activeChainLabel = computed(() => {
  if (!props.nodes.length) return ''
  const seen = new Set<string>()
  const names: string[] = []
  for (const node of props.nodes) {
    const key = node.pluginId
    if (seen.has(key)) continue
    seen.add(key)
    const found = items.value.find((item) => item.manifest.id === key)
    names.push(found?.manifest.name ?? key)
  }
  return names.join(' → ')
})
onMounted(async () => { try { items.value = (await services.plugins.list()).items } catch { message.value = '暂时无法读取插件，请重新打开。' } finally { loaded.value = true } })
async function move(index: number, delta: number) {
  if (busy.value) return
  const next = [...props.nodes], target = index + delta
  if (target < 0 || target >= next.length) return
  ;[next[index], next[target]] = [next[target]!, next[index]!]
  busy.value = true; message.value = ''
  try { await props.applyNodes(next); const current = await services.player.graph(); if (current.nodes.some((node, index) => node.instanceId !== next[index]?.instanceId)) message.value = '已按插件的处理顺序要求排列。' }
  catch (error) { message.value = error instanceof Error ? error.message : '暂时无法调整顺序，请重试。' }
  finally { busy.value = false }
}
</script>
<template>
  <section aria-label="播放器插件列表">
    <div v-if="!loaded" class="loading"><UiSkeleton :lines="6" /></div>
    <p v-else-if="!items.length && !message" class="empty-list">还没有安装插件。</p>
    <RouterLink v-for="item in items" :key="item.manifest.id" :to="`${entryPath ?? '/player'}/plugins/${encodeURIComponent(item.manifest.id)}`" class="plugin-link"><span>{{ item.manifest.name }}</span><small>{{ !item.enabled ? '已停用' : nodes.some(node => node.pluginId === item.manifest.id) ? '使用中' : '' }}</small><ChevronRight /></RouterLink>
    <UiAccordion v-if="nodes.length > 1" class="order-list" label="调整顺序"><div v-for="(node, index) in nodes" :key="node.instanceId" class="order-row"><span>{{ items.find(item => item.manifest.id === node.pluginId)?.manifest.name ?? '播放效果' }}</span><UiIconButton :disabled="busy || index === 0" aria-label="上移插件" @click="move(index, -1)"><ArrowUp /></UiIconButton><UiIconButton :disabled="busy || index === nodes.length - 1" aria-label="下移插件" @click="move(index, 1)"><ArrowDown /></UiIconButton></div></UiAccordion>
    <p v-if="activeChainLabel" class="plugin-chain-footer" data-testid="plugin-chain-footer">当前处理链：{{ activeChainLabel }}</p><RouterLink class="manage" to="/plugins">管理插件</RouterLink><UiInlineMessage v-if="message">{{ message }}</UiInlineMessage>
  </section>
</template>
<style scoped>
.plugin-link{display:flex;align-items:center;gap:.75rem;min-height:4.5rem;border-bottom:1px solid var(--line);text-decoration:none;font-size:.9rem}.plugin-link>span,.order-row>span{flex:1}.plugin-link small{color:var(--muted);font-size:.75rem}.plugin-link svg{width:1rem;color:var(--muted)}.manage{display:inline-block;margin-top:1.5rem;color:var(--muted);font-size:.8rem}.empty-list{padding:2rem 0;color:var(--muted);font-size:.85rem}.order-list{margin-top:1.5rem;font-size:.8rem}.order-row{display:flex;align-items:center;gap:.5rem;min-height:3.5rem}.plugin-chain-footer{margin:1rem 0 0;padding-top:.75rem;border-top:1px solid var(--line);font-size:.74rem;line-height:1.5;color:var(--muted)}.loading{display:grid;place-items:center;min-height:8rem}
</style>
