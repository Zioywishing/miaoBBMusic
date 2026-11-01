<script setup lang="ts">
import { computed, ref, watch, onBeforeUnmount, onMounted } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ArrowLeft } from '@lucide/vue'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import PluginPanel from '@/components/PluginPanel.vue'
import { useServices } from '@/services/context'
import { navigateBack, registerBackHandler } from '@/app/navigation/back'
import type { InstalledPlugin } from '@contracts/plugin-methods'
const route=useRoute(),router=useRouter(),services=useServices()
const playback=computed(()=>route.meta.pluginMode==='playback'),id=computed(()=>String(route.params.pluginId)),item=ref<InstalledPlugin>(),html=ref<string>(),message=ref(''),busy=ref(false),loaded=ref(false)
const backButton=ref<HTMLButtonElement>()
function back(){navigateBack(router,playback.value?'/player':'/plugins')}
const removeBack=registerBackHandler(()=>{if(!playback.value)return false;back();return true});onBeforeUnmount(removeBack);onMounted(()=>backButton.value?.focus({preventScroll:true}))
let revision=0
async function load(){const current=++revision;loaded.value=false;html.value=undefined;message.value='';try{const result=(await services.plugins.list()).items.find(p=>p.manifest.id===id.value);if(current!==revision)return;item.value=result;if(result?.enabled){const panel=await services.plugins.panel(id.value);if(current===revision)html.value=panel.html??undefined}}catch{message.value='暂时无法打开插件，请重试。'}finally{if(current===revision)loaded.value=true}}
async function act(operation:()=>Promise<unknown>){busy.value=true;message.value='';try{await operation();await load()}catch{message.value='暂时无法完成操作，请重试。'}finally{busy.value=false}}
async function remove(){busy.value=true;try{await services.plugins.uninstall(id.value);await router.replace('/plugins')}catch{message.value='暂时无法卸载，请重试。'}finally{busy.value=false}}
async function toggleNode(nodeId:string){const graph=await services.player.graph(),active=graph.nodes.some(n=>n.pluginId===id.value&&n.nodeId===nodeId);await services.player.setNodes(active?graph.nodes.filter(n=>n.pluginId!==id.value||n.nodeId!==nodeId):[...graph.nodes,{pluginId:id.value,nodeId,instanceId:crypto.randomUUID(),parameters:{}}],graph.graphRevision)}
const activeNodes=ref<string[]>([])
watch([id,playback],()=>{void load();if(playback.value)void services.player.graph().then(g=>{activeNodes.value=g.nodes.filter(n=>n.pluginId===id.value).map(n=>n.nodeId)})},{immediate:true})
</script>
<template>
  <PageFrame :immersive="playback" :ready="loaded"><section class="plugin-page" @keydown.esc.prevent="back" :class="{playback}">
    <header><button ref="backButton" class="icon-button" aria-label="返回插件列表" @click="back"><ArrowLeft/></button><h1>{{item?.manifest.name??'插件'}}</h1></header>
    <p v-if="message" class="message" role="status">{{message}}</p>
    <template v-if="item">
      <template v-if="!item.enabled"><p class="intro">此插件已停用。</p><button v-if="playback" :disabled="busy" @click="act(()=>services.plugins.setEnabled(id,true))">启用插件</button></template>
      <PluginPanel v-else-if="html" :id="id" :title="item.manifest.name" :html="html" :mode="playback?'playback':'settings'" @back="back"/>
      <section v-else-if="playback"><label v-for="node in item.manifest.nodes.filter(n=>!n.internal)" :key="node.id" class="setting-row"><span>{{node.name}}</span><input type="checkbox" role="switch" :aria-label="`使用 ${node.name}`" :checked="activeNodes.includes(node.id)" :disabled="busy" @change="act(async()=>{await toggleNode(node.id);activeNodes=(await services.player.graph()).nodes.filter(n=>n.pluginId===id).map(n=>n.nodeId)})"/></label></section>
      <p v-else class="intro">此插件没有额外设置。</p>
      <section v-if="!playback" class="management" aria-label="插件管理"><div class="setting-row"><span>版本</span><span class="muted">{{item.manifest.version}}</span></div><label class="setting-row"><span>启用插件</span><input type="checkbox" role="switch" aria-label="启用插件" :checked="item.enabled" :disabled="busy" @change="act(()=>services.plugins.setEnabled(id,($event.target as HTMLInputElement).checked))"/></label><div v-if="item.source" class="setting-row"><span>来源</span><span class="muted">{{item.source.owner}}/{{item.source.repository}}</span></div><button v-if="item.pendingVersion" :disabled="busy" @click="act(()=>services.plugins.activatePending(id))">更新至 {{item.pendingVersion}}</button><button v-if="item.source" :disabled="busy" @click="act(async()=>{const {update}=await services.plugins.checkUpdate(id,true);if(update)await services.plugins.downloadUpdate(id)})">检查更新</button><button v-if="item.source" :disabled="busy" @click="act(()=>services.plugins.pinVersion(item!,item!.source!.pinnedVersion?null:item!.manifest.version))">{{item.source.pinnedVersion?'解除版本锁定':'锁定当前版本'}}</button><div class="uninstall"><button :disabled="busy" @click="remove">卸载插件</button><p>保留插件数据，重新安装后可继续使用。</p></div></section>
    </template><p v-else-if="loaded" class="intro">找不到此插件，请返回插件列表。</p>
  </section></PageFrame>
</template>
<style scoped>
.plugin-page{width:min(100%,34rem);margin:clamp(1rem,5vh,3rem) auto 0}.plugin-page.playback{padding:1.5rem 1.25rem 4rem;margin-top:0}.plugin-page header{display:flex;align-items:center;gap:.75rem;margin-bottom:2rem}.plugin-page header>.icon-button{margin-left:-.65rem}h1{font-size:1.1rem}.intro{color:var(--muted);font-size:.85rem;margin:1.5rem 0}.setting-row{display:flex;justify-content:space-between;align-items:center;gap:1rem;min-height:4.5rem;border-bottom:1px solid var(--line);font-size:.85rem}.muted{color:var(--muted);font-size:.8rem;overflow-wrap:anywhere;text-align:right}.management{margin-top:2rem}.management>button{margin:1rem .5rem 0 0;font-size:.8rem}.uninstall{margin-top:2rem}.uninstall button{font-size:.8rem}.uninstall p{margin-top:.75rem;color:var(--muted);font-size:.75rem}.message{margin-bottom:1.5rem}@media(min-width:751px){.plugin-page.playback{padding-top:3rem}}
</style>
