<script setup lang="ts">
import { computed } from 'vue'
import { Headphones } from '@lucide/vue'

const props = withDefaults(
  defineProps<{
    active: boolean
    backgroundHidden?: boolean
    playing: boolean
    title: string
    authorName: string
    posterUrl?: string
    activeCueText?: string
    secondaryCueText?: string
    loopActive?: boolean
    sleepLabel?: string | null
    vocalActive?: boolean
  }>(),
  {
    backgroundHidden: false,
    posterUrl: '',
    activeCueText: '',
    secondaryCueText: '',
    loopActive: false,
    sleepLabel: null,
    vocalActive: false,
  },
)

const emit = defineEmits<{
  exit: []
}>()

const metaLine = computed(() => {
  const parts: string[] = []
  if (props.authorName) parts.push(props.authorName)
  parts.push(props.playing ? '纯听模式' : '纯听 · 已暂停')
  if (props.vocalActive) parts.push('已启用音效插件')
  if (props.sleepLabel) parts.push(`定时 ${props.sleepLabel}`)
  if (props.loopActive) parts.push('A-B 循环')
  return parts.join(' · ')
})
</script>

<template>
  <Transition name="fade">
    <section
      v-if="active && !backgroundHidden"
      class="audio-focus-stage"
      aria-label="纯听省电模式"
    >
      <div
        v-if="posterUrl"
        class="focus-backdrop"
        aria-hidden="true"
        :style="{ backgroundImage: `url(${posterUrl})` }"
      />

      <div class="focus-body">
        <div class="focus-header">
          <div class="focus-cover">
            <img v-if="posterUrl" :src="posterUrl" alt="" aria-hidden="true" />
            <Headphones v-else class="focus-cover-icon" aria-hidden="true" />
          </div>

          <div class="focus-meta">
            <h2 class="focus-title">{{ title }}</h2>
            <p class="focus-sub">{{ metaLine }}</p>
            <button
              type="button"
              class="focus-exit-btn"
              aria-label="返回视频"
              @pointerdown.stop
              @pointerup.stop
              @click.stop="emit('exit')"
            >
              返回视频
            </button>
          </div>
        </div>

        <div v-if="activeCueText" class="focus-lyric-wrap" aria-live="off">
          <Transition name="fade" mode="out-in">
            <div :key="`${activeCueText}::${secondaryCueText}`" class="focus-lyric-group">
              <p class="focus-lyric">{{ activeCueText }}</p>
              <p
                v-if="secondaryCueText"
                class="focus-lyric-secondary"
                data-testid="focus-lyric-secondary"
              >
                {{ secondaryCueText }}
              </p>
            </div>
          </Transition>
        </div>
      </div>
    </section>
  </Transition>
</template>

<style scoped>
.audio-focus-stage {
  position: absolute;
  inset: 0;
  z-index: 1;
  display: grid;
  place-items: center;
  overflow: hidden;
  background: #0E0F12;
  color: #F2F3F5;
  pointer-events: none;
}

/* Mobile GPU-safe static blurred backdrop (zero rAF, strict containment) */
.focus-backdrop {
  position: absolute;
  inset: -12%;
  background-size: cover;
  background-position: center;
  filter: blur(28px) saturate(0.18) brightness(0.24);
  opacity: 0.86;
  transform: scale(1.06);
  contain: strict;
  pointer-events: none;
}

.focus-body {
  position: relative;
  z-index: 1;
  display: grid;
  justify-items: center;
  align-content: center;
  gap: 1rem;
  width: 100%;
  max-width: 40rem;
  padding: 2.5rem 1.5rem 4.75rem;
  text-align: center;
}

.focus-header {
  display: grid;
  justify-items: center;
  gap: 1rem;
  width: 100%;
}

.focus-cover {
  display: grid;
  place-items: center;
  width: min(17.5rem, 46vw);
  aspect-ratio: 16 / 9;
  overflow: hidden;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: var(--radius-lg, 16px);
  background: rgba(255, 255, 255, 0.06);
  box-shadow: 0 20px 48px rgba(0, 0, 0, 0.56);
}

.focus-cover img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.focus-cover-icon {
  width: 2rem;
  height: 2rem;
  color: rgba(242, 243, 245, 0.48);
}

.focus-meta {
  display: grid;
  justify-items: center;
  gap: 0.375rem;
  min-width: 0;
  max-width: 34rem;
}

.focus-title {
  margin: 0;
  font-size: 1.0625rem;
  font-weight: 600;
  line-height: 1.38;
  letter-spacing: -0.015em;
  color: #F2F3F5;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
}

.focus-sub {
  margin: 0;
  font-size: var(--text-meta, 0.8125rem);
  color: rgba(242, 243, 245, 0.66);
  font-variant-numeric: tabular-nums;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 100%;
}

/* Explicitly clickable pill exit action over pointer-events: none stage */
.focus-exit-btn {
  pointer-events: auto;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2.25rem;
  padding: 0.35rem 1rem;
  margin-top: 0.35rem;
  border: 1px solid rgba(255, 255, 255, 0.16);
  border-radius: var(--radius-pill, 999px);
  background: rgba(255, 255, 255, 0.1);
  color: rgba(242, 243, 245, 0.92);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.focus-exit-btn:hover {
  background: rgba(255, 255, 255, 0.18);
  border-color: rgba(255, 255, 255, 0.28);
  color: #FFFFFF;
}

.focus-exit-btn:active {
  opacity: 0.78;
}

.focus-exit-btn:focus-visible {
  outline: 2px solid rgba(255, 255, 255, 0.8);
  outline-offset: 2px;
}

.focus-lyric-wrap {
  width: min(36rem, 90%);
  min-height: 2rem;
  display: grid;
  place-items: center;
}

.focus-lyric-group {
  display: grid;
  justify-items: center;
  gap: 0.3rem;
}

.focus-lyric {
  margin: 0;
  font-size: 1.0625rem;
  font-weight: 500;
  line-height: 1.5;
  color: #F2F3F5;
  text-wrap: balance;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
}

.focus-lyric-secondary {
  margin: 0;
  font-size: 0.875rem;
  font-weight: 400;
  line-height: 1.48;
  color: rgba(242, 243, 245, 0.68);
  text-wrap: balance;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
}

@media (pointer: coarse), (max-width: 600px) {
  .focus-exit-btn {
    min-height: 2.75rem;
  }
}

@container player (max-height: 460px) {
  .focus-body {
    gap: 0.6rem;
    padding: 2rem 1.25rem 4rem;
  }

  .focus-cover {
    width: min(11.5rem, 36vw);
    border-radius: var(--radius-md, 12px);
  }

  .focus-title {
    font-size: 0.9375rem;
    -webkit-line-clamp: 1;
  }

  .focus-lyric {
    font-size: 0.9375rem;
  }
}

@container player (max-width: 520px) {
  .focus-body {
    gap: 0.5rem;
    padding: 1.75rem 1rem 3.85rem;
  }

  .focus-header {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.75rem;
    text-align: left;
  }

  .focus-cover {
    width: 5.5rem;
    border-radius: var(--radius-sm, 10px);
    flex-shrink: 0;
  }

  .focus-meta {
    justify-items: start;
    text-align: left;
  }

  .focus-exit-btn {
    min-height: 2rem;
    padding: 0.25rem 0.75rem;
    margin-top: 0.15rem;
    font-size: var(--text-micro, 0.75rem);
  }

  .focus-title {
    font-size: 0.875rem;
    -webkit-line-clamp: 1;
  }

  .focus-sub {
    font-size: var(--text-micro, 0.75rem);
  }

  .focus-lyric-wrap {
    min-height: 1.4rem;
  }

  .focus-lyric {
    font-size: 0.875rem;
    -webkit-line-clamp: 1;
  }

  .focus-lyric-secondary {
    font-size: var(--text-micro, 0.75rem);
    -webkit-line-clamp: 1;
  }
}

@media (prefers-reduced-motion: reduce) {
  .focus-backdrop {
    display: none;
  }
}
</style>
