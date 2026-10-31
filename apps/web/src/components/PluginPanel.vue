<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from 'vue'
import { useServices } from '@/services/context'
const props = defineProps<{ id: string; title: string; html: string }>()
const frame = ref<HTMLIFrameElement>()
const services = useServices()
let port: MessagePort | undefined
let generation = 0
function connect() {
  port?.close()
  const current = ++generation, id = props.id
  const channel = new MessageChannel()
  port = channel.port1
  port.onmessage = async ({ data }) => {
    if (current !== generation || typeof data?.method !== 'string' || typeof data?.id !== 'number') return
    try {
      const value = await services.plugins.call(id, data.method, data.payload ?? {})
      if (current === generation) port?.postMessage({ id: data.id, value })
    } catch (error) {
      if (current === generation) port?.postMessage({ id: data.id, error: error instanceof Error ? error.message : '插件请求失败' })
    }
  }
  port.start()
  frame.value?.contentWindow?.postMessage({ type: 'miaobb:connect' }, '*', [channel.port2])
}
watch(() => props.id, () => { generation++; port?.close() })
onBeforeUnmount(() => { generation++; port?.close() })
</script>
<template><iframe ref="frame" :title="title" :srcdoc="html" sandbox="allow-scripts" @load="connect" /></template>
<style scoped>iframe { width: 100%; min-height: 20rem; border: 0; }</style>
