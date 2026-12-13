<script setup lang="ts">
import { computed, ref } from 'vue'
import { Trash2 } from '@lucide/vue'
import type { PracticeBookmark } from '@/types/bookmarks'

const props = withDefaults(
  defineProps<{
    loopA: number | null
    loopB: number | null
    loopCount: number
    positionMs: number
    durationMs: number
    rate: number
    bookmarks?: PracticeBookmark[]
    bookmarksLoading?: boolean
    bookmarkSaving?: boolean
    bookmarkError?: string
  }>(),
  {
    bookmarks: () => [],
    bookmarksLoading: false,
    bookmarkSaving: false,
    bookmarkError: '',
  },
)

const emit = defineEmits<{
  setA: []
  setB: []
  clear: []
  nudgeA: [deltaMs: number]
  nudgeB: [deltaMs: number]
  rate: [value: number]
  saveBookmark: [label: string]
  applyBookmark: [bookmark: PracticeBookmark]
  removeBookmark: [id: string]
}>()

const PRACTICE_RATES = [0.5, 0.6, 0.75, 0.8, 0.9, 1, 1.25, 1.5] as const
const MIN_RATE = 0.5
const MAX_RATE = 2.0
const RATE_STEP = 0.05

function roundRate(value: number): number {
  const safe = Number.isFinite(value) ? value : 1
  return Math.round(Math.max(MIN_RATE, Math.min(MAX_RATE, safe)) * 100) / 100
}
const bookmarkDraft = ref('')

const activeLoop = computed(() => props.loopA !== null && props.loopB !== null && props.loopB > props.loopA)
const normalizedRate = computed(() => roundRate(props.rate))
const formattedRate = computed(() => `${normalizedRate.value.toFixed(2)}×`)
const isDefaultRate = computed(() => Math.abs(normalizedRate.value - 1) < 0.005)

function stepRate(delta: number) {
  const next = roundRate(normalizedRate.value + delta)
  if (Math.abs(next - normalizedRate.value) < 0.001) return
  emit('rate', next)
}

function formatPresetRate(speed: number): string {
  return `${speed === 1 ? '1.0' : speed}×`
}

const sortedBookmarks = computed(() =>
  [...props.bookmarks].sort((a, b) => a.startMs - b.startMs || a.endMs - b.endMs || a.createdAt - b.createdAt),
)

function formatTimestamp(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms)) return '--:--.-'
  const clamped = Math.max(0, ms)
  const minutes = Math.floor(clamped / 60_000)
  const seconds = Math.floor((clamped % 60_000) / 1000)
  const tenths = Math.floor((clamped % 1000) / 100)
  return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}.${tenths}`
}

function isBookmarkActive(bm: PracticeBookmark): boolean {
  if (props.loopA === null || props.loopB === null) return false
  return Math.abs(props.loopA - bm.startMs) <= 100 && Math.abs(props.loopB - bm.endMs) <= 100
}

function submitBookmark() {
  if (!activeLoop.value || props.bookmarkSaving) return
  emit('saveBookmark', bookmarkDraft.value.trim())
  bookmarkDraft.value = ''
}
</script>

<template>
  <section class="loop-panel" aria-label="区间循环与书签">
    <div class="loop-status-row">
      <span class="loop-meta">
        <template v-if="activeLoop || loopCount > 0">已循环 {{ loopCount }} 次</template>
        <template v-else>按 A / B 键快速标记区间</template>
      </span>
      <button
        v-if="loopA !== null || loopB !== null"
        type="button"
        class="ghost-link"
        @click="emit('clear')"
      >
        清除循环 (X)
      </button>
    </div>

    <div class="point-list">
      <div class="point-row">
        <div class="point-info">
          <span class="point-label">A 点</span>
          <span class="point-time">{{ formatTimestamp(loopA) }}</span>
        </div>
        <div class="point-actions">
          <button
            type="button"
            class="ghost-btn"
            aria-label="A 点提前 0.5 秒"
            :disabled="loopA === null || loopA <= 0"
            @click="emit('nudgeA', -500)"
          >
            -0.5s
          </button>
          <button
            type="button"
            class="ghost-btn"
            aria-label="A 点延后 0.5 秒"
            :disabled="loopA === null || (loopB !== null && loopA + 500 > loopB - 500)"
            @click="emit('nudgeA', 500)"
          >
            +0.5s
          </button>
          <button type="button" class="ghost-btn accent" aria-label="设 A 点" @click="emit('setA')">
            设当前
          </button>
        </div>
      </div>

      <div class="point-row">
        <div class="point-info">
          <span class="point-label">B 点</span>
          <span class="point-time">{{ formatTimestamp(loopB) }}</span>
        </div>
        <div class="point-actions">
          <button
            type="button"
            class="ghost-btn"
            aria-label="B 点提前 0.5 秒"
            :disabled="loopB === null || (loopA !== null && loopB - 500 < loopA + 500)"
            @click="emit('nudgeB', -500)"
          >
            -0.5s
          </button>
          <button
            type="button"
            class="ghost-btn"
            aria-label="B 点延后 0.5 秒"
            :disabled="loopB === null || (durationMs > 0 && loopB >= durationMs)"
            @click="emit('nudgeB', 500)"
          >
            +0.5s
          </button>
          <button type="button" class="ghost-btn accent" aria-label="设 B 点" @click="emit('setB')">
            设当前
          </button>
        </div>
      </div>
    </div>

    <div class="speed-section">
      <div class="speed-stepper-row">
        <span class="section-label">播放倍速</span>
        <div class="speed-stepper" role="group" aria-label="倍速微调">
          <button
            type="button"
            class="stepper-btn"
            aria-label="减速 0.05 倍"
            data-testid="speed-step-down"
            :disabled="normalizedRate <= MIN_RATE + 0.001"
            @click="stepRate(-RATE_STEP)"
          >
            -0.05
          </button>
          <button
            type="button"
            class="speed-readout-btn"
            :class="{ 'is-modified': !isDefaultRate }"
            :aria-label="`当前倍速 ${formattedRate}，点击重置为 1.00 倍`"
            data-testid="speed-readout-reset"
            :disabled="isDefaultRate"
            @click="emit('rate', 1)"
          >
            {{ formattedRate }}
          </button>
          <button
            type="button"
            class="stepper-btn"
            aria-label="加速 0.05 倍"
            data-testid="speed-step-up"
            :disabled="normalizedRate >= MAX_RATE - 0.001"
            @click="stepRate(RATE_STEP)"
          >
            +0.05
          </button>
        </div>
      </div>

      <div class="speed-grid" role="group" aria-label="快捷倍速">
        <button
          v-for="speed in PRACTICE_RATES"
          :key="speed"
          type="button"
          class="speed-tab"
          :class="{ active: Math.abs(normalizedRate - speed) < 0.005 }"
          :aria-pressed="Math.abs(normalizedRate - speed) < 0.005"
          @click="emit('rate', speed)"
        >
          {{ formatPresetRate(speed) }}
        </button>
      </div>
    </div>

    <div class="bookmark-section">
      <div class="section-head">
        <span class="section-label">片段书签</span>
        <span class="bookmark-count">{{ sortedBookmarks.length }}/50</span>
      </div>

      <form v-if="activeLoop" class="bookmark-form" @submit.prevent="submitBookmark">
        <input
          v-model="bookmarkDraft"
          type="text"
          class="bookmark-input"
          maxlength="40"
          placeholder="片段名称（选填，留空自动命名）"
          aria-label="片段书签名称"
          :disabled="bookmarkSaving"
          @keydown.stop
        />
        <button
          type="submit"
          class="bookmark-save-btn"
          :disabled="bookmarkSaving"
        >
          {{ bookmarkSaving ? '保存中' : '保存' }}
        </button>
      </form>
      <p v-else class="bookmark-hint">设定 A-B 区间后可保存常用片段</p>

      <p v-if="bookmarkError" class="bookmark-error" role="alert">{{ bookmarkError }}</p>

      <div v-if="sortedBookmarks.length" class="bookmark-list" role="list" aria-label="已保存片段书签">
        <div
          v-for="bm in sortedBookmarks"
          :key="bm.id"
          class="bookmark-row"
          :class="{ 'is-active': isBookmarkActive(bm) }"
          role="listitem"
        >
          <button
            type="button"
            class="bookmark-apply"
            @click="emit('applyBookmark', bm)"
          >
            <span class="bookmark-label">{{ bm.label }}</span>
            <span class="bookmark-range">
              {{ formatTimestamp(bm.startMs) }} – {{ formatTimestamp(bm.endMs) }}
            </span>
          </button>
          <button
            type="button"
            class="bookmark-delete"
            :aria-label="`删除书签 ${bm.label}`"
            @click.stop="emit('removeBookmark', bm.id)"
          >
            <Trash2 aria-hidden="true" />
          </button>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.loop-panel {
  display: grid;
  gap: 0.875rem;
  color: var(--ink);
}

.loop-status-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  min-height: 2rem;
  padding: 0 0.15rem;
}

.loop-meta {
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.ghost-link {
  min-height: 2rem;
  padding: 0.2rem 0.7rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.ghost-link:hover {
  background: var(--surface-hover);
  border-color: var(--border-strong);
}

.point-list {
  display: grid;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  overflow: hidden;
}

.point-row {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  min-height: 3.25rem;
  padding: 0.5rem 0.75rem;
}

.point-row + .point-row::before {
  content: '';
  position: absolute;
  top: 0;
  left: 0.75rem;
  right: 0;
  height: 1px;
  background: var(--border-subtle);
}

.point-info {
  display: grid;
  gap: 0.1rem;
  min-width: 0;
}

.point-label {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

.point-time {
  font-size: var(--text-body, 0.875rem);
  font-weight: 600;
  color: var(--ink);
  font-variant-numeric: tabular-nums;
}

.point-actions {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  flex-shrink: 0;
}

.ghost-btn {
  min-height: 2.125rem;
  min-width: 2.25rem;
  padding: 0.2rem 0.55rem;
  border: 1px solid transparent;
  border-radius: 8px;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-variant-numeric: tabular-nums;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.ghost-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--ink);
}

.ghost-btn.accent {
  background: var(--surface-3);
  border-color: var(--border-subtle);
  color: var(--ink);
  font-weight: 550;
}

.ghost-btn.accent:hover:not(:disabled) {
  border-color: var(--border-strong);
}

.ghost-btn:disabled {
  opacity: 0.35;
  cursor: default;
}

.speed-section {
  display: grid;
  gap: 0.625rem;
  padding: 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
}

.speed-stepper-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
}

.speed-stepper {
  display: inline-flex;
  align-items: center;
  gap: 0.15rem;
  padding: 0.15rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1);
  flex-shrink: 0;
}

.stepper-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 2.5rem;
  min-height: 2rem;
  padding: 0.15rem 0.45rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.stepper-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--ink);
}

.stepper-btn:active:not(:disabled) {
  opacity: 0.74;
}

.stepper-btn:disabled {
  opacity: 0.32;
  cursor: default;
}

.speed-readout-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 3.4rem;
  min-height: 2rem;
  padding: 0.15rem 0.45rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  cursor: pointer;
}

.speed-readout-btn.is-modified {
  background: var(--surface-3);
}

.speed-readout-btn:hover:not(:disabled) {
  background: var(--surface-hover);
}

.speed-readout-btn:active:not(:disabled) {
  opacity: 0.74;
}

.speed-readout-btn:disabled {
  cursor: default;
}

.section-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding: 0 0.15rem;
}

.section-label {
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--muted);
  white-space: nowrap;
}

.speed-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 0.35rem;
}

.speed-tab {
  position: relative;
  min-height: 2.125rem;
  padding: 0.25rem 0.2rem;
  border: 1px solid var(--border-subtle);
  border-radius: 8px;
  background: var(--surface-1);
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.speed-tab:hover {
  background: var(--surface-hover);
  color: var(--ink);
}

.speed-tab:active:not(:disabled) {
  opacity: 0.76;
}

.speed-tab.active {
  background: var(--cta-bg);
  border-color: transparent;
  color: var(--cta-ink);
  font-weight: 600;
}

.bookmark-section {
  display: grid;
  gap: 0.625rem;
}

.bookmark-count {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.bookmark-form {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  padding: 0.2rem 0.25rem 0.2rem 0.875rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  transition: border-color var(--motion-duration) var(--motion-easing);
}

.bookmark-form:focus-within {
  border-color: var(--border-strong);
}

.bookmark-input {
  flex: 1;
  min-width: 0;
  min-height: 2.125rem;
  padding: 0.2rem 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
}

.bookmark-input:focus {
  outline: none;
}

.bookmark-input::placeholder {
  color: var(--ink-tertiary, var(--muted));
}

.bookmark-save-btn {
  min-height: 2rem;
  padding: 0 0.875rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: var(--cta-bg);
  color: var(--cta-ink);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 550;
  cursor: pointer;
  flex-shrink: 0;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.bookmark-save-btn:hover:not(:disabled) {
  background: var(--cta-hover);
}

.bookmark-save-btn:disabled {
  opacity: 0.45;
  cursor: default;
}

.bookmark-hint {
  margin: 0;
  padding: 0.65rem 0.85rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

.bookmark-error {
  margin: 0;
  padding: 0 0.25rem;
  font-size: var(--text-micro, 0.75rem);
  color: var(--danger);
}

.bookmark-list {
  display: grid;
  gap: 0.25rem;
}

.bookmark-row {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  min-height: 3rem;
  padding: 0.25rem 0.25rem 0.25rem 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.bookmark-row:hover {
  background: var(--surface-hover);
}

.bookmark-row.is-active {
  background: var(--surface-3);
  border-color: var(--border-strong);
}

.bookmark-apply {
  flex: 1;
  min-width: 0;
  min-height: 2.5rem;
  display: grid;
  gap: 0.125rem;
  padding: 0.2rem 0;
  border: 0;
  background: transparent;
  color: inherit;
  text-align: left;
  font: inherit;
  cursor: pointer;
}

.bookmark-label {
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.bookmark-range {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.bookmark-delete {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.25rem;
  height: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  flex-shrink: 0;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.bookmark-delete:hover {
  background: var(--danger-soft);
  color: var(--danger);
}

.bookmark-delete svg {
  width: 0.95rem;
  height: 0.95rem;
}

.ghost-link:focus-visible,
.ghost-btn:focus-visible,
.stepper-btn:focus-visible,
.speed-readout-btn:focus-visible,
.speed-tab:focus-visible,
.bookmark-save-btn:focus-visible,
.bookmark-apply:focus-visible,
.bookmark-delete:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

@media (max-width: 600px), (pointer: coarse) {
  .ghost-btn,
  .stepper-btn,
  .speed-readout-btn,
  .speed-tab,
  .bookmark-save-btn {
    min-height: 2.75rem;
  }

  .bookmark-delete {
    width: 2.75rem;
    height: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
  }
}
</style>
