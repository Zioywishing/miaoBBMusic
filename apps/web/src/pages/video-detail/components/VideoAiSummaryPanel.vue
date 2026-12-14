<script setup lang="ts">
import { UiAccordion, UiSkeleton } from '@/components/ui'
import type { VideoAiSummaryPanelStatus } from '@/pages/video-detail/types'
import type { VideoAiSummary } from '@/types/app'

defineProps<{
  open: boolean
  status: VideoAiSummaryPanelStatus
  data: VideoAiSummary | null
  errorMessage?: string | null
}>()

const emit = defineEmits<{
  toggle: [open: boolean]
  retry: []
  seek: [ms: number]
}>()

function formatTimestampSec(rawSec: number): string {
  const total = Math.max(0, Math.floor(Number.isFinite(rawSec) ? rawSec : 0))
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const seconds = total % 60
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
  }
  return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
}

function handleSeek(timestampSec: number) {
  const safeSec = Math.max(0, Math.floor(Number.isFinite(timestampSec) ? timestampSec : 0))
  emit('seek', safeSec * 1000)
}
</script>

<template>
  <UiAccordion
    class="ai-summary-accordion"
    label="AI 视频总结"
    :open="open"
    data-testid="ai-summary-accordion"
    @toggle="emit('toggle', $event)"
  >
    <div v-if="open" class="ai-summary-body">
      <div
        v-if="status === 'loading' || status === 'idle'"
        class="ai-summary-loading"
        aria-busy="true"
        data-testid="ai-summary-loading"
      >
        <UiSkeleton :lines="3" label="正在加载 AI 视频总结" />
      </div>

      <div
        v-else-if="status === 'available' && data"
        class="ai-summary-content"
        data-testid="ai-summary-content"
      >
        <p v-if="data.summary" class="ai-summary-lead">{{ data.summary }}</p>

        <div
          v-if="data.outline.length > 0"
          class="ai-summary-outline"
          :class="{ 'has-lead': Boolean(data.summary) }"
        >
          <section
            v-for="(section, sIdx) in data.outline"
            :key="`${sIdx}-${section.timestamp}`"
            class="ai-outline-section"
          >
            <div class="ai-outline-head">
              <button
                type="button"
                class="ai-ts-btn"
                :aria-label="`跳转到 ${formatTimestampSec(section.timestamp)}`"
                data-testid="ai-summary-ts-btn"
                @click="handleSeek(section.timestamp)"
              >
                {{ formatTimestampSec(section.timestamp) }}
              </button>
              <h3 class="ai-outline-title">{{ section.title }}</h3>
            </div>

            <ul v-if="section.partOutline.length > 0" class="ai-outline-points">
              <li
                v-for="(point, pIdx) in section.partOutline"
                :key="`${sIdx}-${pIdx}-${point.timestamp}`"
                class="ai-outline-point"
              >
                <button
                  type="button"
                  class="ai-ts-btn is-sub"
                  :aria-label="`跳转到 ${formatTimestampSec(point.timestamp)}`"
                  data-testid="ai-summary-ts-btn"
                  @click="handleSeek(point.timestamp)"
                >
                  {{ formatTimestampSec(point.timestamp) }}
                </button>
                <span class="ai-point-text">{{ point.content }}</span>
              </li>
            </ul>
          </section>
        </div>
      </div>

      <p
        v-else-if="status === 'empty'"
        class="ai-summary-empty"
        data-testid="ai-summary-empty"
      >
        该视频暂未生成 AI 总结
      </p>

      <p
        v-else-if="status === 'unsupported'"
        class="ai-summary-empty"
        data-testid="ai-summary-empty"
      >
        当前视频暂不支持 AI 总结
      </p>

      <div
        v-else-if="status === 'error'"
        class="ai-summary-error"
        role="alert"
        data-testid="ai-summary-error"
      >
        <span class="ai-error-text">{{ errorMessage || 'AI 视频总结加载失败，请稍后重试。' }}</span>
        <button
          type="button"
          class="ai-retry-btn"
          data-testid="ai-summary-retry-btn"
          @click="emit('retry')"
        >
          重试
        </button>
      </div>
    </div>
  </UiAccordion>
</template>

<style scoped>
.ai-summary-accordion {
  display: block;
  margin: 0.65rem 0 0;
  padding: 0.2rem 1rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  box-shadow: var(--shadow-sm);
  font-size: var(--text-body, 0.875rem);
  min-width: 0;
  transition: border-color var(--motion-duration) var(--motion-easing);
}

.ai-summary-accordion:hover {
  border-color: var(--border-strong);
}

.ai-summary-accordion :deep(.ui-accordion-trigger) {
  align-items: center;
  min-height: 2.75rem;
  padding: 0.55rem 0;
  gap: 0.85rem;
  color: var(--ink-secondary);
  font-size: 0.84rem;
  font-weight: 450;
  line-height: 1.5;
  white-space: normal;
  overflow-wrap: anywhere;
}

.ai-summary-accordion :deep(.ui-accordion-trigger:hover) {
  background: transparent;
  color: var(--ink);
}

.ai-summary-accordion :deep(.ui-accordion-trigger::after) {
  content: '展开';
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--muted);
  flex-shrink: 0;
}

.ai-summary-accordion :deep(.ui-accordion-trigger[aria-expanded="true"]::after) {
  content: '收起';
}

.ai-summary-body {
  padding-bottom: 0.85rem;
  min-width: 0;
}

.ai-summary-loading {
  padding-top: 0.2rem;
}

.ai-summary-content {
  min-width: 0;
}

.ai-summary-lead {
  margin: 0.15rem 0 0;
  font-size: var(--text-body, 0.875rem);
  line-height: 1.65;
  color: var(--ink-secondary);
  overflow-wrap: anywhere;
}

.ai-summary-outline {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
}

.ai-summary-outline.has-lead {
  margin-top: 0.85rem;
  padding-top: 0.75rem;
  border-top: 1px solid var(--border-subtle);
}

.ai-outline-section {
  padding: 0.65rem 0;
  border-bottom: 1px solid var(--border-subtle);
  min-width: 0;
}

.ai-outline-section:first-child {
  padding-top: 0;
}

.ai-outline-section:last-child {
  padding-bottom: 0;
  border-bottom: 0;
}

.ai-outline-head {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  align-items: start;
  gap: 0.55rem;
  min-width: 0;
}

.ai-outline-title {
  margin: 0;
  font-size: 0.85rem;
  font-weight: 600;
  line-height: 1.45;
  color: var(--ink);
  overflow-wrap: anywhere;
  min-width: 0;
}

.ai-outline-points {
  list-style: none;
  margin: 0.45rem 0 0;
  padding: 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.4rem;
  min-width: 0;
}

.ai-outline-point {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  align-items: start;
  gap: 0.5rem;
  min-width: 0;
}

.ai-point-text {
  font-size: 0.8125rem;
  line-height: 1.55;
  color: var(--ink-secondary);
  overflow-wrap: anywhere;
  min-width: 0;
}

.ai-ts-btn {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 1.625rem;
  padding: 0.1rem 0.45rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-2);
  color: var(--accent-ink);
  font-family: var(--font-mono);
  font-size: var(--text-micro, 0.75rem);
  font-weight: 550;
  font-variant-numeric: tabular-nums;
  line-height: 1.25;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing);
}

.ai-ts-btn:hover {
  background: var(--accent-soft);
  border-color: var(--accent-border);
}

.ai-ts-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.ai-ts-btn.is-sub {
  border-color: transparent;
}

.ai-ts-btn.is-sub:hover {
  border-color: var(--accent-border);
}

.ai-summary-empty {
  margin: 0.15rem 0 0;
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.55;
  color: var(--muted);
}

.ai-summary-error {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  margin-top: 0.15rem;
  min-width: 0;
}

.ai-error-text {
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.5;
  color: var(--muted);
  overflow-wrap: anywhere;
  min-width: 0;
}

.ai-retry-btn {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2rem;
  padding: 0 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: 0.78rem;
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing);
}

.ai-retry-btn:hover {
  background: var(--surface-hover);
  border-color: var(--border-strong);
}

@media (max-width: 600px), (pointer: coarse) {
  .ai-ts-btn::after {
    content: '';
    position: absolute;
    inset: -0.55rem -0.35rem;
  }

  .ai-retry-btn {
    min-height: 2.75rem;
    padding: 0 0.9rem;
  }
}
</style>
