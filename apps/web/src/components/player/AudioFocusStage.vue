<script setup lang="ts">
import { computed } from 'vue'
import { Music2 } from '@lucide/vue'

const props = withDefaults(
  defineProps<{
    active: boolean
    backgroundHidden?: boolean
    playing: boolean
    title: string
    authorName: string
    posterUrl?: string
    activeCueText?: string
    loopActive?: boolean
    sleepLabel?: string | null
    vocalActive?: boolean
  }>(),
  {
    backgroundHidden: false,
    posterUrl: '',
    activeCueText: '',
    loopActive: false,
    sleepLabel: null,
    vocalActive: false,
  },
)

const metaLine = computed(() => {
  const parts: string[] = []
  if (props.authorName) parts.push(props.authorName)
  parts.push(props.playing ? '纯听模式' : '纯听 · 已暂停')
  if (props.vocalActive) parts.push('人声处理')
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
            <Music2 v-else class="focus-cover-icon" aria-hidden="true" />
          </div>

          <div class="focus-meta">
            <h2 class="focus-title">{{ title }}</h2>
            <p class="focus-sub">{{ metaLine }}</p>
          </div>
        </div>

        <div v-if="activeCueText" class="focus-lyric-wrap" aria-live="off">
          <Transition name="fade" mode="out-in">
            <p :key="activeCueText" class="focus-lyric">{{ activeCueText }}</p>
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
  background: #0e0e0e;
  color: #f5f5f5;
  pointer-events: none;
}

/* UXO #7: Mobile GPU-safe static blurred backdrop (zero rAF, strict containment) */
.focus-backdrop {
  position: absolute;
  inset: -12%;
  background-size: cover;
  background-position: center;
  filter: blur(28px) saturate(0.14) brightness(0.24);
  opacity: 0.85;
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
  gap: 1.05rem;
  width: 100%;
  max-width: 40rem;
  padding: 3.25rem 1.5rem 5.25rem;
  text-align: center;
}

.focus-header {
  display: grid;
  justify-items: center;
  gap: 0.9rem;
  width: 100%;
}

.focus-cover {
  display: grid;
  place-items: center;
  width: min(17.5rem, 46vw);
  aspect-ratio: 16 / 9;
  overflow: hidden;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: 0.25rem;
  background: rgba(255, 255, 255, 0.06);
}

.focus-cover img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.focus-cover-icon {
  width: 2rem;
  height: 2rem;
  color: rgba(255, 255, 255, 0.45);
}

.focus-meta {
  display: grid;
  gap: 0.35rem;
  min-width: 0;
  max-width: 34rem;
}

.focus-title {
  margin: 0;
  font-size: 1rem;
  font-weight: 550;
  line-height: 1.4;
  color: #f5f5f5;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
}

.focus-sub {
  margin: 0;
  font-size: 0.76rem;
  color: rgba(255, 255, 255, 0.64);
  font-variant-numeric: tabular-nums;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.focus-lyric-wrap {
  width: min(36rem, 90%);
  min-height: 2.2rem;
  display: grid;
  place-items: center;
}

.focus-lyric {
  margin: 0;
  font-size: 1.05rem;
  font-weight: 500;
  line-height: 1.5;
  color: #ffffff;
  text-wrap: balance;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
}

@container player (max-height: 460px) {
  .focus-body {
    gap: 0.65rem;
    padding: 2.75rem 1.25rem 4.25rem;
  }

  .focus-cover {
    width: min(11.5rem, 36vw);
  }

  .focus-title {
    font-size: 0.9rem;
    -webkit-line-clamp: 1;
  }

  .focus-lyric {
    font-size: 0.92rem;
  }
}

@container player (max-width: 520px) {
  .focus-body {
    gap: 0.55rem;
    padding: 2.5rem 1rem 3.85rem;
  }

  .focus-header {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.75rem;
    text-align: left;
  }

  .focus-cover {
    width: 5.25rem;
    flex-shrink: 0;
  }

  .focus-meta {
    text-align: left;
  }

  .focus-title {
    font-size: 0.84rem;
    -webkit-line-clamp: 1;
  }

  .focus-sub {
    font-size: 0.72rem;
  }

  .focus-lyric-wrap {
    min-height: 1.5rem;
  }

  .focus-lyric {
    font-size: 0.82rem;
    -webkit-line-clamp: 1;
  }
}

@media (prefers-reduced-motion: reduce) {
  .focus-backdrop {
    display: none;
  }
}
</style>
