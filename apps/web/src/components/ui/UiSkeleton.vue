<script setup lang="ts">
withDefaults(defineProps<{ lines?: number; cover?: boolean; width?: string; height?: string; label?: string }>(), { lines: 3, label: '正在加载内容' })
</script>
<template><span class="ui-skeleton" :class="{ 'is-cover': cover, 'has-height': !!height }" :style="{ width, height }" role="status" :aria-label="label"><span v-for="index in cover || height ? 1 : lines" :key="index" class="ui-skeleton-line" aria-hidden="true"></span></span></template>
