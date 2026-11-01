<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { ChevronRight, ArrowUp, ArrowDown } from '@lucide/vue'
import { useServices } from '@/services/context'
import type { InstalledPlugin } from '@contracts/plugin-methods'
import type { ProcessingNodeSelection } from '@contracts/player'
const props=defineProps<{nodes:ProcessingNodeSelection[];applyNodes:(nodes:ProcessingNodeSelection[])=>Promise<void>}>()
const items=ref<InstalledPlugin[]>([]),message=ref(''),busy=ref(false)
const services=useServices()
onMounted(()=>{void services.plugins.list().then(r=>{items.value=r.items}).catch(()=>{message.value='暂时无法读取插件，请重新打开。'})})
async function move(index:number,delta:number){const next=[...props.nodes],target=index+delta;if(target<0||target>=next.length)return;[next[index],next[target]]=[next[target]!,next[index]!];busy.value=true;message.value='';try{await props.applyNodes(next);const current=await services.player.graph();if(current.nodes.some((n,i)=>n.instanceId!==next[i]?.instanceId))message.value='已按插件的处理顺序要求排列。'}catch(error){message.value=error instanceof Error?error.message:'暂时无法调整顺序，请重试。'}finally{busy.value=false}}
</script>
<template>
  <section aria-label="播放器插件列表">
    <p v-if="!items.length" class="empty-list">还没有安装插件。</p>
    <RouterLink v-for="item in items" :key="item.manifest.id" :to="`/player/plugins/${encodeURIComponent(item.manifest.id)}`" class="plugin-link"><span>{{item.manifest.name}}</span><small>{{!item.enabled?'已停用':nodes.some(n=>n.pluginId===item.manifest.id)?'使用中':''}}</small><ChevronRight/></RouterLink>
    <details v-if="nodes.length>1" class="order-list"><summary>调整顺序</summary><div v-for="(node,index) in nodes" :key="node.instanceId" class="order-row"><span>{{items.find(p=>p.manifest.id===node.pluginId)?.manifest.name??'播放效果'}}</span><button class="icon-button" :disabled="busy||index===0" aria-label="上移插件" @click="move(index,-1)"><ArrowUp/></button><button class="icon-button" :disabled="busy||index===nodes.length-1" aria-label="下移插件" @click="move(index,1)"><ArrowDown/></button></div></details>
    <RouterLink class="manage" to="/plugins">管理插件</RouterLink><p v-if="message" class="message" role="status">{{message}}</p>
  </section>
</template>
<style scoped>
.plugin-link{display:flex;align-items:center;gap:.75rem;min-height:4.5rem;border-bottom:1px solid var(--line);text-decoration:none;font-size:.9rem}.plugin-link>span,.order-row>span{flex:1}.plugin-link small{color:var(--muted);font-size:.75rem}.plugin-link svg{width:1rem;color:var(--muted)}.manage{display:inline-block;margin-top:1.5rem;color:var(--muted);font-size:.8rem}.empty-list{padding:2rem 0;color:var(--muted);font-size:.85rem}.order-list{margin-top:1.5rem;font-size:.8rem}.order-list summary{cursor:pointer;color:var(--muted)}.order-row{display:flex;align-items:center;gap:.5rem;min-height:3.5rem}
</style>
