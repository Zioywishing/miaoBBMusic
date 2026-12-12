<script setup lang="ts">
import { computed } from 'vue'
import { RouterLink } from 'vue-router'
import { UiButton, UiSegmented, UiSkeleton, UiSwitch } from '@/components/ui'
import type { StorageRowView } from '@/pages/settings/types'
import type { ThemeMode } from '@/types/app'

const THEME_OPTIONS = [
  { value: 'system', label: '跟随系统' },
  { value: 'light', label: '浅色' },
  { value: 'dark', label: '深色' },
]

const props = withDefaults(defineProps<{
  storageLoaded?: boolean
  loading?: boolean
  appearancePending?: boolean
  autoNextPending?: boolean
  resumePending?: boolean
  logoutPending?: boolean
  userName: string
  loggedIn: boolean
  message: string
  mediaStorage: StorageRowView
  totalStorageLabel: string
  followSystem?: boolean
  themeMode?: ThemeMode
  autoNext?: boolean
  resumePlayback?: boolean
  busy?: boolean
}>(), {
  autoNext: true,
  resumePlayback: true,
})

const emit = defineEmits<{
  clear: []
  logout: []
  login: []
  appearance: [followSystem: boolean]
  themeMode: [themeMode: ThemeMode]
  autoNext: [autoNext: boolean]
  resumePlayback: [resumePlayback: boolean]
  reload: []
}>()

const activeThemeMode = computed<ThemeMode>(() => props.themeMode ?? (props.followSystem ? 'system' : 'light'))

function onThemeChange(value: string | number) {
  const mode: ThemeMode = value === 'dark' || value === 'system' ? value : 'light'
  emit('themeMode', mode)
  emit('appearance', mode === 'system')
}
</script>
<template>
  <section class="settings-page" aria-label="设置">
    <div class="setting-row">
      <span>账号</span>
      <div class="row-control">
        <span class="value">{{ loggedIn ? userName : '未登录' }}</span>
        <UiButton class="text-button" :loading="logoutPending" @click="loggedIn ? emit('logout') : emit('login')">{{ loggedIn ? '退出' : '登录' }}</UiButton>
      </div>
    </div>
    <div class="setting-row setting-row-appearance">
      <span>外观</span>
      <UiSegmented
        class="theme-segmented"
        aria-label="外观模式"
        :disabled="appearancePending"
        :aria-busy="appearancePending"
        :model-value="activeThemeMode"
        :items="THEME_OPTIONS"
        @change="onThemeChange"
      />
    </div>
    <label class="setting-row">
      <span class="setting-label">
        <span>自动连播</span>
        <small class="setting-hint">当前视频结束后自动播放下一首</small>
      </span>
      <UiSwitch
        aria-label="自动连播"
        :model-value="autoNext"
        :disabled="autoNextPending"
        :aria-busy="autoNextPending"
        @change="value => emit('autoNext', value)"
      />
    </label>
    <label class="setting-row">
      <span class="setting-label">
        <span>断点续播</span>
        <small class="setting-hint">打开已看视频时从上次进度继续</small>
      </span>
      <UiSwitch
        aria-label="断点续播"
        :model-value="resumePlayback"
        :disabled="resumePending"
        :aria-busy="resumePending"
        @change="value => emit('resumePlayback', value)"
      />
    </label>
    <div class="setting-row">
      <span>缓存</span>
      <UiSkeleton v-if="loading" width="5rem" height=".85rem" label="正在读取存储用量" />
      <span v-else-if="storageLoaded" class="value">{{ mediaStorage.sizeLabel }}</span>
      <UiButton v-else class="text-button" @click="emit('reload')">重新读取</UiButton>
    </div>
    <div class="setting-row">
      <span>插件</span>
      <RouterLink to="/plugins" class="row-link">管理插件与插件数据</RouterLink>
    </div>
    <div class="storage-action">
      <UiButton :loading="busy" :disabled="!storageLoaded" @click="emit('clear')">{{ busy ? '清理中…' : '清理缓存' }}</UiButton>
    </div>
    <p v-if="message" class="message" role="status">{{ message }}</p>
  </section>
</template>
<style scoped>
.settings-page { width: min(100%, 34rem); margin: clamp(1.5rem, 8vh, 5rem) auto 0; }
.setting-row { display: flex; align-items: center; justify-content: space-between; gap: 1rem; min-height: 4.75rem; padding: .75rem 0; border-bottom: 1px solid var(--line); font-size: .9rem; }
.row-control { display: flex; gap: 1rem; align-items: center; }
.setting-label { display: grid; gap: .15rem; min-width: 0; }
.setting-hint { color: var(--muted); font-size: .75rem; font-weight: 400; }
.value, .text-button { color: var(--muted); font-size: .85rem; }
.row-link { display: inline-flex; align-items: center; min-height: 2.5rem; color: var(--muted); font-size: .85rem; text-decoration: none; }
.row-link:hover { color: var(--ink); text-decoration: underline; }
.row-link:active { opacity: .78; }
.theme-segmented { flex-shrink: 0; font-size: .8rem; }
.storage-action { display: flex; justify-content: flex-end; margin-top: 1.5rem; }
.storage-action button { font-size: .8rem; }
@media (max-width: 600px) {
  .settings-page { margin-top: 1.5rem; }
  .setting-row { min-height: 4.25rem; font-size: .85rem; }
  .setting-row-appearance { flex-wrap: wrap; }
  .row-link { min-height: 2.75rem; }
  .theme-segmented { width: 100%; }
}
</style>
