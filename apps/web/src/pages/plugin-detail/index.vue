<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ArrowLeft } from '@lucide/vue'
import { navigateBack, registerBackHandler } from '@/app/navigation/back'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import PluginPanel from '@/components/PluginPanel.vue'
import { UiButton, UiIconButton, UiInlineMessage, UiSettingRow, UiSkeleton, UiSwitch } from '@/components/ui'
import { useServices } from '@/services/context'
import type { InstalledPlugin } from '@contracts/plugin-methods'

const route = useRoute()
const router = useRouter()
const services = useServices()
const playback = computed(() => route.meta.pluginMode === 'playback')
const id = computed(() => String(route.params.pluginId))
const item = ref<InstalledPlugin>()
const html = ref<string>()
const message = ref('')
const busy = ref(false)
const loaded = ref(false)
const page = ref<HTMLElement>()
const activeNodes = ref<string[]>([])

function back() {
  navigateBack(router, playback.value ? '/player' : '/plugins')
}

function escape(event: KeyboardEvent) {
  if (!event.defaultPrevented) {
    event.preventDefault()
    event.stopPropagation()
    back()
  }
}

const removeBack = registerBackHandler(() => {
  if (!playback.value) return false
  back()
  return true
})

onBeforeUnmount(removeBack)
onMounted(() => {
  if (playback.value) {
    page.value?.focus({ preventScroll: true })
  }
})

let revision = 0

async function load() {
  const current = ++revision
  message.value = ''
  try {
    const result = (await services.plugins.list()).items.find((plugin) => plugin.manifest.id === id.value)
    if (current !== revision) return
    item.value = result
    if (result?.enabled) {
      const panel = await services.plugins.panel(id.value)
      if (current === revision) html.value = panel.html ?? undefined
    } else {
      html.value = undefined
    }
  } catch {
    message.value = '暂时无法打开插件，请重试。'
  } finally {
    if (current === revision) loaded.value = true
  }
}

async function act(operation: () => Promise<unknown>) {
  if (busy.value) return
  busy.value = true
  message.value = ''
  try {
    await operation()
    await load()
  } catch {
    message.value = '暂时无法完成操作，请重试。'
  } finally {
    busy.value = false
  }
}

async function remove() {
  await act(async () => {
    await services.plugins.uninstall(id.value)
    await router.replace('/plugins')
  })
}

async function toggleNode(nodeId: string) {
  const graph = await services.player.graph()
  const active = graph.nodes.some((node) => node.pluginId === id.value && node.nodeId === nodeId)
  await services.player.setNodes(
    active
      ? graph.nodes.filter((node) => node.pluginId !== id.value || node.nodeId !== nodeId)
      : [...graph.nodes, { pluginId: id.value, nodeId, instanceId: crypto.randomUUID(), parameters: {} }],
    graph.graphRevision,
  )
  activeNodes.value = (await services.player.graph()).nodes
    .filter((node) => node.pluginId === id.value)
    .map((node) => node.nodeId)
}

watch(
  [id, playback],
  async () => {
    loaded.value = false
    html.value = undefined
    await load()
    if (playback.value) {
      try {
        activeNodes.value = (await services.player.graph()).nodes
          .filter((node) => node.pluginId === id.value)
          .map((node) => node.nodeId)
      } catch {
        message.value = '暂时无法读取播放效果，请重试。'
      }
      await nextTick()
      page.value?.focus({ preventScroll: true })
    }
  },
  { immediate: true },
)
</script>

<template>
  <component :is="playback ? 'div' : PageFrame" :ready="loaded">
    <section ref="page" class="plugin-page" :class="{ playback }" tabindex="-1" @keydown.esc="escape">
      <header class="detail-header">
        <UiIconButton class="icon-button" aria-label="返回插件列表" @click="back">
          <ArrowLeft />
        </UiIconButton>
        <h1>{{ item?.manifest.name ?? '插件' }}</h1>
      </header>

      <UiInlineMessage v-if="message" class="status-msg">{{ message }}</UiInlineMessage>

      <div v-if="!loaded" class="surface-card plugin-loading">
        <UiSkeleton :lines="6" />
      </div>

      <template v-else-if="item">
        <div v-if="!item.enabled" class="surface-card state-card">
          <p class="intro">此插件已停用。</p>
          <UiButton
            v-if="playback"
            class="primary"
            :disabled="busy"
            @click="act(() => services.plugins.setEnabled(id, true))"
          >
            启用插件
          </UiButton>
        </div>

        <PluginPanel
          v-else-if="html"
          :id="id"
          :title="item.manifest.name"
          :html="html"
          :mode="playback ? 'playback' : 'settings'"
          @back="back"
        />

        <section v-else-if="playback" class="surface-card node-card">
          <UiSettingRow
            v-for="node in item.manifest.nodes.filter((node) => !node.internal)"
            :key="node.id"
            :label="node.name"
          >
            <UiSwitch
              :aria-label="`使用 ${node.name}`"
              :model-value="activeNodes.includes(node.id)"
              :disabled="busy"
              @change="act(() => toggleNode(node.id))"
            />
          </UiSettingRow>
        </section>

        <div v-else class="surface-card state-card">
          <p class="intro">此插件没有额外设置。</p>
        </div>

        <section v-if="!playback" class="management" aria-label="插件管理">
          <h2 class="group-title">插件管理</h2>
          <div class="surface-card management-card">
            <UiSettingRow label="版本">
              <span class="muted">{{ item.manifest.version }}</span>
            </UiSettingRow>
            <UiSettingRow label="启用插件">
              <UiSwitch
                aria-label="启用插件"
                :model-value="item.enabled"
                :disabled="busy"
                @change="(value) => act(() => services.plugins.setEnabled(id, value))"
              />
            </UiSettingRow>
            <UiSettingRow v-if="item.source" label="来源">
              <span class="muted">{{ item.source.owner }}/{{ item.source.repository }}</span>
            </UiSettingRow>
          </div>

          <div v-if="item.pendingVersion || item.source" class="action-bar">
            <UiButton
              v-if="item.pendingVersion"
              class="primary action-pill"
              :loading="busy"
              :disabled="busy"
              @click="act(() => services.plugins.activatePending(id))"
            >
              更新至 {{ item.pendingVersion }}
            </UiButton>
            <UiButton
              v-if="item.source"
              class="action-pill"
              :loading="busy"
              :disabled="busy"
              @click="act(async () => { const { update } = await services.plugins.checkUpdate(id, true); if (update) await services.plugins.downloadUpdate(id) })"
            >
              检查更新
            </UiButton>
            <UiButton
              v-if="item.source"
              class="action-pill"
              :loading="busy"
              :disabled="busy"
              @click="act(() => services.plugins.pinVersion(item!, item!.source!.pinnedVersion ? null : item!.manifest.version))"
            >
              {{ item.source.pinnedVersion ? '解除版本锁定' : '锁定当前版本' }}
            </UiButton>
          </div>

          <div class="surface-card uninstall">
            <div class="uninstall-row">
              <span class="uninstall-info">
                <span class="uninstall-title">卸载插件</span>
                <small>保留插件数据，重新安装后可继续使用。</small>
              </span>
              <UiButton class="danger action-pill" :loading="busy" :disabled="busy" @click="remove">
                卸载插件
              </UiButton>
            </div>
          </div>
        </section>
      </template>

      <div v-else class="surface-card state-card">
        <p class="intro">找不到此插件，请返回插件列表。</p>
      </div>
    </section>
  </component>
</template>

<style scoped>
.plugin-page {
  width: min(100%, 40rem);
  margin: 0.75rem auto 1.5rem;
  display: grid;
  gap: 1.25rem;
  padding-bottom: calc(1.5rem + var(--mini-player-offset, 0px));
}

.plugin-page:focus {
  outline: none;
}

.plugin-page.playback {
  width: 100%;
  margin: 0;
  padding: 0 0 1.5rem;
}

.detail-header {
  display: flex;
  align-items: center;
  gap: 0.65rem;
  min-height: 2.75rem;
}

.detail-header > .icon-button {
  margin-left: -0.4rem;
}

.playback .detail-header {
  padding-right: 2.5rem;
}

h1 {
  margin: 0;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--text-title, 1.25rem);
  font-weight: 600;
  letter-spacing: -0.015em;
  color: var(--ink);
}

.playback h1 {
  font-size: var(--text-section, 0.9375rem);
}

.status-msg {
  padding: 0.65rem 1rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
}

.surface-card {
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  overflow: hidden;
}

.plugin-loading {
  padding: 1.25rem 1rem;
}

.state-card {
  display: grid;
  justify-items: start;
  gap: 0.75rem;
  padding: 1.25rem 1.15rem;
}

.intro {
  margin: 0;
  color: var(--muted);
  font-size: var(--text-body, 0.875rem);
}

.muted {
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
  text-align: right;
}

.management {
  display: grid;
  gap: 0.85rem;
  margin-top: 0.25rem;
}

.group-title {
  margin: 0;
  padding: 0 0.35rem;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: var(--muted);
}

.action-bar {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.action-pill {
  font-size: var(--text-meta, 0.8125rem);
  padding: 0.4rem 0.95rem;
}

.uninstall-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem 1rem;
  padding: 0.9rem 1rem;
}

.uninstall-info {
  display: grid;
  gap: 0.2rem;
  min-width: 0;
}

.uninstall-title {
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  color: var(--ink);
}

.uninstall-info small {
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  line-height: 1.45;
}

@media (max-width: 600px) {
  .plugin-page:not(.playback) {
    margin-top: 0.25rem;
  }
  .action-pill {
    min-height: 2.65rem;
  }
}
</style>
