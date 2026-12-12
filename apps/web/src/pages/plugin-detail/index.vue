<script setup lang="ts">
import { computed, nextTick, ref, watch, onBeforeUnmount, onMounted } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ArrowLeft } from '@lucide/vue'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import PluginPanel from '@/components/PluginPanel.vue'
import { UiButton, UiIconButton, UiSwitch, UiSettingRow, UiSkeleton, UiInlineMessage } from '@/components/ui'
import { useServices } from '@/services/context'
import { navigateBack, registerBackHandler } from '@/app/navigation/back'
import type { InstalledPlugin } from '@contracts/plugin-methods'
const route = useRoute(), router = useRouter(), services = useServices()
const playback = computed(() => route.meta.pluginMode === 'playback'), id = computed(() => String(route.params.pluginId))
const item = ref<InstalledPlugin>(), html = ref<string>(), message = ref(''), busy = ref(false), loaded = ref(false), page = ref<HTMLElement>()
const activeNodes = ref<string[]>([])
function back() { navigateBack(router, playback.value ? '/player' : '/plugins') }
function escape(event: KeyboardEvent) { if (!event.defaultPrevented) { event.preventDefault(); event.stopPropagation(); back() } }
const removeBack = registerBackHandler(() => { if (!playback.value) return false; back(); return true })
onBeforeUnmount(removeBack)
onMounted(() => page.value?.querySelector('button')?.focus({ preventScroll: true }))
let revision = 0
async function load() {
  const current = ++revision; message.value = ''
  try {
    const result = (await services.plugins.list()).items.find(plugin => plugin.manifest.id === id.value)
    if (current !== revision) return
    item.value = result
    if (result?.enabled) { const panel = await services.plugins.panel(id.value); if (current === revision) html.value = panel.html ?? undefined }
    else html.value = undefined
  } catch { message.value = '暂时无法打开插件，请重试。' }
  finally { if (current === revision) loaded.value = true }
}
async function act(operation: () => Promise<unknown>) { if (busy.value) return; busy.value = true; message.value = ''; try { await operation(); await load() } catch { message.value = '暂时无法完成操作，请重试。' } finally { busy.value = false } }
async function remove() { await act(async () => { await services.plugins.uninstall(id.value); await router.replace('/plugins') }) }
async function toggleNode(nodeId: string) {
  const graph = await services.player.graph(), active = graph.nodes.some(node => node.pluginId === id.value && node.nodeId === nodeId)
  await services.player.setNodes(active ? graph.nodes.filter(node => node.pluginId !== id.value || node.nodeId !== nodeId) : [...graph.nodes, { pluginId: id.value, nodeId, instanceId: crypto.randomUUID(), parameters: {} }], graph.graphRevision)
  activeNodes.value = (await services.player.graph()).nodes.filter(node => node.pluginId === id.value).map(node => node.nodeId)
}
watch([id, playback], async () => {
  loaded.value = false; html.value = undefined
  await load()
  if (playback.value) {
    try { activeNodes.value = (await services.player.graph()).nodes.filter(node => node.pluginId === id.value).map(node => node.nodeId) } catch { message.value = '暂时无法读取播放效果，请重试。' }
    await nextTick(); page.value?.querySelector('button')?.focus({ preventScroll: true })
  }
}, { immediate: true })
</script>
<template>
  <component :is="playback ? 'div' : PageFrame" :ready="loaded">
    <section ref="page" class="plugin-page" :class="{ playback }" @keydown.esc="escape">
      <header><UiIconButton aria-label="返回插件列表" @click="back"><ArrowLeft /></UiIconButton><h1>{{ item?.manifest.name ?? '插件' }}</h1></header>
      <UiInlineMessage v-if="message">{{ message }}</UiInlineMessage>
      <div v-if="!loaded" class="plugin-loading"><UiSkeleton :lines="6" /></div>
      <template v-else-if="item">
        <template v-if="!item.enabled"><p class="intro">此插件已停用。</p><UiButton v-if="playback" :disabled="busy" @click="act(() => services.plugins.setEnabled(id, true))">启用插件</UiButton></template>
        <PluginPanel v-else-if="html" :id="id" :title="item.manifest.name" :html="html" :mode="playback ? 'playback' : 'settings'" @back="back" />
        <section v-else-if="playback"><UiSettingRow v-for="node in item.manifest.nodes.filter(node => !node.internal)" :key="node.id" :label="node.name"><UiSwitch :aria-label="`使用 ${node.name}`" :model-value="activeNodes.includes(node.id)" :disabled="busy" @change="act(() => toggleNode(node.id))" /></UiSettingRow></section>
        <p v-else class="intro">此插件没有额外设置。</p>
        <section v-if="!playback" class="management" aria-label="插件管理">
          <UiSettingRow label="版本"><span class="muted">{{ item.manifest.version }}</span></UiSettingRow>
          <UiSettingRow label="启用插件"><UiSwitch aria-label="启用插件" :model-value="item.enabled" :disabled="busy" @change="value => act(() => services.plugins.setEnabled(id, value))" /></UiSettingRow>
          <UiSettingRow v-if="item.source" label="来源"><span class="muted">{{ item.source.owner }}/{{ item.source.repository }}</span></UiSettingRow>
          <UiButton v-if="item.pendingVersion" :loading="busy" :disabled="busy" @click="act(() => services.plugins.activatePending(id))">更新至 {{ item.pendingVersion }}</UiButton>
          <UiButton v-if="item.source" :loading="busy" :disabled="busy" @click="act(async () => { const { update } = await services.plugins.checkUpdate(id, true); if (update) await services.plugins.downloadUpdate(id) })">检查更新</UiButton>
          <UiButton v-if="item.source" :loading="busy" :disabled="busy" @click="act(() => services.plugins.pinVersion(item!, item!.source!.pinnedVersion ? null : item!.manifest.version))">{{ item.source.pinnedVersion ? '解除版本锁定' : '锁定当前版本' }}</UiButton>
          <div class="uninstall"><UiButton :loading="busy" :disabled="busy" @click="remove">卸载插件</UiButton><p>保留插件数据，重新安装后可继续使用。</p></div>
        </section>
      </template><p v-else class="intro">找不到此插件，请返回插件列表。</p>
    </section>
  </component>
</template>
<style scoped>
.plugin-page{width:min(100%,34rem);margin:clamp(1rem,5vh,3rem) auto 0;padding-bottom:calc(1.5rem + var(--mini-player-offset, 0px))}.plugin-page.playback{width:100%;margin:0;padding:0 0 1.5rem}.plugin-page header{display:flex;align-items:center;gap:.75rem;margin-bottom:1.5rem;min-height:2.75rem}.plugin-page header>.icon-button{margin-left:-.65rem}.playback header{padding-right:2.5rem}h1{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:1.05rem}.intro{color:var(--muted);font-size:.85rem;margin:1.5rem 0}.muted{color:var(--muted);font-size:.8rem;overflow-wrap:anywhere;text-align:right}.management{margin-top:2rem}.management>button{margin:1rem .5rem 0 0;font-size:.8rem}.uninstall{margin-top:2rem}.uninstall button{font-size:.8rem}.uninstall p{margin-top:.75rem;color:var(--muted);font-size:.75rem}.plugin-loading{display:grid;place-items:center;min-height:12rem}
</style>
