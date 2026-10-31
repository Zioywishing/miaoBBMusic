<script setup lang="ts">
import type { StorageRowView } from '@/pages/settings/types'
defineProps<{ storageLoaded?: boolean; userName: string; loggedIn: boolean; message: string; mediaStorage: StorageRowView; totalStorageLabel: string; followSystem?: boolean; busy?: boolean }>()
const emit = defineEmits<{ clear: []; logout: []; login: []; appearance: [followSystem: boolean]; reload: [] }>()
</script>
<template>
  <section class="settings-page" aria-label="设置">
    <div class="setting-row"><span>账号</span><div><span class="value">{{ loggedIn ? userName : '未登录' }}</span><button class="text-button" @click="loggedIn ? emit('logout') : emit('login')">{{ loggedIn ? '退出' : '登录' }}</button></div></div>
    <label class="setting-row"><span>外观</span><select aria-label="外观" :value="followSystem ? 'system' : 'light'" @change="emit('appearance', ($event.target as HTMLSelectElement).value === 'system')"><option value="light">浅色</option><option value="system">跟随系统</option></select></label>
    <div class="setting-row"><span>缓存</span><span v-if="storageLoaded" class="value">{{ mediaStorage.sizeLabel }}</span><button v-else class="text-button" @click="emit('reload')">重新读取</button></div>
    <div class="setting-row"><span>插件</span><RouterLink to="/plugins">管理插件与插件数据</RouterLink></div>
    <div class="storage-action"><button :disabled="busy || !storageLoaded" @click="emit('clear')">{{ busy ? '清理中…' : '清理缓存' }}</button></div>
    <p v-if="message" class="message" role="status">{{ message }}</p>
  </section>
</template>
<style scoped>
.settings-page { width: min(100%, 34rem); margin: clamp(2rem, 10vh, 7rem) auto 0; }.setting-row { display: flex; align-items: center; justify-content: space-between; gap: 1rem; min-height: 5rem; border-bottom: 1px solid var(--line); font-size: .9rem; }.setting-row > div { display: flex; gap: 1rem; align-items: center; }.value, .setting-row select, .text-button { color: var(--muted); font-size: .85rem; }.setting-row select { text-align: right; padding-right: 0; }.storage-action { display: flex; justify-content: flex-end; margin-top: 1.5rem; }.storage-action button { font-size: .8rem; }
@media (max-width: 600px) { .settings-page { margin-top: 3rem; }.setting-row { min-height: 4.5rem; font-size: .85rem; } }
</style>
