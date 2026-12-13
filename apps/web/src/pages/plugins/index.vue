<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ArrowLeft, ChevronRight } from '@lucide/vue'
import { navigateBack } from '@/app/navigation/back'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import { UiAccordion, UiButton, UiIconButton, UiSkeleton, UiTextField } from '@/components/ui'
import { useServices } from '@/services/context'
import type { InstalledPlugin } from '@contracts/plugin-methods'

const services = useServices()
const router = useRouter()
const items = ref<InstalledPlugin[]>([])
const busy = ref(false)
const loaded = ref(false)
const message = ref('')
const repository = ref('')

async function load() {
  items.value = (await services.plugins.list()).items
  loaded.value = true
}

async function act(operation: () => Promise<unknown>) {
  if (busy.value) return
  busy.value = true
  message.value = ''
  try {
    await operation()
    await load()
  } catch {
    message.value = '暂时无法完成插件操作，请重试。'
  } finally {
    busy.value = false
    loaded.value = true
  }
}

async function subscribe() {
  const match = repository.value.trim().match(/^(?:https:\/\/github\.com\/)?([\w.-]+)\/([\w.-]+)\/?$/)
  if (!match) {
    message.value = '请输入 owner/repository 或 GitHub 仓库地址。'
    return
  }
  await act(() => services.plugins.addRepository(match[1]!, match[2]!))
}

onMounted(() => void act(load))
</script>

<template>
  <PageFrame :ready="loaded">
    <section class="plugins-page" aria-label="插件管理">
      <header class="plugins-header">
        <UiIconButton class="icon-button" aria-label="返回设置" @click="navigateBack(router, '/settings')">
          <ArrowLeft />
        </UiIconButton>
        <h1>插件</h1>
        <UiButton
          class="primary import-cta"
          :loading="busy && loaded"
          :disabled="busy"
          @click="act(() => services.plugins.importLocal())"
        >
          导入插件
        </UiButton>
      </header>

      <p v-if="message" class="message" role="status">{{ message }}</p>

      <div v-if="!loaded" class="surface-card skeleton-card">
        <UiSkeleton :lines="6" />
      </div>

      <div v-else-if="!items.length" class="surface-card empty-card">
        <p class="empty-list">还没有安装插件。导入插件包或订阅 GitHub 仓库。</p>
      </div>

      <section v-else class="plugins-group" aria-label="已安装插件">
        <h2 class="group-title">已安装插件 · {{ items.length }}</h2>
        <div class="surface-card plugin-list">
          <RouterLink
            v-for="item in items"
            :key="item.manifest.id"
            :to="`/plugins/${encodeURIComponent(item.manifest.id)}`"
            class="plugin-row"
          >
            <span class="plugin-info">
              <strong>{{ item.manifest.name }}</strong>
              <span class="plugin-meta">
                <span class="version-pill">v{{ item.manifest.version }}</span>
                <span v-if="!item.enabled" class="status-pill">已停用</span>
                <span v-else-if="item.pendingVersion" class="status-pill is-update">有更新</span>
              </span>
            </span>
            <ChevronRight class="row-chevron" aria-hidden="true" />
          </RouterLink>
        </div>
      </section>

      <section class="plugins-group" aria-label="插件源订阅">
        <h2 class="group-title">扩展来源</h2>
        <div class="surface-card subscription-card">
          <UiAccordion class="subscription" label="订阅 GitHub 仓库">
            <form class="sub-form" @submit.prevent="subscribe">
              <UiTextField
                v-model="repository"
                class="is-pill repo-input"
                aria-label="GitHub 插件仓库"
                placeholder="owner/repository"
              />
              <UiButton
                type="submit"
                class="sub-btn"
                :class="{ primary: repository.trim().length > 0 }"
                :loading="busy && loaded"
                :disabled="busy"
              >
                订阅
              </UiButton>
            </form>
          </UiAccordion>
        </div>
      </section>
    </section>
  </PageFrame>
</template>

<style scoped>
.plugins-page {
  width: min(100%, 40rem);
  margin: 0.75rem auto 1.5rem;
  display: grid;
  gap: 1.35rem;
}

.plugins-header {
  display: flex;
  align-items: center;
  gap: 0.65rem;
}

.plugins-header > .icon-button {
  margin-left: -0.4rem;
}

.plugins-header h1 {
  flex: 1;
  margin: 0;
  font-size: var(--text-title, 1.25rem);
  font-weight: 600;
  letter-spacing: -0.015em;
  color: var(--ink);
}

.import-cta {
  font-size: var(--text-meta, 0.8125rem);
  padding: 0.4rem 1rem;
}

.message {
  margin: 0;
  padding: 0.65rem 1rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.plugins-group {
  display: grid;
  gap: 0.5rem;
  min-width: 0;
}

.group-title {
  margin: 0;
  padding: 0 0.35rem;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.surface-card {
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  overflow: hidden;
}

.skeleton-card,
.empty-card {
  padding: 1.25rem 1rem;
}

.empty-list {
  margin: 0;
  padding: 1rem 0.25rem;
  color: var(--muted);
  font-size: var(--text-body, 0.875rem);
  text-align: center;
}

.plugin-list {
  display: grid;
}

.plugin-row {
  position: relative;
  display: flex;
  align-items: center;
  gap: 1rem;
  min-height: 4.25rem;
  padding: 0.85rem 1rem;
  color: inherit;
  text-decoration: none;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.plugin-row + .plugin-row::before {
  content: '';
  position: absolute;
  top: 0;
  left: 1rem;
  right: 0;
  height: 1px;
  background: var(--border-subtle);
  pointer-events: none;
}

.plugin-row:hover {
  background: var(--surface-hover);
}

.plugin-row:active {
  opacity: 0.8;
}

.plugin-info {
  flex: 1;
  display: grid;
  gap: 0.35rem;
  min-width: 0;
}

.plugin-info strong {
  font-size: var(--text-body, 0.875rem);
  font-weight: 550;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.plugin-meta {
  display: inline-flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 0.35rem;
}

.version-pill,
.status-pill {
  display: inline-flex;
  align-items: center;
  padding: 0.1rem 0.5rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  font-size: 0.7rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.status-pill.is-update {
  color: var(--ink);
  border-color: var(--border-strong);
  font-weight: 550;
}

.row-chevron {
  width: 1rem;
  height: 1rem;
  color: var(--muted);
  flex-shrink: 0;
}

.subscription-card {
  padding: 0 1rem;
}

.subscription :deep(.ui-accordion-trigger) {
  color: var(--ink);
  font-size: var(--text-body, 0.875rem);
  min-height: 3.35rem;
}

.subscription :deep(.ui-accordion-inner) {
  padding: 0.25rem 0 1rem;
}

.sub-form {
  display: flex;
  align-items: center;
  gap: 0.55rem;
}

.repo-input {
  flex: 1;
  min-width: 0;
}

.sub-btn {
  font-size: var(--text-meta, 0.8125rem);
  padding: 0.4rem 1rem;
  flex-shrink: 0;
}

@media (max-width: 750px) {
  .plugins-header {
    justify-content: space-between;
  }
  .plugins-header h1 {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }
}

@media (max-width: 600px) {
  .plugins-page {
    margin-top: 0.25rem;
  }
  .import-cta,
  .sub-btn {
    min-height: 2.65rem;
  }
}
</style>
