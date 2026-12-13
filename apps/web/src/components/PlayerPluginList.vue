<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { ArrowDown, ArrowUp, ChevronRight, Plus, Trash2, X } from '@lucide/vue'
import { UiAccordion, UiIconButton, UiInlineMessage, UiSkeleton } from '@/components/ui'
import { useServices } from '@/services/context'
import {
  MAX_AUDIO_SCENES,
  isSceneMatchingActiveNodes,
  resolveApplicableSceneNodes,
  stripTransientNodeFields,
  useAudioScenesStore,
} from '@/stores/audioScenes'
import type { AudioScene } from '@/types/app'
import type { InstalledPlugin } from '@contracts/plugin-methods'
import type { ProcessingNodeSelection } from '@contracts/player'

const props = defineProps<{
  nodes: ProcessingNodeSelection[]
  applyNodes: (nodes: ProcessingNodeSelection[]) => Promise<void>
  entryPath?: string
}>()

const services = useServices()
const audioScenesStore = useAudioScenesStore()

const items = ref<InstalledPlugin[]>([])
const message = ref('')
const busy = ref(false)
const loaded = ref(false)

const manageMode = ref(false)
const saveFormOpen = ref(false)
const sceneNameDraft = ref('')
const sceneBusy = ref(false)
const sceneMessage = ref('')
const sceneError = ref(false)
const saveInputRef = ref<HTMLInputElement>()
let statusTimer: ReturnType<typeof setTimeout> | undefined

function clearStatusTimer() {
  if (statusTimer !== undefined) {
    clearTimeout(statusTimer)
    statusTimer = undefined
  }
}

function showSceneStatus(text: string, isError = false) {
  clearStatusTimer()
  sceneMessage.value = text
  sceneError.value = isError
  if (!isError && text) {
    statusTimer = setTimeout(() => {
      sceneMessage.value = ''
      statusTimer = undefined
    }, 3_000)
  }
}

const showSceneSection = computed(() => props.nodes.length > 0 || audioScenesStore.items.length > 0)
const canSaveScene = computed(() => props.nodes.length > 0 && audioScenesStore.items.length < MAX_AUDIO_SCENES)

const activeSceneId = computed(() => {
  if (!props.nodes.length) return null
  const matched = audioScenesStore.items.find((scene) => isSceneMatchingActiveNodes(scene, props.nodes))
  return matched?.id ?? null
})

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

async function loadScenes() {
  if (audioScenesStore.loaded || typeof services.audioScenes?.list !== 'function') return
  try {
    const scenes = await services.audioScenes.list()
    audioScenesStore.setItems(scenes)
  } catch {
    // Scene loading failure must never disrupt plugin listing or chain display
  }
}

onMounted(() => {
  void loadPlugins()
  void loadScenes()
})

onBeforeUnmount(clearStatusTimer)

async function openSaveForm() {
  if (!canSaveScene.value || sceneBusy.value) return
  manageMode.value = false
  saveFormOpen.value = true
  sceneNameDraft.value = ''
  sceneMessage.value = ''
  sceneError.value = false
  await nextTick()
  saveInputRef.value?.focus({ preventScroll: true })
}

function cancelSaveForm() {
  saveFormOpen.value = false
  sceneNameDraft.value = ''
}

function toggleManageMode() {
  manageMode.value = !manageMode.value
  if (manageMode.value) {
    saveFormOpen.value = false
    sceneNameDraft.value = ''
  }
}

async function applyBypass() {
  if (busy.value || sceneBusy.value) return
  if (props.nodes.length === 0) return
  sceneBusy.value = true
  message.value = ''
  try {
    await props.applyNodes([])
    showSceneStatus('已切换为全部直通')
  } catch (error) {
    showSceneStatus(error instanceof Error ? error.message : '暂时无法切换直通，请重试。', true)
  } finally {
    sceneBusy.value = false
  }
}

async function applyScene(scene: AudioScene) {
  if (busy.value || sceneBusy.value) return
  const { applicable, skippedCount } = resolveApplicableSceneNodes(scene, items.value)
  if (applicable.length === 0) {
    showSceneStatus('该场景所需的插件均未启用或已卸载，当前播放未更改。', true)
    return
  }
  sceneBusy.value = true
  message.value = ''
  try {
    await props.applyNodes(applicable)
    if (skippedCount > 0) {
      showSceneStatus(`已应用「${scene.name}」（已跳过 ${skippedCount} 个未启用或缺失的插件）`)
    } else {
      showSceneStatus(`已应用「${scene.name}」`)
    }
  } catch (error) {
    showSceneStatus(error instanceof Error ? error.message : '应用声效场景失败，请重试。', true)
  } finally {
    sceneBusy.value = false
  }
}

async function submitSaveScene() {
  const trimmed = sceneNameDraft.value.trim()
  if (!trimmed || sceneBusy.value || !props.nodes.length) return
  const sanitizedNodes = stripTransientNodeFields(props.nodes)
  if (!sanitizedNodes.length) {
    showSceneStatus('当前没有可保存的音效插件。', true)
    return
  }
  sceneBusy.value = true
  try {
    const result = await services.audioScenes.save({
      name: trimmed,
      nodes: sanitizedNodes,
    })
    audioScenesStore.setItems(result.items)
    saveFormOpen.value = false
    sceneNameDraft.value = ''
    showSceneStatus(`已保存场景「${result.item.name}」`)
  } catch (error) {
    showSceneStatus(error instanceof Error ? error.message : '保存声效场景失败，请重试。', true)
  } finally {
    sceneBusy.value = false
  }
}

async function removeScene(scene: AudioScene) {
  if (sceneBusy.value) return
  sceneBusy.value = true
  try {
    const result = await services.audioScenes.remove(scene.id)
    audioScenesStore.setItems(result.items)
    if (result.items.length === 0) {
      manageMode.value = false
    }
    showSceneStatus(`已删除场景「${scene.name}」`)
  } catch {
    showSceneStatus('删除声效场景失败，请重试。', true)
  } finally {
    sceneBusy.value = false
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
    message.value = error instanceof Error ? error.message : '暂时无法调整顺序，请重试。'
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <section aria-label="播放器插件列表">
    <div v-if="!loaded" class="loading"><UiSkeleton :lines="6" /></div>
    <template v-else>
      <!-- UXO #1: Quiet plugin-agnostic scene bar at TOP, hidden completely when no active nodes and no saved scenes -->
      <section v-if="showSceneSection" class="scene-section" aria-label="声效场景" data-testid="audio-scene-section">
        <div class="scene-header">
          <span class="scene-heading">声效场景</span>
          <button
            v-if="audioScenesStore.items.length > 0"
            type="button"
            class="scene-manage-btn"
            data-testid="scene-manage-toggle"
            @click="toggleManageMode"
          >
            {{ manageMode ? '完成' : '管理' }}
          </button>
        </div>

        <template v-if="!manageMode">
          <div class="scene-strip" role="list" aria-label="声效场景切换">
            <button
              type="button"
              class="scene-tab"
              :class="{ 'is-active': nodes.length === 0 }"
              :aria-pressed="nodes.length === 0"
              :disabled="sceneBusy"
              data-testid="scene-bypass-btn"
              @click="applyBypass"
            >
              全部直通
            </button>
            <button
              v-for="scene in audioScenesStore.items"
              :key="scene.id"
              type="button"
              class="scene-tab"
              :class="{ 'is-active': activeSceneId === scene.id }"
              :aria-pressed="activeSceneId === scene.id"
              :disabled="sceneBusy"
              :data-testid="`scene-item-${scene.id}`"
              @click="applyScene(scene)"
            >
              {{ scene.name }}
            </button>
            <button
              v-if="canSaveScene"
              type="button"
              class="scene-add-btn"
              :disabled="sceneBusy"
              data-testid="scene-add-btn"
              @click="openSaveForm"
            >
              <Plus class="scene-add-icon" aria-hidden="true" />
              <span>保存场景</span>
            </button>
          </div>

          <form
            v-if="saveFormOpen"
            class="scene-save-form"
            data-testid="scene-save-form"
            @submit.prevent="submitSaveScene"
          >
            <input
              ref="saveInputRef"
              v-model="sceneNameDraft"
              type="text"
              class="scene-name-input"
              maxlength="32"
              placeholder="场景名，如 深夜听歌"
              aria-label="声效场景名称"
              autocomplete="off"
              @keydown.stop
              @keydown.escape.prevent.stop="cancelSaveForm"
            />
            <button
              type="submit"
              class="scene-save-confirm"
              :disabled="sceneBusy || !sceneNameDraft.trim()"
              data-testid="scene-save-submit"
            >
              保存
            </button>
            <button
              type="button"
              class="scene-save-cancel"
              aria-label="取消保存场景"
              @click="cancelSaveForm"
            >
              <X aria-hidden="true" />
            </button>
          </form>
        </template>

        <div v-else class="scene-manage-list" data-testid="scene-manage-list">
          <div v-for="scene in audioScenesStore.items" :key="scene.id" class="scene-manage-row">
            <span class="scene-manage-meta">
              <strong class="scene-manage-name">{{ scene.name }}</strong>
              <small class="scene-manage-count">{{ scene.nodes.length }} 个插件</small>
            </span>
            <button
              type="button"
              class="scene-delete-btn"
              :disabled="sceneBusy"
              :aria-label="`删除场景 ${scene.name}`"
              :data-testid="`scene-delete-${scene.id}`"
              @click="removeScene(scene)"
            >
              <Trash2 aria-hidden="true" />
            </button>
          </div>
        </div>

        <p
          v-if="sceneMessage"
          class="scene-status"
          :class="{ 'is-error': sceneError }"
          :role="sceneError ? 'alert' : 'status'"
          data-testid="scene-status"
        >
          {{ sceneMessage }}
        </p>
      </section>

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
.loading { padding: .5rem 0; }
.scene-section { display: grid; gap: .25rem; margin-bottom: .5rem; min-width: 0; }
.scene-header { display: flex; align-items: center; justify-content: space-between; gap: .5rem; min-height: 2rem; }
.scene-heading { font-size: .74rem; color: var(--muted); letter-spacing: .03em; }
.scene-manage-btn { min-height: 2.5rem; padding: 0 .25rem; border: 0; background: transparent; color: var(--muted); font: inherit; font-size: .76rem; cursor: pointer; }
.scene-manage-btn:hover { color: var(--ink); }
.scene-manage-btn:active { opacity: .72; }
.scene-manage-btn:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
.scene-strip { display: flex; align-items: center; gap: .9rem; overflow-x: auto; overscroll-behavior-x: contain; scrollbar-width: none; border-bottom: 1px solid var(--line); min-width: 0; max-width: 100%; }
.scene-strip::-webkit-scrollbar { display: none; }
.scene-tab,
.scene-add-btn { position: relative; display: inline-flex; align-items: center; gap: .25rem; min-height: 2.5rem; padding: .35rem 0; border: 0; border-radius: 0; background: transparent; color: var(--muted); font: inherit; font-size: .82rem; white-space: nowrap; flex-shrink: 0; cursor: pointer; transition: color var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing); }
.scene-tab::after { content: ''; position: absolute; left: 0; right: 0; bottom: 0; height: 1.5px; background: var(--ink); transform: scaleX(0); transition: transform var(--motion-duration) var(--motion-easing); }
.scene-tab:hover:not(:disabled),
.scene-add-btn:hover:not(:disabled) { color: var(--ink); }
.scene-tab:active:not(:disabled),
.scene-add-btn:active:not(:disabled) { opacity: .72; }
.scene-tab.is-active { color: var(--ink); font-weight: 600; }
.scene-tab.is-active::after { transform: scaleX(1); }
.scene-tab:focus-visible,
.scene-add-btn:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
.scene-add-icon { width: .85rem; height: .85rem; flex-shrink: 0; }
.scene-save-form { display: flex; align-items: center; gap: .35rem; border-bottom: 1px solid var(--ink); min-width: 0; }
.scene-name-input { flex: 1 1 auto; min-width: 0; min-height: 2.5rem; padding: .35rem 0; border: 0; background: transparent; color: var(--ink); font: inherit; font-size: .82rem; outline: none; }
.scene-name-input::placeholder { color: var(--muted); }
.scene-save-confirm { min-height: 2.5rem; min-width: 2.5rem; padding: 0 .45rem; border: 0; background: transparent; color: var(--ink); font: inherit; font-size: .8rem; font-weight: 600; flex-shrink: 0; cursor: pointer; }
.scene-save-confirm:disabled { color: var(--muted); opacity: .5; cursor: default; }
.scene-save-confirm:active:not(:disabled) { opacity: .72; }
.scene-save-cancel { display: inline-flex; align-items: center; justify-content: center; width: 2.5rem; min-width: 2.5rem; min-height: 2.5rem; padding: 0; border: 0; background: transparent; color: var(--muted); flex-shrink: 0; cursor: pointer; }
.scene-save-cancel:hover { color: var(--ink); }
.scene-save-cancel:active { opacity: .72; }
.scene-save-cancel svg { width: .9rem; height: .9rem; }
.scene-manage-list { display: grid; border-top: 1px solid var(--line); }
.scene-manage-row { display: flex; align-items: center; justify-content: space-between; gap: .75rem; min-height: 3rem; border-bottom: 1px solid var(--line); min-width: 0; }
.scene-manage-meta { display: flex; align-items: baseline; gap: .5rem; min-width: 0; flex: 1 1 auto; }
.scene-manage-name { font-size: .84rem; font-weight: 500; color: var(--ink); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.scene-manage-count { font-size: .74rem; color: var(--muted); white-space: nowrap; flex-shrink: 0; font-variant-numeric: tabular-nums; }
.scene-delete-btn { display: inline-flex; align-items: center; justify-content: center; width: 2.5rem; min-width: 2.5rem; min-height: 2.5rem; padding: 0; border: 0; border-radius: .25rem; background: transparent; color: var(--muted); flex-shrink: 0; cursor: pointer; }
.scene-delete-btn:hover:not(:disabled) { color: var(--error, #b44137); background: var(--soft); }
.scene-delete-btn:active:not(:disabled) { opacity: .72; }
.scene-delete-btn svg { width: .95rem; height: .95rem; }
.scene-status { margin: .25rem 0 .2rem; font-size: .74rem; color: var(--muted); line-height: 1.5; }
.scene-status.is-error { color: var(--error, #b44137); }
.plugin-link { display: flex; align-items: center; gap: .75rem; min-height: 4rem; padding: .75rem 0; border-bottom: 1px solid var(--line); color: inherit; text-decoration: none; }
.plugin-link > span { flex: 1; font-size: .9rem; }
.plugin-link small, .plugin-link svg { color: var(--muted); }
.plugin-link small { font-size: .75rem; }
.plugin-link svg { width: 1rem; }
.empty-list { padding: 1.5rem 0; color: var(--muted); font-size: .85rem; }
.order-list { margin-top: 1.25rem; color: var(--muted); font-size: .8rem; }
.order-row { display: flex; align-items: center; gap: .25rem; min-height: 3rem; border-bottom: 1px solid var(--line); color: var(--ink); }
.order-row > span { flex: 1; font-size: .85rem; }
.order-row button { width: 2.25rem; min-height: 2.25rem; padding: .4rem; }
.plugin-chain-footer { margin: .85rem 0 0; padding-top: .65rem; border-top: 1px solid var(--line); color: var(--muted); font-size: .74rem; line-height: 1.5; }
.message { margin-top: 1rem; color: var(--muted); font-size: .8rem; }

@media (max-width: 600px) {
  .scene-manage-btn,
  .scene-tab,
  .scene-add-btn,
  .scene-name-input,
  .scene-save-confirm,
  .scene-save-cancel,
  .scene-delete-btn {
    min-height: 2.75rem;
  }

  .scene-save-confirm,
  .scene-save-cancel,
  .scene-delete-btn {
    min-width: 2.75rem;
  }

  .scene-save-cancel,
  .scene-delete-btn {
    width: 2.75rem;
  }
}
</style>
