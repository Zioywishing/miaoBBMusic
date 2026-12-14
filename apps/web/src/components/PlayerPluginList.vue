<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ArrowDown, ArrowUp, ChevronRight } from '@lucide/vue'
import { UiAccordion, UiIconButton, UiInlineMessage, UiSkeleton } from '@/components/ui'
import { useServices } from '@/services/context'
import { humanizeAppError } from '@/utils/errorMessage'
import type { InstalledPlugin } from '@contracts/plugin-methods'
import type { ProcessingNodeSelection } from '@contracts/player'

const props = defineProps<{
  nodes: ProcessingNodeSelection[]
  applyNodes: (nodes: ProcessingNodeSelection[]) => Promise<void>
  entryPath?: string
}>()

const services = useServices()

const items = ref<InstalledPlugin[]>([])
const message = ref('')
const busy = ref(false)
const loaded = ref(false)
const bypassBusy = ref(false)
const bypassStatus = ref('')
const bypassError = ref(false)
const bypassedSnapshot = ref<ProcessingNodeSelection[]>([])
let statusTimer: ReturnType<typeof setTimeout> | undefined

function clearStatusTimer() {
  if (statusTimer !== undefined) {
    clearTimeout(statusTimer)
    statusTimer = undefined
  }
}

function showBypassStatus(text: string, isError = false) {
  clearStatusTimer()
  bypassStatus.value = text
  bypassError.value = isError
  if (!isError && text) {
    statusTimer = setTimeout(() => {
      bypassStatus.value = ''
      statusTimer = undefined
    }, 3_000)
  }
}

function cloneNodeSelections(list: readonly ProcessingNodeSelection[]): ProcessingNodeSelection[] {
  return list.map((node) => ({
    ...node,
    ...(node.parameters ? { parameters: { ...node.parameters } } : {}),
    ...(node.configuration ? { configuration: { ...node.configuration } } : {}),
  }))
}

const showBypassSection = computed(
  () => props.nodes.length > 0 || bypassedSnapshot.value.length > 0,
)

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

watch(
  () => props.nodes.length,
  (len) => {
    if (len > 0 && bypassedSnapshot.value.length > 0) {
      bypassedSnapshot.value = []
    }
  },
)

async function loadPlugins() {
  try {
    const pluginList = await services.plugins.list()
    items.value = pluginList.items
  } catch {
    message.value = '暂时无法读取插件，请重新打开。'
  } finally {
    loaded.value = true
  }
}

onMounted(() => {
  void loadPlugins()
})

onBeforeUnmount(clearStatusTimer)

async function toggleBypassAll() {
  if (bypassBusy.value) return
  bypassBusy.value = true
  try {
    if (props.nodes.length > 0) {
      const snapshot = cloneNodeSelections(props.nodes)
      await props.applyNodes([])
      bypassedSnapshot.value = snapshot
      showBypassStatus('已直通全部插件')
    } else if (bypassedSnapshot.value.length > 0) {
      const snapshot = cloneNodeSelections(bypassedSnapshot.value)
      await props.applyNodes(snapshot)
      bypassedSnapshot.value = []
      showBypassStatus('已恢复插件处理链')
    }
  } catch {
    showBypassStatus(
      props.nodes.length > 0 ? '直通失败，请重试。' : '恢复插件失败，请重试。',
      true,
    )
  } finally {
    bypassBusy.value = false
  }
}

async function move(index: number, delta: number) {
  if (busy.value) return
  const next = [...props.nodes]
  const target = index + delta
  if (target < 0 || target >= next.length) return
  ;[next[index], next[target]] = [next[target]!, next[index]!]
  busy.value = true
  message.value = ''
  try {
    await props.applyNodes(next)
    const current = await services.player.graph()
    if (current.nodes.some((node, idx) => node.instanceId !== next[idx]?.instanceId)) {
      message.value = '已按插件的处理顺序要求排列。'
    }
  } catch (error) {
    message.value = humanizeAppError(error, '暂时无法调整顺序，请重试。')
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <section aria-label="播放器插件列表">
    <div v-if="!loaded" class="loading"><UiSkeleton :lines="6" /></div>
    <template v-else>
      <div
        v-if="showBypassSection"
        class="bypass-section"
        data-testid="plugin-bypass-section"
      >
        <div class="bypass-row">
          <span class="bypass-summary">
            {{ nodes.length > 0 ? `已启用 ${nodes.length} 个插件节点` : '已全部直通' }}
          </span>
          <button
            type="button"
            class="bypass-btn"
            :aria-pressed="nodes.length === 0"
            :disabled="bypassBusy"
            :data-testid="nodes.length > 0 ? 'plugin-bypass-btn' : 'plugin-restore-btn'"
            @click="toggleBypassAll"
          >
            {{ nodes.length > 0 ? '全部直通' : '恢复插件' }}
          </button>
        </div>
        <p
          v-if="bypassStatus"
          class="bypass-status"
          :class="{ 'is-error': bypassError }"
          :role="bypassError ? 'alert' : 'status'"
          data-testid="plugin-bypass-status"
        >
          {{ bypassStatus }}
        </p>
      </div>

      <p v-if="!items.length && !message" class="empty-list">还没有安装插件。</p>
      <RouterLink
        v-for="item in items"
        :key="item.manifest.id"
        :to="`${entryPath ?? '/player'}/plugins/${encodeURIComponent(item.manifest.id)}`"
        class="plugin-link"
      >
        <span>{{ item.manifest.name }}</span>
        <small>{{ !item.enabled ? '已停用' : nodes.some((node) => node.pluginId === item.manifest.id) ? '使用中' : '' }}</small>
        <ChevronRight />
      </RouterLink>

      <UiAccordion v-if="nodes.length > 1" class="order-list" label="调整顺序">
        <div v-for="(node, index) in nodes" :key="node.instanceId" class="order-row">
          <span>{{ items.find((item) => item.manifest.id === node.pluginId)?.manifest.name ?? '播放效果' }}</span>
          <UiIconButton :disabled="busy || index === 0" aria-label="上移插件" @click="move(index, -1)">
            <ArrowUp />
          </UiIconButton>
          <UiIconButton :disabled="busy || index === nodes.length - 1" aria-label="下移插件" @click="move(index, 1)">
            <ArrowDown />
          </UiIconButton>
        </div>
      </UiAccordion>

      <p v-if="activeChainLabel" class="plugin-chain-footer" data-testid="plugin-chain-footer">
        当前处理链：{{ activeChainLabel }}
      </p>
      <UiInlineMessage v-if="message" class="message" role="status">{{ message }}</UiInlineMessage>
    </template>
  </section>
</template>

<style scoped>
.loading {
  padding: 0.5rem 0;
}

.bypass-section {
  display: grid;
  gap: 0.35rem;
  padding: 0.55rem 0.75rem;
  margin-bottom: 0.65rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
}

.bypass-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  min-height: 2.25rem;
}

.bypass-summary {
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.bypass-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2rem;
  padding: 0.25rem 0.85rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 550;
  cursor: pointer;
  white-space: nowrap;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.bypass-btn:hover:not(:disabled) {
  background: var(--surface-hover);
}

.bypass-btn:active:not(:disabled) {
  opacity: 0.78;
}

.bypass-btn:disabled {
  opacity: 0.45;
  cursor: default;
}

.bypass-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.bypass-status {
  margin: 0;
  font-size: 0.72rem;
  color: var(--muted);
  line-height: 1.5;
}

.bypass-status.is-error {
  color: var(--danger);
}

.plugin-link {
  display: flex;
  align-items: center;
  gap: 0.65rem;
  min-height: 3.35rem;
  padding: 0.65rem 0.8rem;
  margin-bottom: 0.3rem;
  border-radius: var(--radius-sm, 10px);
  border: 1px solid transparent;
  color: inherit;
  text-decoration: none;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.plugin-link:hover {
  background: var(--surface-2);
  border-color: var(--border-subtle);
}

.plugin-link:active {
  opacity: 0.78;
}

.plugin-link > span {
  flex: 1;
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  color: var(--ink);
}

.plugin-link small {
  font-size: 0.72rem;
  color: var(--muted);
  padding: 0.12rem 0.5rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
}

.plugin-link small:empty {
  display: none;
}

.plugin-link svg {
  width: 1rem;
  height: 1rem;
  color: var(--muted);
  flex-shrink: 0;
}

.empty-list {
  padding: 1.5rem 0.5rem;
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  text-align: center;
}

.order-list {
  margin-top: 0.85rem;
  padding: 0.25rem 0.75rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
}

.order-row {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  min-height: 2.85rem;
  border-top: 1px solid var(--border-subtle);
  color: var(--ink);
}

.order-row:first-child {
  border-top: 0;
}

.order-row > span {
  flex: 1;
  font-size: var(--text-meta, 0.8125rem);
}

.order-row button {
  width: 2.25rem;
  min-height: 2.25rem;
  padding: 0.35rem;
}

.plugin-chain-footer {
  margin: 0.85rem 0 0;
  padding: 0.6rem 0.75rem;
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  color: var(--muted);
  font-size: 0.74rem;
  line-height: 1.5;
}

.message {
  margin-top: 0.85rem;
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
}

@media (max-width: 600px) {
  .bypass-btn {
    min-height: 2.5rem;
  }
}
</style>
