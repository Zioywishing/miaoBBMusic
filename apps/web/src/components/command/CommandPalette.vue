<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, type Component } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  ArrowUpRight,
  Bell,
  Captions,
  Flame,
  Clock,
  Download,
  Headphones,
  Heart,
  History,
  Keyboard,
  Home,
  Info,
  MessageSquare,
  Monitor,
  Moon,
  Pause,
  Play,
  Puzzle,
  Search,
  Settings,
  SkipForward,
  SlidersHorizontal,
  Sun,
  Tv,
  User,
} from '@lucide/vue'
import { registerBackHandler } from '@/app/navigation/back'
import ModalDialog from '@/components/ModalDialog.vue'
import {
  buildCommandItems,
  filterCommands,
  groupCommands,
  type CommandIconKey,
  type CommandItem,
} from '@/components/command/commandRegistry'
import { useServices } from '@/services/context'
import { useAudioScenesStore } from '@/stores/audioScenes'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useSleepTimerStore, type SleepTimerPreset } from '@/stores/sleepTimer'
import { useSubtitlesStore } from '@/stores/subtitles'
import type { AudioNodeSelection, AudioScene, ThemeMode } from '@/types/app'

const ICONS: Record<CommandIconKey, Component> = {
  search: Search,
  user: User,
  home: Home,
  history: History,
  heart: Heart,
  settings: Settings,
  puzzle: Puzzle,
  sun: Sun,
  moon: Moon,
  monitor: Monitor,
  play: Play,
  pause: Pause,
  next: SkipForward,
  headphones: Headphones,
  message: MessageSquare,
  captions: Captions,
  clock: Clock,
  'arrow-up-right': ArrowUpRight,
  flame: Flame,
  keyboard: Keyboard,
  sliders: SlidersHorizontal,
  info: Info,
  bell: Bell,
  tv: Tv,
  download: Download,
}

const props = withDefaults(
  defineProps<{
    onTogglePlayback?: () => void
    onPlayNext?: () => void
    onToggleAudioFocus?: () => void
    onToggleDanmaku?: () => void
    onToggleSubtitles?: () => void
    onSelectSleepTimer?: (preset: SleepTimerPreset) => void
    onOpenPlugins?: () => void
    onOpenShortcuts?: () => void
    onGetActiveNodes?: () => AudioNodeSelection[]
    onApplyAudioScene?: (scene: AudioScene) => void | Promise<void>
    onBypassAudioChain?: () => void | Promise<void>
  }>(),
  {},
)

const router = useRouter()
const route = useRoute()
const services = useServices()
const audioScenesStore = useAudioScenesStore()
const playerStore = usePlayerStore()
const queueStore = useQueueStore()
const settingsStore = useSettingsStore()
const sleepTimerStore = useSleepTimerStore()
const subtitlesStore = useSubtitlesStore()

const query = ref('')
const selectedIndex = ref(0)
const inputRef = ref<HTMLInputElement>()
const listRef = ref<HTMLElement>()

const open = computed(() => playerStore.commandPaletteOpen)

function setThemeMode(mode: ThemeMode) {
  const previous = settingsStore.settings
  settingsStore.replace({
    ...previous,
    themeMode: mode,
    followSystem: mode === 'system',
  })
  void services.settings
    .update({ themeMode: mode, followSystem: mode === 'system' })
    .then((next) => settingsStore.replace(next))
    .catch(() => settingsStore.replace(previous))
}

const allItems = computed(() =>
  buildCommandItems({
    query: query.value,
    currentPath: route.path,
    themeMode: settingsStore.settings.themeMode ?? (settingsStore.settings.followSystem ? 'system' : 'light'),
    hasSession: Boolean(playerStore.session),
    playing: Boolean(playerStore.session?.playing),
    canNext: playerStore.canNext,
    audioFocusMode: playerStore.audioFocusMode,
    showDanmaku: settingsStore.settings.showDanmaku,
    showSubtitles: settingsStore.settings.showSubtitles,
    danmakuEnabled: settingsStore.settings.danmaku.enabled,
    subtitleEnabled: subtitlesStore.enabled,
    sleepTimerMode: sleepTimerStore.mode,
    sleepTimerFormatted: sleepTimerStore.formattedRemaining,
    queueLength: queueStore.items.length,
    navigate: (to) => { void router.push(to) },
    setThemeMode,
    togglePlayback: () => props.onTogglePlayback?.(),
    playNext: () => props.onPlayNext?.(),
    toggleAudioFocus: () => props.onToggleAudioFocus?.(),
    toggleDanmaku: () => props.onToggleDanmaku?.(),
    toggleSubtitles: () => props.onToggleSubtitles?.(),
    selectSleepTimer: (preset) => props.onSelectSleepTimer?.(preset),
    openPlugins: () => {
      if (props.onOpenPlugins) {
        props.onOpenPlugins()
      } else {
        void router.push('/plugins')
      }
    },
    openShortcuts: () => {
      props.onOpenShortcuts?.()
    },
    audioScenes: audioScenesStore.items,
    activeAudioNodeCount: open.value ? (props.onGetActiveNodes?.().length ?? 0) : 0,
    applyAudioScene: props.onApplyAudioScene,
    bypassAudioChain: props.onBypassAudioChain,
  }),
)

const filteredItems = computed(() => filterCommands(allItems.value, query.value))
const groupedItems = computed(() => groupCommands(filteredItems.value))

const flatIndexById = computed(() => {
  const map = new Map<string, number>()
  filteredItems.value.forEach((item, index) => {
    map.set(item.id, index)
  })
  return map
})

function openPalette() {
  query.value = ''
  selectedIndex.value = 0
  playerStore.setCommandPaletteOpen(true)
}

function closePalette() {
  playerStore.setCommandPaletteOpen(false)
}

function onPaletteAfterLeave() {
  // UXO #4: ensure CommandPalette's ModalDialog leave MutationObserver never steals focus from a newly opened dialog
  queueMicrotask(() => {
    const activeDialog = document.querySelector<HTMLDialogElement>('dialog[open]')
    if (!activeDialog) return
    if (!document.activeElement || !activeDialog.contains(document.activeElement)) {
      const target = activeDialog.querySelector<HTMLElement>('header button, button, [tabindex]:not([tabindex="-1"])') ?? activeDialog
      target.focus?.({ preventScroll: true })
    }
  })
}

function togglePalette() {
  if (open.value) closePalette()
  else openPalette()
}

function executeItem(item: CommandItem | undefined) {
  if (!item) return
  closePalette()
  void item.run()
}

function scrollActiveIntoView() {
  void nextTick(() => {
    const activeEl = listRef.value?.querySelector<HTMLElement>('[data-selected="true"]')
    activeEl?.scrollIntoView?.({ block: 'nearest' })
  })
}

function onInputKeydown(event: KeyboardEvent) {
  const count = filteredItems.value.length
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    if (!count) return
    selectedIndex.value = (selectedIndex.value + 1) % count
    scrollActiveIntoView()
  } else if (event.key === 'ArrowUp') {
    event.preventDefault()
    if (!count) return
    selectedIndex.value = (selectedIndex.value - 1 + count) % count
    scrollActiveIntoView()
  } else if (event.key === 'Enter') {
    event.preventDefault()
    executeItem(filteredItems.value[selectedIndex.value])
  } else if (event.key === 'Escape') {
    event.preventDefault()
    closePalette()
  }
}

function onGlobalKeydown(event: KeyboardEvent) {
  if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'k') {
    event.preventDefault()
    togglePalette()
  }
}

watch(open, (isOpen) => {
  if (!isOpen) return
  query.value = ''
  selectedIndex.value = 0
  if (playerStore.session && !audioScenesStore.loaded && !audioScenesStore.loading) {
    audioScenesStore.setLoading(true)
    void services.audioScenes
      .list()
      .then((scenes) => audioScenesStore.setItems(scenes))
      .catch(() => audioScenesStore.setLoading(false))
  }
  void nextTick(() => {
    inputRef.value?.focus({ preventScroll: true })
  })
})

watch(filteredItems, (next) => {
  if (selectedIndex.value >= next.length) {
    selectedIndex.value = 0
  }
})

const removeBack = registerBackHandler(() => {
  if (!open.value) return false
  closePalette()
  return true
})

onMounted(() => {
  window.addEventListener('keydown', onGlobalKeydown)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onGlobalKeydown)
  removeBack()
  if (open.value) playerStore.setCommandPaletteOpen(false)
})
</script>

<template>
  <Transition name="dialog-motion" @after-leave="onPaletteAfterLeave">
    <ModalDialog
      v-if="open"
      class="command-dialog"
      title="快捷命令"
      @close="closePalette"
    >
      <div class="command-palette" data-testid="command-palette">
        <div class="command-search">
          <Search class="command-search-icon" aria-hidden="true" />
          <input
            ref="inputRef"
            v-model="query"
            type="text"
            class="command-input"
            aria-label="快捷命令搜索"
            placeholder="跳转页面、搜索视频或控制播放…"
            autocomplete="off"
            spellcheck="false"
            @keydown="onInputKeydown"
          />
          <kbd class="command-kbd">Esc</kbd>
        </div>

        <div ref="listRef" class="command-list" role="listbox" aria-label="可用命令">
          <template v-if="groupedItems.length">
            <section
              v-for="group in groupedItems"
              :key="group.id"
              class="command-group"
              :aria-label="group.label"
            >
              <p class="command-group-label">{{ group.label }}</p>
              <button
                v-for="item in group.items"
                :key="item.id"
                type="button"
                role="option"
                class="command-row"
                :class="{ 'is-selected': flatIndexById.get(item.id) === selectedIndex }"
                :data-selected="flatIndexById.get(item.id) === selectedIndex ? 'true' : undefined"
                :aria-selected="flatIndexById.get(item.id) === selectedIndex"
                @mouseenter="selectedIndex = flatIndexById.get(item.id) ?? 0"
                @click="executeItem(item)"
              >
                <component :is="ICONS[item.icon]" class="command-row-icon" aria-hidden="true" />
                <span class="command-row-title">{{ item.title }}</span>
                <span v-if="item.hint" class="command-row-hint" :class="{ 'is-active': item.active }">
                  {{ item.hint }}
                </span>
              </button>
            </section>
          </template>
          <p v-else class="command-empty">没有匹配的命令</p>
        </div>
      </div>
    </ModalDialog>
  </Transition>
</template>

<style>
dialog.command-dialog {
  width: min(34rem, calc(100% - 2rem));
  max-height: min(35rem, 82dvh);
  padding: 0;
  overflow: hidden;
  border-radius: 0.35rem;
  box-shadow: 0 12px 36px rgba(0, 0, 0, 0.14);
}

:root[data-appearance="dark"] dialog.command-dialog {
  box-shadow: 0 16px 48px rgba(0, 0, 0, 0.55);
}

@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] dialog.command-dialog {
    box-shadow: 0 16px 48px rgba(0, 0, 0, 0.55);
  }
}

dialog.command-dialog > .dialog-body {
  padding: 0;
}

dialog.command-dialog > .dialog-body > header {
  display: none;
}
</style>

<style scoped>
.command-palette {
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
  max-height: min(35rem, 82dvh);
}

.command-search {
  display: flex;
  align-items: center;
  gap: 0.65rem;
  padding: 0.75rem 1.15rem;
  border-bottom: 1px solid var(--line);
}

.command-search-icon {
  width: 1rem;
  height: 1rem;
  color: var(--muted);
  flex-shrink: 0;
}

.command-input {
  flex: 1;
  min-width: 0;
  min-height: 2.25rem;
  padding: 0.25rem 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font-size: 0.92rem;
  outline: none;
}

.command-input::placeholder {
  color: var(--muted);
}

.command-kbd {
  flex-shrink: 0;
  font-family: inherit;
  font-size: 0.72rem;
  color: var(--muted);
  padding: 0.1rem 0.35rem;
  border: 1px solid var(--line);
  border-radius: 0.2rem;
}

.command-list {
  overflow-y: auto;
  overscroll-behavior: contain;
  max-height: min(30.5rem, calc(82dvh - 4rem));
  padding: 0.4rem 0 0.5rem;
  scroll-padding-bottom: 0.5rem;
}

.command-group {
  display: grid;
}

.command-group + .command-group {
  margin-top: 0.25rem;
}

.command-group-label {
  padding: 0.5rem 1.15rem 0.25rem;
  font-size: 0.72rem;
  font-weight: 500;
  color: var(--muted);
  letter-spacing: 0.02em;
}

.command-row {
  display: flex;
  align-items: center;
  justify-content: flex-start;
  gap: 0.7rem;
  width: 100%;
  min-height: 2.75rem;
  padding: 0.45rem 1.15rem;
  border: 0;
  border-left: 2px solid transparent;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font-size: 0.86rem;
  text-align: left;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.command-row:hover {
  background: var(--soft);
}

.command-row.is-selected {
  background: var(--soft);
  border-left-color: var(--ink);
}

.command-row:active:not(:disabled) {
  background: var(--soft);
  opacity: 0.78;
}

.command-row-icon {
  width: 1rem;
  height: 1rem;
  color: var(--muted);
  flex-shrink: 0;
}

.command-row.is-selected .command-row-icon {
  color: var(--ink);
}

.command-row-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.command-row-hint {
  flex-shrink: 0;
  font-size: 0.74rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.command-row-hint.is-active {
  color: var(--ink);
  font-weight: 550;
}

.command-empty {
  padding: 2rem 1.15rem;
  text-align: center;
  font-size: 0.84rem;
  color: var(--muted);
}
</style>
