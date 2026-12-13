<script lang="ts">
export const DANMAKU_COLORS = [
  '#FFFFFF',
  '#FE0302',
  '#FF7204',
  '#FFFF00',
  '#00CD00',
  '#66CCFF',
  '#CC0273',
  '#89D5FF',
] as const
</script>

<script setup lang="ts">
import { ref, watch } from 'vue'
import { Palette, SendHorizontal } from '@lucide/vue'
import type { DanmakuMode } from '@/types/danmaku'

const MODE_OPTIONS: ReadonlyArray<{ value: DanmakuMode; label: string }> = [
  { value: 1, label: '滚动' },
  { value: 5, label: '顶部' },
  { value: 4, label: '底部' },
]

const props = withDefaults(
  defineProps<{
    variant?: 'inline' | 'panel'
    authenticated?: boolean
    sending?: boolean
    error?: string
    restoreDraft?: { token: number; text: string } | null
  }>(),
  {
    variant: 'inline',
    authenticated: true,
    sending: false,
    error: '',
    restoreDraft: null,
  },
)

const emit = defineEmits<{
  send: [payload: { text: string; color: string; mode: DanmakuMode }]
  focusChange: [focused: boolean]
  login: []
}>()

const rootRef = ref<HTMLElement>()
const inputRef = ref<HTMLInputElement>()
const draft = ref('')
const selectedColor = ref<string>(DANMAKU_COLORS[0])
const selectedMode = ref<DanmakuMode>(1)
const styleOpen = ref(false)
const focused = ref(false)

watch(
  () => props.restoreDraft,
  (restored) => {
    if (restored && restored.text && !draft.value) {
      draft.value = restored.text
    }
  },
)

function setFocused(next: boolean) {
  if (focused.value === next) return
  focused.value = next
  emit('focusChange', next)
}

function onFocusIn() {
  setFocused(true)
}

function onFocusOut(event: FocusEvent) {
  const nextTarget = event.relatedTarget
  if (nextTarget instanceof Node && rootRef.value?.contains(nextTarget)) return
  styleOpen.value = false
  setFocused(false)
}

function onEscape(event: KeyboardEvent) {
  event.preventDefault()
  event.stopPropagation()
  styleOpen.value = false
  inputRef.value?.blur()
  setFocused(false)
}

function submit() {
  if (!props.authenticated || props.sending) return
  const trimmed = draft.value.trim()
  if (!trimmed || trimmed.length > 100) return
  draft.value = ''
  styleOpen.value = false
  emit('send', {
    text: trimmed,
    color: selectedColor.value,
    mode: selectedMode.value,
  })
}
</script>

<template>
  <div
    ref="rootRef"
    class="danmaku-composer"
    :class="[`is-${variant}`, { 'is-focused': focused }]"
    @focusin="onFocusIn"
    @focusout="onFocusOut"
    @pointerdown.stop
  >
    <div v-if="!authenticated" class="login-gate">
      <span class="login-hint">登录后发送弹幕</span>
      <button type="button" class="login-btn" @click="emit('login')">去登录</button>
    </div>

    <template v-else>
      <div class="composer-bar">
        <button
          v-if="variant === 'inline'"
          type="button"
          class="style-trigger"
          aria-label="弹幕样式"
          :aria-expanded="styleOpen"
          @click="styleOpen = !styleOpen"
        >
          <Palette />
          <span class="color-dot" :style="{ backgroundColor: selectedColor }" aria-hidden="true" />
        </button>

        <input
          ref="inputRef"
          v-model="draft"
          type="text"
          class="composer-input"
          maxlength="100"
          placeholder="发一条友善的弹幕..."
          aria-label="弹幕内容"
          :disabled="sending"
          @keydown.enter.prevent="submit"
          @keydown.escape="onEscape"
        />

        <span v-if="draft.length >= 75" class="char-count" aria-live="polite">{{ draft.length }}/100</span>

        <button
          type="button"
          class="send-btn"
          aria-label="发送弹幕"
          :disabled="sending || !draft.trim()"
          @click="submit"
        >
          <SendHorizontal v-if="variant === 'inline'" />
          <span>发送</span>
        </button>
      </div>

      <div
        v-if="variant === 'panel' || styleOpen"
        class="style-controls"
        :class="{ 'is-popover': variant === 'inline' }"
        role="group"
        aria-label="弹幕样式选择"
      >
        <div class="mode-row" role="radiogroup" aria-label="弹幕位置">
          <button
            v-for="option in MODE_OPTIONS"
            :key="option.value"
            type="button"
            class="mode-chip"
            :class="{ active: selectedMode === option.value }"
            :aria-pressed="selectedMode === option.value"
            @click="selectedMode = option.value"
          >
            {{ option.label }}
          </button>
        </div>

        <div class="swatch-row" role="radiogroup" aria-label="弹幕颜色">
          <button
            v-for="color in DANMAKU_COLORS"
            :key="color"
            type="button"
            class="color-swatch"
            :class="{ active: selectedColor === color }"
            :style="{ backgroundColor: color }"
            :aria-label="`弹幕颜色 ${color}`"
            :aria-pressed="selectedColor === color"
            @click="selectedColor = color"
          />
        </div>
      </div>

      <p v-if="error" class="composer-error" role="alert">{{ error }}</p>
    </template>
  </div>
</template>

<style scoped>
.danmaku-composer {
  position: relative;
  display: grid;
  gap: 0.625rem;
  min-width: 0;
}

.danmaku-composer.is-inline {
  width: min(100%, 24rem);
  --surface-2: rgba(20, 21, 26, 0.82);
  --surface-3: #272932;
  --border-subtle: rgba(255, 255, 255, 0.14);
  --border-strong: rgba(255, 255, 255, 0.24);
  --ink: #F2F3F5;
  --muted: #9498A3;
  --cta-bg: #EDEEF0;
  --cta-hover: #DCDFE4;
  --cta-ink: #0E0F12;
  --focus: #A5ACB8;
  color: #F2F3F5;
}

.login-gate {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  min-height: 2.625rem;
  padding: 0.35rem 0.45rem 0.35rem 0.95rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.login-btn {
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
  transition: background var(--motion-duration) var(--motion-easing);
}

.login-btn:hover {
  background: var(--cta-hover);
}

.composer-bar {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  min-height: 2.5rem;
  padding: 0.2rem 0.25rem 0.2rem 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  transition: border-color var(--motion-duration) var(--motion-easing);
}

.danmaku-composer.is-inline .composer-bar {
  padding-left: 0.35rem;
}

.danmaku-composer.is-focused .composer-bar {
  border-color: var(--border-strong);
}

.style-trigger {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 2rem;
  min-height: 2rem;
  padding: 0.25rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--ink);
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing);
}

.style-trigger:hover {
  background: rgba(255, 255, 255, 0.12);
}

.style-trigger svg {
  width: 0.95rem;
  height: 0.95rem;
}

.color-dot {
  position: absolute;
  right: 0.2rem;
  bottom: 0.2rem;
  width: 0.42rem;
  height: 0.42rem;
  border-radius: 50%;
  border: 1px solid rgba(14, 15, 18, 0.75);
}

.composer-input {
  flex: 1;
  min-width: 0;
  min-height: 2rem;
  padding: 0.2rem 0.25rem;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
}

.composer-input::placeholder {
  color: var(--ink-tertiary, var(--muted));
}

.composer-input:focus {
  outline: none;
}

.char-count {
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  font-variant-numeric: tabular-nums;
  flex-shrink: 0;
}

.send-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.25rem;
  min-height: 2rem;
  padding: 0 0.85rem;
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

.send-btn:hover:not(:disabled) {
  background: var(--cta-hover);
}

.send-btn:disabled {
  background: transparent;
  color: var(--muted);
  opacity: 0.5;
  cursor: default;
}

.send-btn svg {
  width: 0.85rem;
  height: 0.85rem;
}

.style-controls {
  display: grid;
  gap: 0.625rem;
}

.style-controls.is-popover {
  position: absolute;
  left: 0;
  bottom: calc(100% + 0.5rem);
  z-index: 8;
  width: 16rem;
  padding: 0.75rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md, 12px);
  background: #22242C;
  color: #F2F3F5;
  box-shadow: var(--shadow-lg);
}

.mode-row {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 0.2rem;
  padding: 0.2rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
}

.mode-chip {
  min-height: 1.9rem;
  padding: 0.2rem 0.5rem;
  border: 1px solid transparent;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.mode-chip:hover:not(.active) {
  color: var(--ink);
}

.mode-chip.active {
  background: var(--surface-3);
  border-color: var(--border-strong);
  color: var(--ink);
  font-weight: 600;
}

.swatch-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.35rem;
  padding: 0.2rem 0.15rem;
}

.color-swatch {
  width: 1.375rem;
  height: 1.375rem;
  min-height: 1.375rem;
  padding: 0;
  border: 1px solid rgba(255, 255, 255, 0.32);
  border-radius: 50%;
  cursor: pointer;
  transition: transform var(--motion-duration) var(--motion-easing);
}

.color-swatch:hover {
  transform: scale(1.08);
}

.color-swatch.active {
  outline: 2px solid #F2F3F5;
  outline-offset: 2px;
}

.composer-error {
  margin: 0;
  padding: 0 0.25rem;
  color: var(--danger);
  font-size: var(--text-micro, 0.75rem);
}

.style-trigger:focus-visible,
.send-btn:focus-visible,
.login-btn:focus-visible,
.mode-chip:focus-visible,
.color-swatch:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}
</style>
