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
  gap: 0.45rem;
  min-width: 0;
}

.danmaku-composer.is-inline {
  width: min(100%, 24rem);
  --ink: #f5f5f5;
  --muted: rgba(255, 255, 255, 0.72);
  --line: rgba(255, 255, 255, 0.22);
  --surface: #141414;
  --soft: rgba(16, 16, 16, 0.74);
  --focus: rgba(255, 255, 255, 0.8);
  color: #f5f5f5;
}

.danmaku-composer.is-inline .composer-bar,
.danmaku-composer.is-inline .login-gate {
  background: rgba(14, 14, 14, 0.72);
  border: 0;
  border-bottom: 1px solid rgba(255, 255, 255, 0.22);
  border-radius: var(--ui-radius, 0.25rem);
  color: #f5f5f5;
  backdrop-filter: blur(8px);
}

.danmaku-composer.is-inline .composer-input::placeholder {
  color: rgba(255, 255, 255, 0.62);
}

.danmaku-composer.is-inline .send-btn {
  border: 0;
  background: transparent;
  color: #ffffff;
  padding: 0.2rem 0.5rem;
}

.danmaku-composer.is-inline .send-btn:hover:not(:disabled) {
  background: rgba(255, 255, 255, 0.14);
}

.danmaku-composer.is-inline .send-btn:disabled {
  background: transparent;
  color: rgba(255, 255, 255, 0.42);
  opacity: 1;
}

.login-gate {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.65rem;
  min-height: 2.5rem;
  padding: 0.25rem 0.65rem;
  border: 1px solid var(--line, #ffffff28);
  border-radius: var(--ui-radius, 0.25rem);
  background: var(--soft, #ffffff12);
  font-size: 0.78rem;
  color: var(--muted, #b4b4b4);
}

.login-btn {
  min-height: 2rem;
  padding: 0.2rem 0.65rem;
  border: 1px solid var(--line, #ffffff38);
  border-radius: var(--ui-radius, 0.25rem);
  background: var(--surface, #191919);
  color: var(--ink, #f5f5f5);
  font: inherit;
  font-size: 0.74rem;
  cursor: pointer;
}

.composer-bar {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  min-height: 2.5rem;
  padding: 0.15rem 0.25rem 0.15rem 0.4rem;
  border: 1px solid var(--line, #ffffff2a);
  border-radius: var(--ui-radius, 0.25rem);
  background: var(--soft, #111111cc);
  transition: border-color var(--motion-duration, 0.15s) var(--motion-easing, ease);
}

.danmaku-composer.is-focused .composer-bar {
  border-color: var(--focus, #ffffffaa);
}

.style-trigger {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 2rem;
  min-height: 2rem;
  padding: 0.2rem;
  border: 0;
  border-radius: var(--ui-radius, 0.25rem);
  background: transparent;
  color: var(--ink, #f5f5f5);
  cursor: pointer;
}

.style-trigger:hover {
  background: #ffffff18;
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
  border: 1px solid #000a;
}

.composer-input {
  flex: 1;
  min-width: 0;
  min-height: 2rem;
  padding: 0.2rem 0.35rem;
  border: 0;
  background: transparent;
  color: var(--ink, #f5f5f5);
  font: inherit;
  font-size: 0.78rem;
}

.composer-input::placeholder {
  color: var(--muted, #b4b4b4);
}

.composer-input:focus {
  outline: none;
}

.char-count {
  color: var(--muted, #b4b4b4);
  font-size: 0.68rem;
  font-variant-numeric: tabular-nums;
  flex-shrink: 0;
}

.send-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.25rem;
  min-height: 2rem;
  padding: 0.2rem 0.65rem;
  border: 1px solid var(--ink, #f5f5f5);
  border-radius: var(--ui-radius, 0.25rem);
  background: var(--ink, #f5f5f5);
  color: var(--surface, #161616);
  font: inherit;
  font-size: 0.74rem;
  font-weight: 550;
  cursor: pointer;
  flex-shrink: 0;
}

.send-btn:disabled {
  opacity: 0.4;
  cursor: default;
}

.send-btn svg {
  width: 0.85rem;
  height: 0.85rem;
}

.style-controls {
  display: grid;
  gap: 0.5rem;
}

.style-controls.is-popover {
  position: absolute;
  left: 0;
  bottom: calc(100% + 0.5rem);
  z-index: 8;
  width: 15.5rem;
  padding: 0.65rem;
  border: 1px solid #ffffff2a;
  border-radius: var(--ui-radius, 0.25rem);
  background: #141414f2;
  color: #f5f5f5;
}

.mode-row {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 0.3rem;
}

.mode-chip {
  min-height: 2rem;
  padding: 0.2rem 0.45rem;
  border: 1px solid var(--line, #ffffff28);
  border-radius: var(--ui-radius, 0.25rem);
  background: transparent;
  color: var(--muted, #b4b4b4);
  font: inherit;
  font-size: 0.74rem;
  cursor: pointer;
}

.mode-chip.active {
  background: var(--ink, #f5f5f5);
  border-color: var(--ink, #f5f5f5);
  color: var(--surface, #161616);
}

.swatch-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.3rem;
}

.color-swatch {
  width: 1.35rem;
  height: 1.35rem;
  min-height: 1.35rem;
  padding: 0;
  border: 1px solid #ffffff55;
  border-radius: 50%;
  cursor: pointer;
}

.color-swatch.active {
  outline: 2px solid #fff;
  outline-offset: 2px;
}

.composer-error {
  margin: 0;
  color: #f08a80;
  font-size: 0.74rem;
}
</style>
