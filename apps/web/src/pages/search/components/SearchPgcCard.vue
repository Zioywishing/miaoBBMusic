<script setup lang="ts">
import { ref, watch } from 'vue'
import { Film } from '@lucide/vue'
import type { SearchPgcCardView } from '@/pages/search/types'

const props = defineProps<{
  item: SearchPgcCardView
}>()

const emit = defineEmits<{
  open: [seasonId: number]
}>()

const broken = ref(false)

watch(
  () => props.item.coverUrl,
  () => {
    broken.value = false
  },
)
</script>

<template>
  <button
    type="button"
    class="pgc-card"
    data-testid="search-pgc-card"
    @click="emit('open', item.seasonId)"
  >
    <span class="pgc-poster" aria-hidden="true">
      <img
        v-if="item.coverUrl && !broken"
        :src="item.coverUrl"
        alt=""
        loading="lazy"
        decoding="async"
        @error="broken = true"
      />
      <Film v-else class="pgc-poster-fallback" />
    </span>

    <span class="pgc-body">
      <span class="pgc-head">
        <strong class="pgc-title">{{ item.title }}</strong>
        <span v-if="item.score" class="pgc-score" data-testid="pgc-card-score">
          <span>{{ item.score }}</span>
          <span class="pgc-score-unit">分</span>
        </span>
      </span>

      <span v-if="item.metaLine" class="pgc-meta">{{ item.metaLine }}</span>

      <span v-if="item.indexShow || item.badge" class="pgc-status-row">
        <span v-if="item.indexShow" class="pgc-index-show">{{ item.indexShow }}</span>
        <span v-if="item.badge" class="pgc-badge">{{ item.badge }}</span>
      </span>

      <span v-if="item.desc" class="pgc-desc">{{ item.desc }}</span>
    </span>
  </button>
</template>

<style scoped>
.pgc-card {
  display: grid;
  grid-template-columns: 5.5rem minmax(0, 1fr);
  align-items: start;
  gap: 0.95rem;
  width: 100%;
  padding: 0.85rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm);
  color: var(--ink);
  cursor: pointer;
  text-align: left;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.pgc-card:hover {
  border-color: var(--border-strong);
  background: var(--surface-hover);
}

.pgc-card:active {
  opacity: 0.84;
}

.pgc-card:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.pgc-poster {
  position: relative;
  display: grid;
  place-items: center;
  width: 100%;
  aspect-ratio: 3 / 4;
  border-radius: var(--radius-sm, 10px);
  overflow: hidden;
  background: var(--surface-2);
  flex-shrink: 0;
}

.pgc-poster::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: inherit;
  box-shadow: inset 0 0 0 1px var(--border-inner);
  pointer-events: none;
}

.pgc-poster img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
  transition: transform 220ms var(--motion-easing);
}

.pgc-poster-fallback {
  width: 1.5rem;
  height: 1.5rem;
  color: var(--muted);
}

.pgc-body {
  display: grid;
  gap: 0.35rem;
  min-width: 0;
  align-content: start;
}

.pgc-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 0.5rem;
  min-width: 0;
}

.pgc-title {
  min-width: 0;
  font-size: var(--text-section, 0.9375rem);
  font-weight: 600;
  line-height: 1.4;
  color: var(--ink);
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.pgc-score {
  flex-shrink: 0;
  display: inline-flex;
  align-items: baseline;
  gap: 0.12rem;
  padding: 0.12rem 0.45rem;
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  color: var(--ink);
  font-size: var(--text-micro, 0.75rem);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  line-height: 1.35;
}

.pgc-score-unit {
  font-size: 0.6875rem;
  font-weight: 450;
  color: var(--muted);
}

.pgc-meta {
  font-size: var(--text-micro, 0.75rem);
  line-height: 1.45;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pgc-status-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 0.4rem;
  min-width: 0;
}

.pgc-index-show {
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: var(--ink-secondary);
  font-variant-numeric: tabular-nums;
}

.pgc-badge {
  padding: 0.08rem 0.4rem;
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  color: var(--muted);
  font-size: 0.6875rem;
  font-weight: 500;
  line-height: 1.35;
}

.pgc-desc {
  font-size: 0.78rem;
  line-height: 1.5;
  color: var(--muted);
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

@media (hover: hover) and (pointer: fine) {
  .pgc-card:hover .pgc-poster img {
    transform: scale(1.03);
  }
}

@media (max-width: 420px) {
  .pgc-card {
    grid-template-columns: 4.5rem minmax(0, 1fr);
    gap: 0.75rem;
    padding: 0.7rem;
  }

  .pgc-title {
    font-size: var(--text-body, 0.875rem);
  }

  .pgc-desc {
    -webkit-line-clamp: 1;
  }
}

@media (prefers-reduced-motion: reduce) {
  .pgc-card,
  .pgc-poster img {
    transition: none;
  }
  .pgc-card:hover .pgc-poster img {
    transform: none;
  }
}
</style>
