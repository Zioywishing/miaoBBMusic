<script setup lang="ts">
import { ref, watch } from 'vue'

// The same artwork is presented as a result preview or a playback entry.
// Providers can supply their own content around it; navigation owns the morph.
const props = withDefaults(defineProps<{ mediaKey: string; src: string; alt?: string; as?: 'span' | 'button'; presentation?: 'preview' | 'detail'; lazy?: boolean }>(), { as: 'span', alt: '', presentation: 'preview' })
const loaded = ref(false)
watch(() => props.src, () => { loaded.value = false })
</script>
<template>
  <component
    :is="as"
    :type="as === 'button' ? 'button' : undefined"
    :data-media-key="mediaKey"
    :data-media-kind="presentation"
  >
    <img
      :src="src"
      :alt="alt"
      :class="{ loaded }"
      :loading="lazy ? 'lazy' : 'eager'"
      decoding="async"
      @load="loaded = true"
      @error="loaded = false"
    />
    <slot />
  </component>
</template>
<style scoped>
img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
  opacity: 0;
  transition:
    opacity var(--motion-duration) var(--motion-easing),
    transform 240ms var(--motion-easing);
}

img.loaded {
  opacity: 1;
}

@media (prefers-reduced-motion: reduce) {
  img {
    transition: none;
  }
}
</style>
