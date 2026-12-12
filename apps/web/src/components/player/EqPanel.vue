<script setup lang="ts">
import { ref } from 'vue'
import { UiAccordion, UiButton, UiSlider, UiSwitch } from '@/components/ui'
import {
  AUDIO_EFFECT_PRESETS,
  EQ_FREQUENCIES,
  type NamedAudioEffectsPreset,
} from '@/playback/AudioEffectsChain'
import type { AudioEffectsConfig } from '@contracts/player'

const props = defineProps<{
  modelValue: AudioEffectsConfig
}>()

const emit = defineEmits<{
  'update:modelValue': [patch: Partial<AudioEffectsConfig>]
}>()

const PRESET_OPTIONS: ReadonlyArray<{ id: NamedAudioEffectsPreset; label: string }> = [
  { id: 'flat', label: '原声' },
  { id: 'vocal', label: '人声' },
  { id: 'live', label: '现场' },
  { id: 'pop', label: '流行' },
  { id: 'rock', label: '摇滚' },
  { id: 'bass', label: '低音' },
  { id: 'edm', label: '电子' },
]

const eqOpen = ref(false)

function formatFrequency(hz: number): string {
  return hz >= 1000 ? `${hz / 1000}k` : String(hz)
}

function formatDb(value: number): string {
  const rounded = Math.round(value * 10) / 10
  const normalized = Object.is(rounded, -0) || rounded === 0 ? 0 : rounded
  const prefix = normalized > 0 ? '+' : ''
  return `${prefix}${normalized.toFixed(1)} dB`
}

function bandValue(index: number): number {
  const value = props.modelValue.bands[index]
  return typeof value === 'number' && Number.isFinite(value) ? value : 0
}

function toggleEnabled(enabled: boolean) {
  emit('update:modelValue', { enabled })
}

function selectPreset(preset: NamedAudioEffectsPreset) {
  const def = AUDIO_EFFECT_PRESETS[preset]
  emit('update:modelValue', {
    preset,
    bands: [...def.bands],
    bassBoost: def.bassBoost,
    stereoWidth: def.stereoWidth,
    reverb: def.reverb,
  })
}

function resetEffects() {
  selectPreset('flat')
}

function updateMacro(field: 'bassBoost' | 'stereoWidth' | 'reverb', value: number) {
  emit('update:modelValue', { [field]: value })
}

function updateBand(index: number, value: number) {
  const next = EQ_FREQUENCIES.map((_, i) => (i === index ? value : bandValue(i)))
  emit('update:modelValue', { preset: 'custom', bands: next })
}
</script>

<template>
  <section class="eq-panel" aria-label="音效增强">
    <header class="eq-header">
      <div class="eq-title-group">
        <h3 class="eq-title">音效增强</h3>
        <span v-if="modelValue.preset === 'custom'" class="custom-badge">自定义</span>
      </div>
      <div class="eq-actions">
        <UiButton class="reset-button" @click="resetEffects">重置</UiButton>
        <UiSwitch
          :model-value="modelValue.enabled"
          aria-label="启用音效增强"
          @update:model-value="toggleEnabled"
        />
      </div>
    </header>

    <div class="eq-body" :class="{ 'is-bypassed': !modelValue.enabled }">
      <div class="preset-grid" role="group" aria-label="音效预设">
        <button
          v-for="item in PRESET_OPTIONS"
          :key="item.id"
          type="button"
          class="preset-chip"
          :class="{ active: modelValue.preset === item.id }"
          :aria-pressed="modelValue.preset === item.id"
          @click="selectPreset(item.id)"
        >
          {{ item.label }}
        </button>
      </div>

      <div class="macro-list">
        <div class="macro-item">
          <div class="slider-header">
            <span class="slider-label">低音增强</span>
            <span class="slider-value">{{ Math.round(modelValue.bassBoost) }}%</span>
          </div>
          <UiSlider
            :model-value="modelValue.bassBoost"
            :min="0"
            :max="100"
            :step="1"
            aria-label="低音增强"
            @update:model-value="updateMacro('bassBoost', $event)"
          />
        </div>

        <div class="macro-item">
          <div class="slider-header">
            <span class="slider-label">立体声场</span>
            <span class="slider-value">{{ Math.round(modelValue.stereoWidth) }}%</span>
          </div>
          <UiSlider
            :model-value="modelValue.stereoWidth"
            :min="0"
            :max="200"
            :step="5"
            aria-label="立体声场"
            @update:model-value="updateMacro('stereoWidth', $event)"
          />
        </div>

        <div class="macro-item">
          <div class="slider-header">
            <span class="slider-label">空间混响</span>
            <span class="slider-value">{{ Math.round(modelValue.reverb) }}%</span>
          </div>
          <UiSlider
            :model-value="modelValue.reverb"
            :min="0"
            :max="100"
            :step="1"
            aria-label="空间混响"
            @update:model-value="updateMacro('reverb', $event)"
          />
        </div>
      </div>

      <UiAccordion class="bands-accordion" label="十段均衡器" :open="eqOpen" @toggle="eqOpen = $event">
        <div class="band-list">
          <div v-for="(freq, index) in EQ_FREQUENCIES" :key="freq" class="band-row">
            <span class="band-freq">{{ formatFrequency(freq) }} Hz</span>
            <UiSlider
              class="band-slider"
              :model-value="bandValue(index)"
              :min="-12"
              :max="12"
              :step="0.5"
              :aria-label="`${formatFrequency(freq)} Hz 均衡增益`"
              @update:model-value="updateBand(index, $event)"
            />
            <span class="band-gain">{{ formatDb(bandValue(index)) }}</span>
          </div>
        </div>
      </UiAccordion>
    </div>
  </section>
</template>

<style scoped>
.eq-panel {
  display: grid;
  gap: 1rem;
  color: var(--ink);
}

.eq-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  padding-bottom: 0.75rem;
  border-bottom: 1px solid var(--line);
}

.eq-title-group {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  min-width: 0;
}

.eq-title {
  margin: 0;
  font-size: 0.9rem;
  font-weight: 600;
}

.custom-badge {
  display: inline-flex;
  align-items: center;
  padding: 0.1rem 0.45rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, 0.25rem);
  background: var(--soft);
  color: var(--muted);
  font-size: 0.7rem;
  line-height: 1.4;
}

.eq-actions {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  flex-shrink: 0;
}

.reset-button {
  min-height: 2.5rem;
  padding: 0.3rem 0.7rem;
  font-size: 0.78rem;
}

.eq-body {
  display: grid;
  gap: 1rem;
  transition: opacity var(--motion-duration, 0.15s) var(--motion-easing, ease);
}

.eq-body.is-bypassed {
  opacity: 0.62;
}

.preset-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 0.4rem;
}

.preset-chip {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2.5rem;
  padding: 0.35rem 0.5rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, 0.25rem);
  background: var(--surface);
  color: var(--muted);
  font: inherit;
  font-size: 0.78rem;
  cursor: pointer;
  transition:
    background var(--motion-duration, 0.15s) var(--motion-easing, ease),
    color var(--motion-duration, 0.15s) var(--motion-easing, ease),
    border-color var(--motion-duration, 0.15s) var(--motion-easing, ease);
}

.preset-chip:hover {
  background: var(--soft);
  color: var(--ink);
}

.preset-chip.active {
  background: var(--ink);
  border-color: var(--ink);
  color: var(--surface);
}

.preset-chip:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.macro-list {
  display: grid;
  gap: 0.5rem;
  padding-top: 0.25rem;
}

.macro-item {
  display: grid;
  gap: 0.15rem;
}

.slider-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  font-size: 0.8rem;
}

.slider-label {
  color: var(--ink);
}

.slider-value {
  color: var(--muted);
  font-size: 0.75rem;
  font-variant-numeric: tabular-nums;
}

.bands-accordion {
  border-top: 1px solid var(--line);
  padding-top: 0.25rem;
  font-size: 0.82rem;
}

.band-list {
  display: grid;
  gap: 0.35rem;
}

.band-row {
  display: grid;
  grid-template-columns: 3.4rem minmax(0, 1fr) 4.1rem;
  align-items: center;
  gap: 0.5rem;
}

.band-freq {
  color: var(--muted);
  font-size: 0.74rem;
  font-variant-numeric: tabular-nums;
}

.band-slider {
  min-width: 0;
}

.band-gain {
  text-align: right;
  color: var(--ink);
  font-size: 0.74rem;
  font-variant-numeric: tabular-nums;
}
</style>
