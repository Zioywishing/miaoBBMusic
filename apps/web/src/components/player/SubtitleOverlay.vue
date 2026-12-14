<script setup lang="ts">
withDefaults(
  defineProps<{
    text: string
    secondaryText?: string
    visible?: boolean
    buffering?: boolean
    showControls?: boolean
    composerInlineVisible?: boolean
    compact?: boolean
  }>(),
  {
    secondaryText: '',
    visible: true,
    buffering: false,
    showControls: false,
    composerInlineVisible: false,
    compact: false,
  },
)
</script>

<template>
  <Transition name="fade">
    <div
      v-if="visible && !buffering && text"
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
  bottom: 1.125rem;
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
  padding: 0.4rem 0.875rem;
  border: 1px solid rgba(255, 255, 255, 0.12);
  border-radius: var(--radius-sm, 10px);
  background: rgba(14, 15, 18, 0.82);
  color: #F2F3F5;
  font-size: clamp(0.84rem, 1.8cqi, 1.04rem);
  font-weight: 500;
  line-height: 1.45;
  text-align: center;
  text-wrap: balance;
  box-shadow: 0 4px 16px rgba(0, 0, 0, 0.34);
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
  margin-top: 0.18rem;
  font-size: 0.85em;
  font-weight: 400;
  line-height: 1.4;
  color: rgba(242, 243, 245, 0.76);
}

/* Desktop Compact PiP (420x276 / 360x240) — strict single-line primary ellipsis, zero secondary collision */
.subtitle-overlay.is-compact {
  bottom: 0.65rem;
  width: min(92%, 24rem);
}

.subtitle-overlay.is-compact.is-lifted {
  --sub-lift: -4.15rem;
}

.subtitle-overlay.is-compact .subtitle-pill {
  display: block;
  padding: 0.22rem 0.65rem;
  border-radius: 8px;
  font-size: 0.76rem;
  line-height: 1.38;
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

/* Short Phone Inline Stage (158-260px tall) — hide secondary line to guarantee >= 12px clearance */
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
    padding: 0.24rem 0.65rem;
    border-radius: 8px;
    font-size: 0.78rem;
    line-height: 1.38;
  }

  .subtitle-overlay.is-lifted .subtitle-primary {
    display: block;
    white-space: nowrap;
    text-overflow: ellipsis;
    overflow: hidden;
    -webkit-line-clamp: unset;
  }
}

/* Short embedded stages (< 240px tall) — tighter lift so pill stays clear of center/top chrome */
@container player (max-height: 239px) {
  .subtitle-overlay {
    bottom: 0.5rem;
  }

  .subtitle-overlay.is-lifted {
    --sub-lift: -3.5rem;
  }
}

@container player (max-height: 195px) {
  .subtitle-overlay {
    bottom: 0.45rem;
  }

  .subtitle-overlay.is-lifted {
    --sub-lift: -3.15rem;
  }
}

@media (prefers-reduced-motion: reduce) {
  .subtitle-overlay {
    transition: none;
  }
}
</style>
