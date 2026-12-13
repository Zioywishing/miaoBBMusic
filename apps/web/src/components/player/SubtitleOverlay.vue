<script setup lang="ts">
withDefaults(
  defineProps<{
    text: string
    secondaryText?: string
    visible?: boolean
    showControls?: boolean
    composerInlineVisible?: boolean
    compact?: boolean
  }>(),
  {
    secondaryText: '',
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
      <span class="subtitle-pill">
        <span class="subtitle-primary">{{ text }}</span>
        <span
          v-if="secondaryText"
          class="subtitle-secondary"
          data-testid="subtitle-secondary-line"
        >
          {{ secondaryText }}
        </span>
      </span>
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
  display: flex;
  flex-direction: column;
  align-items: center;
  max-width: 100%;
  overflow: hidden;
  padding: 0.35rem 0.75rem;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: 0.25rem;
  background: rgba(12, 12, 12, 0.76);
  color: #ffffff;
  font-size: clamp(0.84rem, 1.8cqi, 1.04rem);
  font-weight: 500;
  line-height: 1.4;
  text-align: center;
  text-wrap: balance;
}

.subtitle-primary {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
  max-width: 100%;
}

.subtitle-secondary {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 1;
  overflow: hidden;
  max-width: 100%;
  margin-top: 0.16rem;
  font-size: 0.85em;
  font-weight: 400;
  line-height: 1.35;
  color: rgba(255, 255, 255, 0.78);
}

/* UXO #2 & #5: Desktop Compact PiP (420x276 / 360x240) — strict single-line primary ellipsis, zero secondary collision */
.subtitle-overlay.is-compact {
  bottom: 0.65rem;
  width: min(92%, 24rem);
}

.subtitle-overlay.is-compact.is-lifted {
  --sub-lift: -4.15rem;
}

.subtitle-overlay.is-compact .subtitle-pill {
  display: block;
  padding: 0.2rem 0.55rem;
  font-size: 0.76rem;
  line-height: 1.35;
}

.subtitle-overlay.is-compact .subtitle-primary {
  display: block;
  white-space: nowrap;
  text-overflow: ellipsis;
  overflow: hidden;
  -webkit-line-clamp: unset;
}

.subtitle-overlay.is-compact .subtitle-secondary {
  display: none;
}

/* UXO #2 & #5: Short Phone Inline Stage (158-260px tall) — hide secondary line to guarantee >= 12px clearance */
@container player (max-height: 260px) {
  .subtitle-overlay {
    bottom: 0.7rem;
    width: min(92%, 34rem);
  }

  .subtitle-overlay .subtitle-secondary {
    display: none;
  }

  .subtitle-overlay.is-lifted {
    --sub-lift: -4.5rem;
  }

  .subtitle-overlay.is-lifted .subtitle-pill {
    display: block;
    padding: 0.22rem 0.6rem;
    font-size: 0.78rem;
    line-height: 1.35;
  }

  .subtitle-overlay.is-lifted .subtitle-primary {
    display: block;
    white-space: nowrap;
    text-overflow: ellipsis;
    overflow: hidden;
    -webkit-line-clamp: unset;
  }
}

@media (prefers-reduced-motion: reduce) {
  .subtitle-overlay {
    transition: none;
  }
}
</style>
