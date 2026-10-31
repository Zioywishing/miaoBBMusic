<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useServices } from '@/services/context'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import PluginPanel from '@/components/PluginPanel.vue'
import type { InstalledPlugin } from '@contracts/plugin-methods'

const services = useServices()
const items = ref<InstalledPlugin[]>([])
const busy = ref(false), loaded = ref(false), message = ref('')
const selected = ref<InstalledPlugin>()
const panel = ref<string>()
const repository = ref('')
const updates = ref<Record<string, string>>({})
async function subscribe() {
  const match = repository.value.trim().match(/^(?:https:\/\/github\.com\/)?([\w.-]+)\/([\w.-]+)\/?$/)
  if (!match) { message.value = '请输入 owner/repository 或 GitHub 仓库地址。'; return }
  await act(() => services.plugins.addRepository(match[1]!, match[2]!))
}
async function check(item: InstalledPlugin) {
  const { update } = await services.plugins.checkUpdate(item.manifest.id, true)
  if (update) updates.value[item.manifest.id] = update.version
  else message.value = '当前没有可用更新。'
}
async function load() {
  items.value = (await services.plugins.list()).items; loaded.value = true
  for (const item of items.value.filter(item => item.source && !item.pendingVersion)) {
    void services.plugins.checkUpdate(item.manifest.id).then(({ update }) => { if (update) updates.value[item.manifest.id] = update.version; else delete updates.value[item.manifest.id] }).catch(error => { message.value = `检查 ${item.manifest.name} 更新失败：${error instanceof Error ? error.message : '网络错误'}` })
  }
}
async function act(operation: () => Promise<unknown>) {
  busy.value = true; message.value = ''
  try { await operation(); await load() }
  catch (error) { message.value = error instanceof Error ? error.message : '插件操作失败，请重试。' }
  finally { busy.value = false }
}
async function open(item: InstalledPlugin) {
  selected.value = item; panel.value = undefined
  try { panel.value = (await services.plugins.panel(item.manifest.id)).html ?? undefined }
  catch (error) { message.value = error instanceof Error ? error.message : '无法打开插件面板' }
}
onMounted(() => void act(load))
</script>

<template>
  <PageFrame :ready="loaded || !!message">
    <section class="plugins-page" aria-label="插件管理">
      <header><h1>插件</h1><button :disabled="busy" @click="act(() => services.plugins.importLocal())">导入插件</button></header>
      <form class="repository" @submit.prevent="subscribe"><input v-model="repository" aria-label="GitHub 插件仓库" placeholder="owner/repository" /><button :disabled="busy">订阅仓库</button></form>
      <p v-if="message" role="status">{{ message }}</p>
      <p v-if="loaded && !items.length" class="muted">还没有安装插件。导入本地插件包即可添加。</p>
      <article v-for="item in items" :key="item.manifest.id" class="plugin-row">
        <button class="plugin-info" @click="open(item)"><strong>{{ item.manifest.name }}</strong><span>{{ item.manifest.description }}</span><small>{{ item.manifest.version }}</small></button>
        <label><span>启用</span><input type="checkbox" role="switch" :aria-label="`启用 ${item.manifest.name}`" :disabled="busy" :checked="item.enabled" @change="act(() => services.plugins.setEnabled(item.manifest.id, ($event.target as HTMLInputElement).checked))" /></label>
        <button v-if="item.pendingVersion" :disabled="busy" @click="act(() => services.plugins.activatePending(item.manifest.id))">应用 {{ item.pendingVersion }}</button>
        <button v-else-if="updates[item.manifest.id]" :disabled="busy" @click="act(() => services.plugins.downloadUpdate(item.manifest.id))">下载 {{ updates[item.manifest.id] }}</button>
        <button v-else-if="item.source" :disabled="busy" @click="act(() => check(item))">检查更新</button>
      </article>
      <section v-if="selected" class="plugin-detail" aria-label="插件详情">
        <header><h2>{{ selected.manifest.name }}</h2><button @click="selected = undefined">关闭</button></header>
        <PluginPanel v-if="panel" :id="selected.manifest.id" :title="selected.manifest.name" :html="panel" />
        <p v-else class="muted">此插件没有独立面板。</p>
        <p v-if="selected.source">仓库：{{ selected.source.owner }}/{{ selected.source.repository }} · {{ selected.source.pinnedVersion ? `已锁定 ${selected.source.pinnedVersion}` : '跟随稳定版本' }}</p>
        <button v-if="selected.source" :disabled="busy" @click="act(async () => { selected = await services.plugins.pinVersion(selected!, selected!.source!.pinnedVersion ? null : selected!.manifest.version) })">{{ selected.source.pinnedVersion ? '解除版本锁定' : '锁定当前版本' }}</button>
        <button :disabled="busy" @click="act(async () => { await services.plugins.uninstall(selected!.manifest.id); selected = undefined })">卸载插件并保留数据</button>
      </section>
    </section>
  </PageFrame>
</template>

<style scoped>
.plugins-page { max-width: 46rem; margin: 2rem auto; }
.repository { display: flex; gap: 1rem; margin-bottom: 1.5rem; } .repository input { flex: 1; min-width: 0; }
header { display: flex; align-items: center; justify-content: space-between; gap: 1rem; margin-bottom: 1.5rem; }
h1, h2 { font-size: 1.1rem; }
.muted, small, .plugin-info span { color: var(--muted); }
.plugin-row { display: flex; align-items: center; gap: 1rem; border-bottom: 1px solid var(--line); padding: 1rem 0; }
.plugin-info { flex: 1; display: grid; gap: .5rem; text-align: left; background: transparent; border: 0; padding: 0; }
label { display: flex; gap: .6rem; align-items: center; font-size: .85rem; }
.plugin-detail { margin-top: 2rem; } iframe { width: 100%; min-height: 20rem; border: 0; }
</style>
