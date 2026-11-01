<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useServices } from '@/services/context'
const props = withDefaults(defineProps<{ id: string; title: string; html: string; mode?: 'settings' | 'playback' }>(), {mode:'settings'})
const emit=defineEmits<{back:[]}>()
const frame = ref<HTMLIFrameElement>(), height = ref(320)
const services = useServices()
let port: MessagePort | undefined, generation = 0
const names = ['--ink','--muted','--line','--surface','--soft','--focus']
function theme() { const css=getComputedStyle(document.documentElement); return Object.fromEntries([...names.map(n=>[n,css.getPropertyValue(n).trim()]),['font-family',css.fontFamily],['color-scheme',css.colorScheme]]) }
const documentHtml = computed(() => {
  const doc = new DOMParser().parseFromString(props.html,'text/html'), style=doc.createElement('style')
  style.textContent=`:root{${Object.entries(theme()).map(([k,v])=>`${k}:${v}`).join(';')}}*{box-sizing:border-box}body{margin:0;color:var(--ink);background:var(--surface);font-family:inherit;line-height:1.5;font-size:.85rem}button,input,select{font:inherit;color:inherit}button{display:inline-flex;align-items:center;justify-content:center;gap:.45rem;min-height:2.5rem;padding:.4rem .9rem;border:1px solid var(--line);border-radius:.25rem;background:var(--surface);cursor:pointer}button:hover{background:var(--soft)}button:disabled{opacity:.45;cursor:default}input{accent-color:var(--ink);min-width:0}select{max-width:100%;background:var(--surface);border:0;padding:.5rem}h1,h2,h3,p{margin:0}h2,h3{font-size:.9rem;font-weight:550}button:focus-visible,input:focus-visible,select:focus-visible,a:focus-visible{outline:2px solid var(--focus);outline-offset:4px}button.primary{background:var(--ink);color:var(--surface);border-color:var(--ink)}[hidden]{display:none!important}`
  doc.head.prepend(style)
  const bridge=doc.createElement('script')
  bridge.textContent=`addEventListener('keydown',e=>{if(e.key==='Escape'&&!e.defaultPrevented){e.preventDefault();parent.postMessage({type:'miaobb:back'},'*')}});addEventListener('message',e=>{if(e.source!==parent||e.data?.type!=='miaobb:theme')return;for(const[k,v]of Object.entries(e.data.theme))document.documentElement.style.setProperty(k,v)});new ResizeObserver(()=>parent.postMessage({type:'miaobb:resize',height:Math.ceil(document.body.getBoundingClientRect().height)},'*')).observe(document.body);`
  doc.body.append(bridge);return '<!doctype html>'+doc.documentElement.outerHTML
})
function connect() {
  port?.close(); const current=++generation,id=props.id,channel=new MessageChannel();port=channel.port1
  port.onmessage=async({data})=>{if(current!==generation||typeof data?.method!=='string'||typeof data?.id!=='number')return
    try{const value=await services.plugins.call(id,data.method,data.payload??{});if(current===generation)port?.postMessage({id:data.id,value})}
    catch(error){if(current===generation)port?.postMessage({id:data.id,error:error instanceof Error?error.message:'插件请求失败'})}}
  port.start();frame.value?.contentWindow?.postMessage({type:'miaobb:connect',context:{mode:props.mode},theme:theme()},'*',[channel.port2])
}
function resize(event:MessageEvent){if(event.source===frame.value?.contentWindow&&event.data?.type==='miaobb:back'){emit('back');return}if(event.source===frame.value?.contentWindow&&event.data?.type==='miaobb:resize'&&Number.isFinite(event.data.height)&&event.data.height>0)height.value=event.data.height}
function sendTheme(){frame.value?.contentWindow?.postMessage({type:'miaobb:theme',theme:theme()},'*')}
const appearance=new MutationObserver(sendTheme), dark=matchMedia('(prefers-color-scheme: dark)')
onMounted(()=>{window.addEventListener('message',resize);appearance.observe(document.documentElement,{attributes:true,attributeFilter:['data-appearance']});dark.addEventListener('change',sendTheme)})
watch(()=>props.id,()=>{generation++;port?.close()})
onBeforeUnmount(()=>{generation++;port?.close();window.removeEventListener('message',resize);appearance.disconnect();dark.removeEventListener('change',sendTheme)})
</script>
<template><iframe ref="frame" :title="title" :srcdoc="documentHtml" :style="{height:`${height}px`}" sandbox="allow-scripts allow-downloads" scrolling="no" @load="connect" /></template>
<style scoped>iframe{display:block;width:100%;border:0;color:var(--ink);background:var(--surface)}</style>
