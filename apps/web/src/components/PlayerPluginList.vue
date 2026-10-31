<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useServices } from '@/services/context'
import type { InstalledPlugin } from '@contracts/plugin-methods'
import type { ProcessingNodeSelection, ProcessingGraphEdge } from '@contracts/native-player'
import PluginPanel from '@/components/PluginPanel.vue'
import ProcessingGraphEditor from '@/components/ProcessingGraphEditor.vue'
const props = defineProps<{ nodes: ProcessingNodeSelection[]; edges?: ProcessingGraphEdge[] | null; revision: number; applyGraph: (nodes: ProcessingNodeSelection[], edges: ProcessingGraphEdge[], revision?: number) => Promise<void>; applyNodes: (nodes: ProcessingNodeSelection[]) => Promise<void> }>()
const services = useServices()
const items = ref<InstalledPlugin[]>([]), busy = ref(false), message = ref('')
const selected = ref<InstalledPlugin>(), html = ref<string>()
let panelRevision = 0
const editingGraph = ref(false)
onMounted(() => { void services.plugins.list().then(result => { items.value = result.items }).catch(error => { message.value = error.message }) })
async function toggle(item: InstalledPlugin, nodeId: string) {
  if (props.edges) { message.value = '请在处理图中调整实例和连接。'; return }
  busy.value = true; message.value = ''
  try {
    if (!item.enabled) { await services.plugins.setEnabled(item.manifest.id, true); item.enabled = true }
    const exists = props.nodes.some(node => node.pluginId === item.manifest.id && node.nodeId === nodeId)
    await props.applyNodes(exists ? props.nodes.filter(node => node.pluginId !== item.manifest.id || node.nodeId !== nodeId) : [...props.nodes, { pluginId: item.manifest.id, nodeId, instanceId: crypto.randomUUID(), parameters: {} }])
  } catch (error) { message.value = error instanceof Error ? error.message : '无法更改处理链' }
  finally { busy.value = false }
}
async function duplicate(node: ProcessingNodeSelection) {
  if (props.edges) { message.value = '请在处理图中调整实例和连接。'; return }
  busy.value = true
  try { await props.applyNodes([...props.nodes, { ...node, instanceId: crypto.randomUUID(), parameters: { ...node.parameters } }]) }
  catch (error) { message.value = error instanceof Error ? error.message : '无法添加实例' } finally { busy.value = false }
}
async function remove(index: number) {
  if (props.edges) { message.value = '请在处理图中调整实例和连接。'; return }
  busy.value = true
  try { await props.applyNodes(props.nodes.filter((_, i) => i !== index)) }
  catch (error) { message.value = error instanceof Error ? error.message : '无法删除实例' } finally { busy.value = false }
}
async function open(item: InstalledPlugin) {
  const revision = ++panelRevision; selected.value = item; html.value = undefined
  try { const result = await services.plugins.panel(item.manifest.id); if (revision === panelRevision) html.value = result.html ?? undefined }
  catch (error) { message.value = error instanceof Error ? error.message : '无法读取插件面板' }
}
async function reorder(index: number, delta: number) {
  if (props.edges) { message.value = '请在处理图中调整实例和连接。'; return }
  const next = [...props.nodes], target = index + delta
  if (target < 0 || target >= next.length) return
  const value = next[index]!; next[index] = next[target]!; next[target] = value
  busy.value = true
  try { await props.applyNodes(next) } catch (error) { message.value = error instanceof Error ? error.message : '无法调整顺序' } finally { busy.value = false }
}
</script>
<template>
  <section aria-label="播放器插件列表">
    <template v-if="selected">
      <button class="back" @click="selected = undefined; panelRevision++">返回插件列表</button>
      <h3>{{ selected.manifest.name }}</h3>
      <PluginPanel v-if="html" :id="selected.manifest.id" :title="selected.manifest.name" :html="html" />
      <p v-else>此插件没有独立面板。</p>
    </template>
    <template v-else>
      <button @click="editingGraph = !editingGraph">{{ editingGraph ? '关闭连接编辑' : '编辑处理图' }}</button>
      <ProcessingGraphEditor v-if="editingGraph" :nodes="nodes" :edges="edges" :revision="revision" :plugins="items" :apply="applyGraph" />
      <p v-if="!items.length">还没有安装插件。<RouterLink to="/plugins">管理插件</RouterLink></p>
      <article v-for="item in items" :key="item.manifest.id">
        <button class="name" @click="open(item)">{{ item.manifest.name }}</button>
        <p>{{ item.manifest.description }}</p>
        <label v-for="node in item.manifest.nodes" :key="node.id"><span>{{ node.name }}</span><input type="checkbox" role="switch" :aria-label="`启用 ${node.name}`" :disabled="busy" :checked="nodes.some(value => value.pluginId === item.manifest.id && value.nodeId === node.id)" @change="toggle(item, node.id)" /></label>
      </article>
      <section v-if="nodes.length" aria-label="处理链顺序"><h3>处理顺序</h3><div v-for="(node, index) in nodes" :key="`${node.pluginId}:${node.nodeId}:${index}`" class="order"><span>{{ index + 1 }}. {{ items.find(item => item.manifest.id === node.pluginId)?.manifest.name ?? node.pluginId }}</span><button :disabled="busy" @click="duplicate(node)" aria-label="添加同一插件实例">＋</button><button :disabled="busy" @click="remove(index)" aria-label="移除插件实例">移除</button><button :disabled="busy || index === 0" @click="reorder(index, -1)" aria-label="上移插件">↑</button><button :disabled="busy || index === nodes.length - 1" @click="reorder(index, 1)" aria-label="下移插件">↓</button></div></section>
    </template>
    <p v-if="message" role="status">{{ message }}</p>
  </section>
</template>
<style scoped>
article { padding: 1rem 0; border-bottom: 1px solid var(--line); } p { color: var(--muted); font-size: .8rem; margin: .75rem 0; }
.name { font-size: .95rem; background: transparent; padding: 0; border: 0; } label, .order { display: flex; align-items: center; gap: .75rem; margin-top: 1rem; } label span, .order span { flex: 1; } h3 { margin: 1.25rem 0 .75rem; font-size: .9rem; } .back { font-size: .8rem; }
</style>
