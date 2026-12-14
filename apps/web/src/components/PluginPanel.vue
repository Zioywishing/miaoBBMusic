<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { UiSkeleton } from '@/components/ui'
import { useServices } from '@/services/context'
import { humanizeAppError } from '@/utils/errorMessage'
import tokens from '@ui/tokens.css?raw'
import styles from '@ui/styles.css?raw'
import runtime from '@ui/elements.js?raw'
const props = withDefaults(defineProps<{ id: string; title: string; html: string; mode?: 'settings' | 'playback' }>(), { mode: 'settings' })
const emit = defineEmits<{ back: [] }>()
const container = ref<HTMLElement>(), frame = ref<HTMLIFrameElement>(), height = ref(192), connected = ref(false), initialTheme = ref<Record<string, string>>()
const services = useServices()
let port: MessagePort | undefined, generation = 0
const names = [
  '--bg-canvas', '--surface-1', '--surface-2', '--surface-3', '--surface-hover',
  '--border-subtle', '--border-strong', '--border-inner',
  '--ink', '--ink-secondary', '--muted', '--ink-tertiary',
  '--cta-bg', '--cta-hover', '--cta-ink', '--focus',
  '--accent', '--accent-ink', '--accent-soft', '--accent-border',
  '--danger', '--danger-soft', '--live', '--live-soft',
  '--shadow-sm', '--shadow-md', '--shadow-lg',
  '--radius-xs', '--radius-sm', '--radius-md', '--radius-lg', '--radius-pill',
  '--surface', '--soft', '--line', '--error',
  '--motion-duration', '--motion-easing', '--motion-loading-duration',
  '--ui-radius', '--ui-control-height',
]
function theme() {
  const css = getComputedStyle(container.value ?? document.documentElement)
  return Object.fromEntries([...names.map(name => [name, css.getPropertyValue(name).trim()]), ['font-family', css.fontFamily], ['color-scheme', css.colorScheme]])
}
const documentHtml = computed(() => {
  if (!initialTheme.value) return ''
  const doc = new DOMParser().parseFromString(props.html, 'text/html'), style = doc.createElement('style')
  style.textContent = `${tokens}\n${styles}\n:root{${Object.entries(initialTheme.value).map(([key, value]) => `${key}:${value}`).join(';')}}*,*::before,*::after{-webkit-tap-highlight-color:transparent}html{background:transparent}body{display:flow-root;margin:0;color:var(--ink);background:transparent;font-family:inherit;line-height:1.5;font-size:.875rem}h1,h2,h3,p{margin:0}h2,h3{font-size:.9rem;font-weight:550}button,input,select{font:inherit;color:inherit}button:focus-visible,a:focus-visible{outline:2px solid var(--focus);outline-offset:3px}body :focus-visible{outline-offset:-2px}`
  // Keep legacy panel controls styled while authors migrate to shared elements.
  doc.querySelectorAll('button').forEach(button => button.classList.add('ui-button'))
  doc.querySelectorAll('input[type="text"],input[type="search"],textarea').forEach(input => input.classList.add('ui-field'))
  doc.querySelectorAll('input[type="range"]').forEach(input => input.classList.add('ui-range'))
  doc.querySelectorAll('input[type="checkbox"]').forEach(input => input.classList.add('ui-toggle'))
  doc.head.append(style)
  // Register after the declarative controls have been parsed, before module init.
  const controls = doc.createElement('script'); controls.textContent = runtime.replace('export function registerUI', 'function registerUI'); doc.body.append(controls)
  const bridge = doc.createElement('script')
  bridge.textContent = `
    addEventListener('keydown',event=>{
      if(event.key==='Escape'&&!event.defaultPrevented){event.preventDefault();parent.postMessage({type:'miaobb:back'},'*')}
      if(event.key==='Tab'&&!event.defaultPrevented&&${!!container.value?.closest('dialog,[role="dialog"]')}){
        const items=[...document.querySelectorAll('button,input,select,textarea,a[href]')].filter(item=>!item.disabled&&item.tabIndex>=0&&!item.closest('[hidden],[inert]')&&item.getClientRects().length);
        if(event.shiftKey?event.target===items[0]:event.target===items.at(-1)){event.preventDefault();parent.postMessage({type:'miaobb:focus-boundary',backward:event.shiftKey},'*')}
      }
    });
    addEventListener('message',event=>{if(event.source!==parent||event.data?.type!=='miaobb:theme')return;for(const[key,value]of Object.entries(event.data.theme))document.documentElement.style.setProperty(key,value)});
    let lastHeight=0;new ResizeObserver(()=>{const height=Math.max(48,Math.ceil(document.body.getBoundingClientRect().height));if(height!==lastHeight){lastHeight=height;parent.postMessage({type:'miaobb:resize',height},'*')}}).observe(document.body);
  `
  doc.body.append(bridge)
  return '<!doctype html>' + doc.documentElement.outerHTML
})
function connect() {
  connected.value = true
  port?.close(); const current = ++generation, id = props.id, channel = new MessageChannel(); port = channel.port1
  port.onmessage = async ({ data }) => {
    if (current !== generation || typeof data?.method !== 'string' || typeof data?.id !== 'number') return
    try { const value = await services.plugins.call(id, data.method, data.payload ?? {}); if (current === generation) port?.postMessage({ id: data.id, value }) }
    catch (error) { if (current === generation) port?.postMessage({ id: data.id, error: humanizeAppError(error, '插件请求失败') }) }
  }
  port.start(); frame.value?.contentWindow?.postMessage({ type: 'miaobb:connect', context: { mode: props.mode }, theme: theme() }, '*', [channel.port2])
}
function message(event: MessageEvent) {
  if (event.source !== frame.value?.contentWindow) return
  if (event.data?.type === 'miaobb:back') emit('back')
  if (event.data?.type === 'miaobb:focus-boundary') {
    const dialog = frame.value?.closest('dialog,[role="dialog"]')
    const items = [...(dialog?.querySelectorAll<HTMLElement>('button:not(:disabled),input:not(:disabled),a[href],iframe') ?? [])].filter(item => item.tabIndex >= 0 && !item.closest('[hidden],[inert]') && item.getClientRects().length)
    const index = frame.value ? items.indexOf(frame.value) : -1
    const target = event.data.backward ? items[index - 1] ?? items.at(-1) : items[index + 1] ?? items[0]
    target?.focus({ preventScroll: true })
  }
  if (event.data?.type === 'miaobb:resize' && Number.isFinite(event.data.height) && event.data.height >= 48) height.value = event.data.height
}
function sendTheme() { frame.value?.contentWindow?.postMessage({ type: 'miaobb:theme', theme: theme() }, '*') }
const appearance = new MutationObserver(sendTheme), dark = matchMedia('(prefers-color-scheme: dark)'), motion = matchMedia('(prefers-reduced-motion: reduce)')
onMounted(() => { initialTheme.value = theme(); window.addEventListener('message', message); appearance.observe(document.documentElement, { attributes: true, attributeFilter: ['data-appearance'] }); dark.addEventListener('change', sendTheme); motion.addEventListener('change', sendTheme) })
watch(() => props.id, () => { generation++; port?.close(); height.value = 192; connected.value = false })
onBeforeUnmount(() => { generation++; port?.close(); window.removeEventListener('message', message); appearance.disconnect(); dark.removeEventListener('change', sendTheme); motion.removeEventListener('change', sendTheme) })
</script>
<template><div ref="container" class="plugin-frame" :aria-busy="!connected"><UiSkeleton v-if="!connected" class="frame-skeleton" :lines="7" /><iframe v-if="documentHtml" ref="frame" :title="title" :srcdoc="documentHtml" :style="{ height: `${height}px` }" sandbox="allow-scripts allow-downloads" scrolling="no" @load="connect" /></div></template>
<style scoped>.plugin-frame{position:relative;min-height:0}.plugin-frame[aria-busy="true"]{min-height:12rem}.frame-skeleton{position:absolute;inset:0;z-index:1;background:transparent;padding:.5rem}iframe{display:block;width:100%;border:0;color:inherit;background:transparent}</style>
