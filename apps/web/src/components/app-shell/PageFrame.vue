<script lang="ts">
import type { InjectionKey, Ref } from 'vue'

export const PAGE_SCROLLER_KEY: InjectionKey<Ref<HTMLElement | undefined>> = Symbol('page-scroller')
</script>
<script setup lang="ts">
import { onActivated, provide, ref, watch } from 'vue'
import { useRoute } from 'vue-router'

withDefaults(defineProps<{ immersive?: boolean; wide?: boolean; watchPage?: boolean; stickyTop?: boolean; ready?: boolean }>(), { ready: true })
const route = useRoute()
const path = route.path
const depth = route.meta.motionDepth ?? 0
const order = route.meta.motionOrder ?? 0
const scroller = ref<HTMLElement>()
provide(PAGE_SCROLLER_KEY, scroller)

let scrollTop = 0
function captureScroll() {
  const el = scroller.value
  if (!el || el.inert) return
  const top = el.scrollTop
  scrollTop = top
  el.dataset.savedScrollTop = String(top)
}
function rememberScroll() {
  if (route.path !== path || scroller.value?.inert) return
  captureScroll()
}
watch(() => route.path, (next, previous) => {
  if (previous === path && next !== path) captureScroll()
}, { flush: 'sync' })
onActivated(() => {
  if (scroller.value && scroller.value.scrollTop !== scrollTop) {
    scroller.value.scrollTop = scrollTop
  }
})
</script>
<template>
  <div
    ref="scroller"
    class="page-frame"
    :class="{ 'is-immersive': immersive, 'is-wide': wide, 'is-watch-page': watchPage, 'is-sticky-top': stickyTop }"
    :data-scroll-surface="immersive || watchPage ? undefined : 'y'"
    :data-page-ready="ready"
    :data-page-path="path"
    :data-page-depth="depth"
    :data-page-order="order"
    @scroll.passive="rememberScroll"
  >
    <div class="page-body">
      <slot />
    </div>
  </div>
</template>
<style scoped>
.page-frame {
  position: absolute;
  inset: 0;
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  overscroll-behavior-y: contain;
  scrollbar-gutter: stable both-edges;
  padding: 1.25rem 2rem calc(3.5rem + var(--bottom-chrome-offset, var(--mini-player-offset, 0px)));
  scroll-padding-bottom: calc(1rem + var(--bottom-chrome-offset, var(--mini-player-offset, 0px)));
  background: var(--bg-canvas, var(--surface));
  --page-height: calc(100svh - var(--bar-height) - 4.75rem);
}

.page-body {
  width: min(100%, 61rem);
  min-height: var(--page-height);
  margin: 0 auto;
}

.is-wide > .page-body {
  width: min(100%, 78rem);
}

.page-frame.is-watch-page {
  overflow: clip;
  scrollbar-gutter: auto;
  padding: 0.75rem 2rem calc(0.75rem + var(--bottom-chrome-offset, var(--mini-player-offset, 0px)));
  scroll-padding-bottom: 0;
}

.page-frame.is-watch-page > .page-body {
  height: 100%;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: clip;
  overflow-clip-margin: 10px;
}

.page-frame.is-immersive {
  position: fixed;
  inset: 0;
  padding: 0;
  scroll-padding-bottom: 0;
  overflow: clip;
  scrollbar-gutter: auto;
  background: transparent;
}

.is-immersive .page-body {
  width: 100%;
  height: 100%;
  min-height: 0;
  margin: 0;
}

@media (max-height: 760px) and (min-width: 751px) {
  .page-frame {
    padding-top: 1rem;
    --page-height: calc(100svh - var(--bar-height) - 4.25rem);
  }
  .page-frame.is-immersive {
    padding: 0;
  }
}

@media (max-width: 999px) {
  .page-frame.is-watch-page {
    padding-top: 0.35rem;
  }
  .page-frame.is-sticky-top {
    padding-top: 0;
  }
}

@media (max-width: 750px) {
  .page-frame {
    padding: 1rem 1.25rem calc(2rem + var(--bottom-chrome-offset, var(--mini-player-offset, 0px)));
    --page-height: calc(100svh - var(--bar-height) - 3rem);
  }
  .page-frame.is-sticky-top {
    padding-top: 0;
  }
  .page-frame.is-watch-page {
    padding: 0.35rem 1.25rem var(--bottom-chrome-offset, var(--mini-player-offset, 0px));
  }
  .page-frame.is-watch-page > .page-body {
    overflow-x: visible;
    overflow-y: clip;
  }
  .page-frame.is-immersive {
    padding: 0;
  }
}

@media (max-width: 480px) {
  .page-frame {
    padding: 0.75rem 0.875rem calc(2rem + var(--bottom-chrome-offset, var(--mini-player-offset, 0px)));
  }
  .page-frame.is-sticky-top {
    padding-top: 0;
  }
  .page-frame.is-watch-page {
    padding: 0.25rem 0.875rem var(--bottom-chrome-offset, var(--mini-player-offset, 0px));
  }
  .page-frame.is-immersive {
    padding: 0;
  }
}
</style>
