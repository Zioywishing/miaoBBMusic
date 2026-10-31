<script setup lang="ts">
import { computed, ref, nextTick } from 'vue'
import type { InstalledPlugin, PluginPort } from '@contracts/plugin-methods'
import type { ProcessingNodeSelection, ProcessingGraphEdge } from '@contracts/native-player'
const props = defineProps<{ nodes: ProcessingNodeSelection[]; edges?: ProcessingGraphEdge[] | null; revision: number; plugins: InstalledPlugin[]; apply: (nodes: ProcessingNodeSelection[], edges: ProcessingGraphEdge[], revision: number) => Promise<void> }>()
const draft = ref<ProcessingNodeSelection[]>(JSON.parse(JSON.stringify(props.nodes)) as ProcessingNodeSelection[])
const connections = ref<ProcessingGraphEdge[]>(props.edges ? JSON.parse(JSON.stringify(props.edges)) as ProcessingGraphEdge[] : [])
const busy = ref(false), message = ref(''), selected = ref('')
let initialRevision = props.revision
function ports(node: ProcessingNodeSelection, direction: 'inputs' | 'outputs'): PluginPort[] {
  if (node.pluginId === '$host') return direction === 'inputs' ? [0, 1].map(index => ({ id: `输入 ${index + 1}`, kind: node.nodeId === 'compose' ? 'video' : 'audio' })) : [{ id: '输出', kind: node.nodeId === 'compose' ? 'video' : 'audio' }]
  return props.plugins.find(plugin => plugin.manifest.id === node.pluginId)?.manifest.nodes.find(value => value.id === node.nodeId)?.ports?.[direction] ?? [{ id: direction === 'inputs' ? '输入' : '输出', kind: 'audio' }]
}
function name(node: ProcessingNodeSelection) { return props.plugins.find(plugin => plugin.manifest.id === node.pluginId)?.manifest.name ?? (node.nodeId === 'compose' ? '视频合成' : '音频混合') }
const outputs = computed(() => [
  { label: '源音频', node: '$source', port: 0, kind: 'audio' }, { label: '源视频', node: '$source', port: 1, kind: 'video' },
  ...draft.value.flatMap((node, index) => ports(node, 'outputs').map((port, portIndex) => ({ label: `${index + 1}. ${name(node)} · ${port.id}`, node: node.instanceId!, port: portIndex, kind: port.kind }))),
])
function target(node: string, port: number) { const edge = connections.value.find(edge => edge.to.node === node && edge.to.port === port); return edge ? JSON.stringify([edge.from.node, edge.from.port]) : '' }
function connect(node: string, port: number, value: string) {
  connections.value = connections.value.filter(edge => edge.to.node !== node || edge.to.port !== port)
  if (value) { const [source, output] = JSON.parse(value) as [string, number]; connections.value.push({ from: { node: source, port: output }, to: { node, port } }) }
}
function add() {
  if (!selected.value) return
  const [pluginId, nodeId] = JSON.parse(selected.value) as [string, string]
  draft.value.push({ pluginId, nodeId, instanceId: crypto.randomUUID(), parameters: pluginId === '$host' ? { 0: .5, 1: .5 } : {} })
}
function remove(id: string) { draft.value = draft.value.filter(node => node.instanceId !== id); connections.value = connections.value.filter(edge => edge.from.node !== id && edge.to.node !== id) }
if (!props.edges) {
  const current = { audio: { node: '$source', port: 0 }, video: { node: '$source', port: 1 }, metadata: undefined as { node: string; port: number } | undefined }
  for (const node of draft.value) {
    for (const [index, port] of ports(node, 'inputs').entries()) { const source = current[port.kind]; if (source) connections.value.push({ from: { ...source }, to: { node: node.instanceId!, port: index } }) }
    for (const kind of ['audio', 'video', 'metadata'] as const) { const index = ports(node, 'outputs').findIndex(port => port.kind === kind); if (index >= 0) current[kind] = { node: node.instanceId!, port: index } }
  }
  connections.value.push({ from: current.audio, to: { node: '$audioOutput', port: 0 } }, { from: current.video, to: { node: '$videoOutput', port: 0 } })
}
async function commit() { busy.value = true; message.value = ''; try { await props.apply(draft.value, connections.value, initialRevision); await nextTick(); initialRevision = props.revision; message.value = '处理图已提交。' } catch (error) { message.value = error instanceof Error ? error.message : '处理图无法应用' } finally { busy.value = false } }
</script>
<template>
  <section aria-label="处理图连接">
    <div class="add"><select v-model="selected" aria-label="添加处理图节点"><option value="">选择节点</option><optgroup v-for="plugin in plugins.filter(plugin => plugin.enabled)" :key="plugin.manifest.id" :label="plugin.manifest.name"><option v-for="node in plugin.manifest.nodes" :key="node.id" :value="JSON.stringify([plugin.manifest.id, node.id])">{{ node.name }}</option></optgroup><option :value="JSON.stringify(['$host', 'mix'])">音频混合</option><option :value="JSON.stringify(['$host', 'compose'])">视频合成</option></select><button :disabled="busy || !selected" @click="add">添加实例</button></div>
    <article v-for="(node, index) in draft" :key="node.instanceId"><div class="title"><strong>{{ index + 1 }}. {{ name(node) }}</strong><button :disabled="busy" @click="remove(node.instanceId!)">移除</button></div><label v-for="(port, input) in ports(node, 'inputs')" :key="port.id"><span>{{ port.id }}</span><select :aria-label="`实例 ${index + 1} ${port.id} 的来源`" :value="target(node.instanceId!, input)" @change="connect(node.instanceId!, input, ($event.target as HTMLSelectElement).value)"><option value="">选择来源</option><option v-for="output in outputs.filter(output => output.kind === port.kind && output.node !== node.instanceId)" :key="`${output.node}:${output.port}`" :value="JSON.stringify([output.node, output.port])">{{ output.label }}</option></select></label><label v-for="(_, key) in node.parameters" :key="key"><span>参数 {{ key }}</span><input v-model.number="node.parameters![key]" type="number" step="0.01" :aria-label="`实例 ${index + 1} 参数 ${key}`" /></label></article>
    <label v-for="sink in [{ node: '$audioOutput', kind: 'audio', label: '最终音频' }, { node: '$videoOutput', kind: 'video', label: '最终视频' }]" :key="sink.node"><span>{{ sink.label }}</span><select :aria-label="sink.label" :value="target(sink.node, 0)" @change="connect(sink.node, 0, ($event.target as HTMLSelectElement).value)"><option value="">选择来源</option><option v-for="output in outputs.filter(output => output.kind === sink.kind)" :key="`${output.node}:${output.port}`" :value="JSON.stringify([output.node, output.port])">{{ output.label }}</option></select></label>
    <button :disabled="busy" @click="commit">{{ busy ? '应用中…' : '应用处理图' }}</button><p v-if="message" role="status">{{ message }}</p>
  </section>
</template>
<style scoped>article { border-block: 1px solid var(--line); padding: 1rem 0; margin: 1rem 0; }.title,.add,label { display: flex; align-items: center; gap: .75rem; }label { margin: .75rem 0; }label span,.title strong { flex: 1; }select,input { min-width: 0; max-width: 70%; padding: .5rem; font-size: .8rem; }button { font-size: .8rem; }p { color: var(--muted); font-size: .8rem; }</style>
