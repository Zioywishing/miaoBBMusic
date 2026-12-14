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
  Link2,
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
import { UiSpinner } from '@/components/ui'
import {
  buildCommandItems,
  filterCommands,
  groupCommands,
  type CommandIconKey,
  type CommandItem,
} from '@/components/command/commandRegistry'
import { useServices } from '@/services/context'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useSleepTimerStore, type SleepTimerPreset } from '@/stores/sleepTimer'
import { useSubtitlesStore } from '@/stores/subtitles'
import { AppError, type AudioNodeSelection, type AudioScene, type ThemeMode } from '@/types/app'
import { humanizeAppError } from '@/utils/errorMessage'
import { buildResolvedLinkRoute } from '@/utils/bilibiliUrl'
import { scrollElementWithinContainer } from '@/utils/scrollSurface'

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
  link: Link2,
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
const playerStore = usePlayerStore()
const queueStore = useQueueStore()
const settingsStore = useSettingsStore()
const sleepTimerStore = useSleepTimerStore()
const subtitlesStore = useSubtitlesStore()

const query = ref('')
const selectedIndex = ref(0)
const hoverSelectionUnlocked = ref(false)
const shortLinkResolving = ref(false)
const shortLinkError = ref('')
const inputRef = ref<HTMLInputElement>()
const listRef = ref<HTMLElement>()
let shortLinkToken = 0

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
    isLiveRoute: playerStore.liveActive || route.path.startsWith('/live/'),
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
    activeAudioNodeCount: open.value ? (props.onGetActiveNodes?.().length ?? 0) : 0,
    bypassAudioChain: props.onBypassAudioChain,
    shortLinkResolving: shortLinkResolving.value,
    resolveShortLink,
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

function resetShortLinkState() {
  shortLinkToken += 1
  shortLinkResolving.value = false
  shortLinkError.value = ''
}

async function resolveShortLink(url: string) {
  if (shortLinkResolving.value) return
  const token = ++shortLinkToken
  shortLinkResolving.value = true
  shortLinkError.value = ''

  try {
    const resolved = await services.link.resolveShort(url)
    if (token !== shortLinkToken || !open.value) return
    const routeTarget = buildResolvedLinkRoute(resolved)
    if (!routeTarget) {
      shortLinkError.value = '该短链指向暂不支持的 B 站页面'
      return
    }
    closePalette()
    void router.push(routeTarget)
  } catch (error) {
    if (token !== shortLinkToken || !open.value) return
    const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
    if (appError.code === 'INVALID_REQUEST') {
      shortLinkError.value = humanizeAppError(appError, '仅支持解析 B 站官方短链')
    } else {
      shortLinkError.value = '短链已失效或解析超时'
    }
  } finally {
    if (token === shortLinkToken) {
      shortLinkResolving.value = false
    }
  }
}

function openPalette() {
  query.value = ''
  selectedIndex.value = 0
  hoverSelectionUnlocked.value = false
  resetShortLinkState()
  playerStore.setCommandPaletteOpen(true)
}

function closePalette() {
  resetShortLinkState()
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
  if (!item || item.busy) return
  if (item.keepOpen) {
    void item.run()
    return
  }
  closePalette()
  void item.run()
}

function scrollActiveIntoView() {
  void nextTick(() => {
    const listEl = listRef.value
    const activeEl = listEl?.querySelector<HTMLElement>('[data-selected="true"]')
    scrollElementWithinContainer(activeEl, listEl, { block: 'nearest', paddingTop: 6, paddingBottom: 6 })
  })
}

function onListPointerMove() {
  hoverSelectionUnlocked.value = true
}

function onRowMouseEnter(id: string) {
  if (!hoverSelectionUnlocked.value) return
  selectedIndex.value = flatIndexById.value.get(id) ?? 0
}

function onInputKeydown(event: KeyboardEvent) {
  const count = filteredItems.value.length
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    if (!count) return
    hoverSelectionUnlocked.value = false
    selectedIndex.value = (selectedIndex.value + 1) % count
    scrollActiveIntoView()
  } else if (event.key === 'ArrowUp') {
    event.preventDefault()
    if (!count) return
    hoverSelectionUnlocked.value = false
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
  if (!isOpen) {
    resetShortLinkState()
    return
  }
  query.value = ''
  selectedIndex.value = 0
  hoverSelectionUnlocked.value = false
  resetShortLinkState()
  void nextTick(() => {
    inputRef.value?.focus({ preventScroll: true })
  })
})

watch(query, () => {
  selectedIndex.value = 0
  hoverSelectionUnlocked.value = false
  resetShortLinkState()
  scrollActiveIntoView()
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
          <div class="command-search-field">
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
          <p
            v-if="shortLinkError"
            class="command-inline-error"
            role="alert"
            data-testid="command-short-link-error"
          >
            {{ shortLinkError }}
          </p>
        </div>

        <div
          ref="listRef"
          class="command-list"
          role="listbox"
          aria-label="可用命令"
          data-scroll-surface="y"
          @pointermove="onListPointerMove"
          @mousemove="onListPointerMove"
        >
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
                :aria-busy="item.busy || undefined"
                :disabled="item.busy"
                @mouseenter="onRowMouseEnter(item.id)"
                @click="executeItem(item)"
              >
                <UiSpinner v-if="item.busy" class="command-row-spinner" />
                <component :is="ICONS[item.icon]" v-else class="command-row-icon" aria-hidden="true" />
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
  width: min(35rem, calc(100% - 2rem));
  max-height: min(36rem, 82dvh);
  padding: 0;
  overflow: clip;
  background: var(--surface-3);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-lg);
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
  grid-template-columns: minmax(0, 1fr);
  grid-template-rows: auto minmax(0, 1fr);
  width: 100%;
  min-width: 0;
  max-height: min(36rem, 82dvh);
}

.command-search {
  min-width: 0;
  padding: 0.75rem 0.85rem;
  border-bottom: 1px solid var(--border-subtle);
}

.command-search-field {
  display: flex;
  align-items: center;
  gap: 0.6rem;
  width: 100%;
  min-height: 2.5rem;
  padding: 0.2rem 0.55rem 0.2rem 0.9rem;
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.command-search-field:focus-within {
  border-color: var(--border-strong);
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
  min-height: 2.1rem;
  padding: 0.2rem 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font-size: var(--text-body, 0.875rem);
  outline: none;
}

.command-input::placeholder {
  color: var(--ink-tertiary);
}

.command-kbd {
  flex-shrink: 0;
  font-family: var(--font-mono);
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  padding: 0.14rem 0.45rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-xs, 6px);
}

.command-list {
  min-width: 0;
  overflow-x: clip;
  overflow-y: auto;
  overscroll-behavior: contain;
  max-height: min(30.5rem, calc(82dvh - 4.5rem));
  padding: 0.45rem 0.5rem 0.6rem;
  scroll-padding-bottom: 0.5rem;
}

.command-group {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
  gap: 0.125rem;
}

.command-group + .command-group {
  margin-top: 0.4rem;
}

.command-group-label {
  margin: 0;
  padding: 0.4rem 0.65rem 0.25rem;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: var(--muted);
  letter-spacing: 0.01em;
}

.command-row {
  display: flex;
  align-items: center;
  justify-content: flex-start;
  gap: 0.7rem;
  width: 100%;
  min-width: 0;
  max-width: 100%;
  overflow: clip;
  min-height: 2.5rem;
  padding: 0.45rem 0.7rem;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--ink);
  font-size: var(--text-body, 0.875rem);
  text-align: left;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.command-row:hover {
  background: var(--surface-2);
}

.command-row.is-selected {
  background: var(--surface-hover);
}

.command-row:active:not(:disabled) {
  background: var(--surface-hover);
  opacity: 0.78;
}

.command-inline-error {
  min-width: 0;
  max-width: 100%;
  overflow-wrap: anywhere;
  margin: 0.5rem 0 0;
  padding: 0.45rem 0.75rem;
  border-radius: var(--radius-sm, 10px);
  background: var(--danger-soft);
  border: 1px solid color-mix(in srgb, var(--danger) 24%, transparent);
  color: var(--danger);
  font-size: var(--text-micro, 0.75rem);
  line-height: 1.45;
}

.command-row-icon {
  width: 1rem;
  height: 1rem;
  color: var(--muted);
  flex-shrink: 0;
}

.command-row-spinner {
  width: 0.92rem;
  height: 0.92rem;
  border-width: 1.5px;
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
  font-weight: 450;
}

.command-row.is-selected .command-row-title {
  font-weight: 550;
}

.command-row-hint {
  flex-shrink: 0;
  white-space: nowrap;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.command-row-hint.is-active {
  color: var(--ink);
  font-weight: 550;
}

.command-empty {
  padding: 2.25rem 1rem;
  text-align: center;
  font-size: var(--text-body, 0.875rem);
  color: var(--muted);
}

@media (max-width: 600px), (pointer: coarse) {
  .command-row {
    min-height: 2.75rem;
  }
}
</style>
