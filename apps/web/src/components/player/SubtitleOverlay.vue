<script setup lang="ts">
withDefaults(
  defineProps<{
    text: string
    visible?: boolean
    showControls?: boolean
    composerInlineVisible?: boolean
    compact?: boolean
  }>(),
  {
    visible: true,
    showControls: false,
    composerInlineVisible: false,
    compact: false,
  },
)
</script>

<template>
  <Transition name="fade">
    <div
      v-if="visible && text"
      class="subtitle-overlay"
      :class="{
        'is-lifted': showControls,
        'has-composer': showControls && composerInlineVisible,
        'is-compact': compact,
      }"
      aria-live="off"
      aria-hidden="true"
    >
      <span class="subtitle-pill">{{ text }}</span>
    </div>
  </Transition>
</template>

<style scoped>
.subtitle-overlay {
  position: absolute;
  left: 50%;
  bottom: 1.1rem;
  z-index: 2;
  display: flex;
  justify-content: center;
  width: min(88%, 40rem);
  pointer-events: none;
  transform: translate(-50%, var(--sub-lift, 0px));
  transition:
    transform var(--motion-duration, 0.16s) var(--motion-easing, ease),
    opacity var(--motion-duration, 0.16s) var(--motion-easing, ease);
}

.subtitle-overlay.is-lifted {
  --sub-lift: -5.5rem;
}

.subtitle-overlay.is-lifted.has-composer {
  --sub-lift: -8.25rem;
}

.subtitle-pill {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
  max-width: 100%;
  padding: 0.35rem 0.75rem;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: 0.25rem;
  background: rgba(12, 12, 12, 0.76);
  color: #ffffff;
  font-size: clamp(0.82rem, 1.8cqi, 1.05rem);
  line-height: 1.45;
  text-align: center;
  text-wrap: balance;
}

/* UXO #5: Desktop Compact PiP (420x276 / 360x240) — strict single-line ellipsis, zero line-2 bleed */
.subtitle-overlay.is-compact {
  bottom: 0.65rem;
  width: min(92%, 24rem);
}

.subtitle-overlay.is-compact.is-lifted {
  --sub-lift: -4.15rem;
}

.subtitle-overlay.is-compact .subtitle-pill {
  display: block;
  white-space: nowrap;
  text-overflow: ellipsis;
  overflow: hidden;
  -webkit-line-clamp: unset;
  padding: 0.2rem 0.55rem;
  font-size: 0.76rem;
  line-height: 1.35;
}

/* UXO #5: Short Phone Inline Stage (158-220px tall) — strict single-line ellipsis, zero top collision */
@container player (max-height: 260px) {
  .subtitle-overlay {
    bottom: 0.7rem;
    width: min(92%, 34rem);
  }

  .subtitle-overlay.is-lifted {
    --sub-lift: -4.5rem;
  }

  .subtitle-overlay.is-lifted .subtitle-pill {
    display: block;
    white-space: nowrap;
    text-overflow: ellipsis;
    overflow: hidden;
    -webkit-line-clamp: unset;
    padding: 0.22rem 0.6rem;
    font-size: 0.78rem;
    line-height: 1.35;
  }
}

@media (prefers-reduced-motion: reduce) {
  .subtitle-overlay {
    transition: none;
  }
}
</style>
