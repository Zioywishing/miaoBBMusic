<script setup lang="ts">
import DanmakuComposer from '@/components/player/DanmakuComposer.vue'
import { UiSegmented, UiSlider, UiSwitch } from '@/components/ui'
import type { DanmakuMode, DanmakuSettings } from '@/types/danmaku'

withDefaults(
  defineProps<{
    modelValue: DanmakuSettings
    count?: number
    showComposer?: boolean
    authenticated?: boolean
    sending?: boolean
    error?: string
    restoreDraft?: { token: number; text: string } | null
  }>(),
  {
    count: 0,
    showComposer: false,
    authenticated: true,
    sending: false,
    error: '',
    restoreDraft: null,
  },
)

const emit = defineEmits<{
  'update:modelValue': [patch: Partial<DanmakuSettings>]
  sendDanmaku: [payload: { text: string; color: string; mode: DanmakuMode }]
  composerFocusChange: [focused: boolean]
  login: []
}>()

const AREA_OPTIONS = [
  { value: 0.25, label: '1/4' },
  { value: 0.5, label: '1/2' },
  { value: 0.75, label: '3/4' },
  { value: 1, label: '全屏' },
]

function update(patch: Partial<DanmakuSettings>) {
  emit('update:modelValue', patch)
}
</script>

<template>
  <section class="danmaku-panel" aria-label="弹幕设置">
    <header class="panel-header">
      <div class="title-group">
        <h3 class="panel-title">弹幕显示</h3>
        <span class="count-badge">共 {{ count }} 条弹幕</span>
      </div>
      <UiSwitch
        :model-value="modelValue.enabled"
        aria-label="开启弹幕"
        @update:model-value="update({ enabled: $event })"
      />
    </header>

    <div v-if="showComposer" class="composer-slot">
      <DanmakuComposer
        variant="panel"
        :authenticated="authenticated"
        :sending="sending"
        :error="error"
        :restore-draft="restoreDraft"
        @send="emit('sendDanmaku', $event)"
        @focus-change="emit('composerFocusChange', $event)"
        @login="emit('login')"
      />
    </div>

    <div class="panel-body" :class="{ 'is-disabled': !modelValue.enabled }">
      <div class="control-card">
      <div class="control-block">
        <div class="control-header">
          <span>透明度</span>
          <span class="readout">{{ Math.round(modelValue.opacity * 100) }}%</span>
        </div>
        <UiSlider
          :model-value="modelValue.opacity"
          :min="0.2"
          :max="1"
          :step="0.05"
          aria-label="弹幕透明度"
          @update:model-value="update({ opacity: $event })"
        />
      </div>

      <div class="control-block">
        <div class="control-header">
          <span>显示区域</span>
        </div>
        <UiSegmented
          :model-value="modelValue.area"
          :items="AREA_OPTIONS"
          aria-label="弹幕显示区域"
          @update:model-value="update({ area: Number($event) })"
        />
      </div>

      <div class="control-block">
        <div class="control-header">
          <span>字号</span>
          <span class="readout">{{ Math.round(modelValue.fontSize) }}px</span>
        </div>
        <UiSlider
          :model-value="modelValue.fontSize"
          :min="14"
          :max="28"
          :step="1"
          aria-label="弹幕字号"
          @update:model-value="update({ fontSize: $event })"
        />
      </div>

      <div class="control-block">
        <div class="control-header">
          <span>速度</span>
          <span class="readout">{{ modelValue.speed.toFixed(1) }}×</span>
        </div>
        <UiSlider
          :model-value="modelValue.speed"
          :min="0.6"
          :max="1.6"
          :step="0.1"
          aria-label="弹幕速度"
          @update:model-value="update({ speed: Number($event.toFixed(1)) })"
        />
      </div>

      </div>

      <div class="block-list">
        <label class="toggle-row">
          <span>屏蔽顶部</span>
          <UiSwitch
            :model-value="modelValue.blockTop"
            aria-label="屏蔽顶部弹幕"
            @update:model-value="update({ blockTop: $event })"
          />
        </label>
        <label class="toggle-row">
          <span>屏蔽底部</span>
          <UiSwitch
            :model-value="modelValue.blockBottom"
            aria-label="屏蔽底部弹幕"
            @update:model-value="update({ blockBottom: $event })"
          />
        </label>
        <label class="toggle-row">
          <span>屏蔽滚动</span>
          <UiSwitch
            :model-value="modelValue.blockScroll"
            aria-label="屏蔽滚动弹幕"
            @update:model-value="update({ blockScroll: $event })"
          />
        </label>
        <label class="toggle-row">
          <span>防重叠</span>
          <UiSwitch
            :model-value="modelValue.preventOverlap ?? true"
            aria-label="弹幕防重叠"
            @update:model-value="update({ preventOverlap: $event })"
          />
        </label>
      </div>
    </div>
  </section>
</template>

<style scoped>
.danmaku-panel {
  display: grid;
  gap: 0.875rem;
  color: var(--ink);
}

.panel-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  padding: 0.5rem 0.875rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
}

.title-group {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  flex-wrap: wrap;
  min-width: 0;
}

.panel-title {
  margin: 0;
  font-size: var(--text-body, 0.875rem);
  font-weight: 600;
  color: var(--ink);
}

.count-badge {
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  font-variant-numeric: tabular-nums;
}

.composer-slot {
  display: grid;
}

.panel-body {
  display: grid;
  gap: 0.875rem;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.panel-body.is-disabled {
  opacity: 0.52;
}

.control-card {
  display: grid;
  gap: 0.75rem;
  padding: 0.875rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
}

.control-block {
  display: grid;
  gap: 0.35rem;
}

.control-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink-secondary);
}

.readout {
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  font-variant-numeric: tabular-nums;
}

.block-list {
  display: grid;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  overflow: hidden;
}

.toggle-row {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: space-between;
  min-height: 3rem;
  padding: 0.35rem 0.875rem;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink);
  cursor: pointer;
}

.toggle-row + .toggle-row::before {
  content: '';
  position: absolute;
  top: 0;
  left: 0.875rem;
  right: 0;
  height: 1px;
  background: var(--border-subtle);
}
</style>
