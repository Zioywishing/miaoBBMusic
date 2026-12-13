<script setup lang="ts">
import { UiButton, UiIconButton, UiTextField, UiAccordion, UiSkeleton } from '@/components/ui'
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ArrowLeft, ChevronRight } from '@lucide/vue'
import { useServices } from '@/services/context'
import { navigateBack } from '@/app/navigation/back'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import type { InstalledPlugin } from '@contracts/plugin-methods'
const services=useServices(),router=useRouter(),items=ref<InstalledPlugin[]>([]),busy=ref(false),loaded=ref(false),message=ref(''),repository=ref('')
async function load(){items.value=(await services.plugins.list()).items;loaded.value=true}
async function act(operation:()=>Promise<unknown>){if(busy.value)return;busy.value=true;message.value='';try{await operation();await load()}catch{message.value='暂时无法完成插件操作，请重试。'}finally{busy.value=false;loaded.value=true}}
async function subscribe(){const match=repository.value.trim().match(/^(?:https:\/\/github\.com\/)?([\w.-]+)\/([\w.-]+)\/?$/);if(!match){message.value='请输入 owner/repository 或 GitHub 仓库地址。';return}await act(()=>services.plugins.addRepository(match[1]!,match[2]!))}
onMounted(()=>void act(load))
</script>
<template><PageFrame :ready="loaded"><section class="plugins-page" aria-label="插件管理"><header><UiIconButton class="icon-button" aria-label="返回设置" @click="navigateBack(router,'/settings')"><ArrowLeft/></UiIconButton><h1>插件</h1><UiButton :loading="busy && loaded" :disabled="busy" @click="act(()=>services.plugins.importLocal())">导入插件</UiButton></header><p v-if="message" class="message" role="status">{{message}}</p><UiSkeleton v-if="!loaded" :lines="8" /><p v-if="loaded&&!items.length" class="empty-list">还没有安装插件。导入插件包或订阅 GitHub 仓库。</p><RouterLink v-for="item in items" :key="item.manifest.id" :to="`/plugins/${encodeURIComponent(item.manifest.id)}`" class="plugin-row"><span><strong>{{item.manifest.name}}</strong><small>{{item.manifest.version}}{{!item.enabled?' · 已停用':item.pendingVersion?' · 有更新':''}}</small></span><ChevronRight/></RouterLink><p class="plugin-chain-note" data-testid="plugin-chain-note">音频串联顺序：人声分离 → 升降调 → 均衡器 → 深夜动态 → 空间混响</p><UiAccordion class="subscription" label="订阅 GitHub 仓库"><form @submit.prevent="subscribe"><UiTextField v-model="repository" aria-label="GitHub 插件仓库" placeholder="owner/repository" /><UiButton type="submit" :loading="busy && loaded" :disabled="busy">订阅</UiButton></form></UiAccordion></section></PageFrame></template>
<style scoped>
.plugins-page{width:min(100%,34rem);margin:clamp(1rem,5vh,3rem) auto 0}header{display:flex;align-items:center;gap:.75rem;margin-bottom:1.5rem}header>.icon-button{margin-left:-.65rem}header h1{flex:1;font-size:1.1rem}header>button:last-child{font-size:.8rem}.plugin-row{display:flex;align-items:center;gap:1rem;min-height:5rem;padding:1rem 0;border-bottom:1px solid var(--line);text-decoration:none}.plugin-row>span{flex:1;display:grid;gap:.4rem}.plugin-row strong{font-size:.9rem;font-weight:500}.plugin-row small,.plugin-row svg{color:var(--muted)}.plugin-row small{font-size:.75rem}.plugin-row svg{width:1rem}.empty-list{padding:2rem 0;color:var(--muted);font-size:.85rem}.plugin-chain-note{margin-top:1rem;padding-top:.75rem;border-top:1px solid var(--line);font-size:.75rem;color:var(--muted);line-height:1.6}.subscription{margin-top:2rem;font-size:.8rem;color:var(--muted)}summary{cursor:pointer}form{display:flex;gap:.75rem;margin-top:1rem}form input{flex:1;min-width:0}form button{font-size:.8rem}
</style>
