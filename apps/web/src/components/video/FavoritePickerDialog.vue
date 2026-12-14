<script setup lang="ts">
import { computed, inject, ref, watch } from 'vue'
import { routerKey } from 'vue-router'
import { Cloud, Folder, Lock } from '@lucide/vue'
import { UiButton, UiCheckbox, UiDialog, UiSkeleton } from '@/components/ui'
import { SERVICES_KEY } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import { useCloudFavoriteStore } from '@/stores/cloudFavorites'
import { AppError } from '@/types/app'
import type { CloudFavoriteFolder } from '@/types/cloudFavorites'

export interface FavoriteFolderOption {
  nodeId: string
  label: string
  depth: number
}

const props = withDefaults(defineProps<{
  open: boolean
  videoId: string
  aid?: number | null
  favoriteFolders: FavoriteFolderOption[]
  localCheckedIds: string[]
  localPending?: boolean
  localMessage?: string
}>(), {
  aid: null,
  localPending: false,
  localMessage: '',
})

const emit = defineEmits<{
  close: []
  saveLocal: [payload: { addNodeIds: string[]; removeNodeIds: string[] }]
  cloudChanged: [payload: { favorited: boolean; delta: number }]
}>()

const services = inject(SERVICES_KEY, undefined)
const router = inject(routerKey, undefined)
const authStore = useAuthStore()
const cloudStore = useCloudFavoriteStore()

const localInitial = ref<Set<string>>(new Set())
const localDraft = ref<Set<string>>(new Set())

const cloudStatus = ref<'idle' | 'loading' | 'ready' | 'error'>('idle')
const cloudFolders = ref<CloudFavoriteFolder[]>([])
const cloudInitial = ref<Set<number>>(new Set())
const cloudDraft = ref<Set<number>>(new Set())
const cloudPending = ref(false)
const cloudError = ref('')
const cloudAuthExpired = ref(false)
const failedDeal = ref<{ addFolderIds: number[]; delFolderIds: number[] } | null>(null)

let loadToken = 0

const isAuthenticated = computed(() => authStore.status === 'authenticated')
const submitting = computed(() => props.localPending || cloudPending.value)

function syncLocalSelection() {
  localInitial.value = new Set(props.localCheckedIds)
  localDraft.value = new Set(props.localCheckedIds)
}

async function loadCloudFolders() {
  if (!props.open || !isAuthenticated.value || !services) {
    cloudStatus.value = 'idle'
    cloudFolders.value = []
    cloudInitial.value = new Set()
    cloudDraft.value = new Set()
    cloudError.value = ''
    cloudAuthExpired.value = false
    return
  }

  const token = ++loadToken
  cloudStatus.value = 'loading'
  cloudError.value = ''
  cloudAuthExpired.value = false
  failedDeal.value = null

  try {
    const result = await services.cloudFavorites.folders({
      videoId: props.videoId,
      ...(props.aid ? { aid: props.aid } : {}),
    })
    if (token !== loadToken) return
    // Defensive ownership guard: never allow picking read-only subscribed folders
    const writableFolders = result.folders.filter((folder) => folder.ownership !== 'collected')
    cloudFolders.value = writableFolders
    const checked = new Set(writableFolders.filter((folder) => folder.favState).map((folder) => folder.id))
    cloudInitial.value = checked
    cloudDraft.value = new Set(checked)
    cloudStatus.value = 'ready'
  } catch (error) {
    if (token !== loadToken) return
    const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
    cloudStatus.value = 'error'
    if (appError.code === 'AUTH_REQUIRED') {
      cloudAuthExpired.value = true
      cloudError.value = '登录状态已失效，请重新登录'
    } else {
      cloudError.value = '暂时无法加载 B 站收藏夹，请重试'
    }
  }
}

watch(
  () => [props.open, props.videoId, isAuthenticated.value] as const,
  ([isOpen]) => {
    if (!isOpen) {
      loadToken += 1
      cloudError.value = ''
      failedDeal.value = null
      return
    }
    syncLocalSelection()
    void loadCloudFolders()
  },
  { immediate: true },
)

watch(
  () => props.localCheckedIds,
  () => {
    if (props.open && !submitting.value) {
      syncLocalSelection()
    }
  },
)

function toggleLocal(nodeId: string, checked: boolean) {
  const next = new Set(localDraft.value)
  if (checked) next.add(nodeId)
  else next.delete(nodeId)
  localDraft.value = next
}

function toggleCloud(folderId: number, checked: boolean) {
  const next = new Set(cloudDraft.value)
  if (checked) next.add(folderId)
  else next.delete(folderId)
  cloudDraft.value = next
  failedDeal.value = null
  cloudError.value = ''
}

async function applyCloudDeal(addFolderIds: number[], delFolderIds: number[]): Promise<boolean> {
  if (!services) return true
  const wasFavorited = cloudInitial.value.size > 0
  const targetDraft = new Set(cloudInitial.value)
  for (const id of addFolderIds) targetDraft.add(id)
  for (const id of delFolderIds) targetDraft.delete(id)
  const nextFavorited = targetDraft.size > 0
  const delta = nextFavorited === wasFavorited ? 0 : nextFavorited ? 1 : -1

  cloudPending.value = true
  cloudError.value = ''
  cloudAuthExpired.value = false
  failedDeal.value = null
  cloudDraft.value = targetDraft
  emit('cloudChanged', { favorited: nextFavorited, delta })

  try {
    const result = await services.cloudFavorites.deal({
      videoId: props.videoId,
      ...(props.aid ? { aid: props.aid } : {}),
      addFolderIds,
      delFolderIds,
    })
    cloudInitial.value = new Set(targetDraft)
    cloudFolders.value = cloudFolders.value.map((folder) => {
      const isAdded = result.addedFolderIds.includes(folder.id)
      const isRemoved = result.removedFolderIds.includes(folder.id)
      if (!isAdded && !isRemoved) return folder
      return {
        ...folder,
        favState: isAdded ? true : false,
        mediaCount: Math.max(0, folder.mediaCount + (isAdded ? 1 : -1)),
      }
    })
    cloudStore.applyDeal(props.videoId, result.addedFolderIds, result.removedFolderIds)
    return true
  } catch (error) {
    cloudDraft.value = new Set(cloudInitial.value)
    emit('cloudChanged', { favorited: wasFavorited, delta: -delta })
    const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
    if (appError.code === 'AUTH_REQUIRED') {
      cloudAuthExpired.value = true
      cloudError.value = '登录状态已失效，请重新登录'
    } else {
      failedDeal.value = { addFolderIds, delFolderIds }
      cloudError.value = '云端收藏保存失败，请重试'
    }
    return false
  } finally {
    cloudPending.value = false
  }
}

async function onSubmit() {
  if (submitting.value) return

  const addNodeIds = [...localDraft.value].filter((id) => !localInitial.value.has(id))
  const removeNodeIds = [...localInitial.value].filter((id) => !localDraft.value.has(id))
  if (addNodeIds.length || removeNodeIds.length) {
    emit('saveLocal', { addNodeIds, removeNodeIds })
    localInitial.value = new Set(localDraft.value)
  }

  if (isAuthenticated.value && cloudStatus.value === 'ready' && services) {
    const addFolderIds = [...cloudDraft.value].filter((id) => !cloudInitial.value.has(id))
    const delFolderIds = [...cloudInitial.value].filter((id) => !cloudDraft.value.has(id))
    if (addFolderIds.length || delFolderIds.length) {
      const ok = await applyCloudDeal(addFolderIds, delFolderIds)
      if (!ok) return
    }
  }

  emit('close')
}

async function retryDeal() {
  if (!failedDeal.value || submitting.value) return
  const { addFolderIds, delFolderIds } = failedDeal.value
  const ok = await applyCloudDeal(addFolderIds, delFolderIds)
  if (ok) emit('close')
}

function goLogin() {
  emit('close')
  if (router) void router.push('/login')
}

function onClose() {
  if (submitting.value) return
  emit('close')
}
</script>

<template>
  <Transition name="dialog-motion">
    <UiDialog v-if="open" title="收藏到" @close="onClose">
      <div class="fav-picker">
      <div class="picker-sections" data-scroll-surface="y">
        <section class="picker-section" aria-label="本地收藏夹">
          <h3 class="section-heading">
            <Folder class="section-icon" aria-hidden="true" />
            <span>本地收藏夹</span>
          </h3>
          <div v-if="favoriteFolders.length" class="folder-list" data-scroll-surface="y">
            <label
              v-for="folder in favoriteFolders"
              :key="folder.nodeId"
              class="folder-row"
              :style="{ paddingLeft: `${folder.depth * 1}rem` }"
            >
              <UiCheckbox
                :model-value="localDraft.has(folder.nodeId)"
                :disabled="submitting"
                :aria-label="folder.label"
                @change="checked => toggleLocal(folder.nodeId, checked)"
              />
              <span class="folder-name">{{ folder.label }}</span>
            </label>
          </div>
          <p v-else class="section-empty">暂无本地收藏夹</p>
          <p v-if="localMessage" class="section-message" role="status">{{ localMessage }}</p>
        </section>

        <section class="picker-section" aria-label="B 站云端收藏夹">
          <h3 class="section-heading">
            <Cloud class="section-icon" aria-hidden="true" />
            <span>B 站云端收藏夹</span>
          </h3>

          <div v-if="!isAuthenticated" class="cloud-inline-state">
            <p>登录后可同步到 B 站云端收藏夹</p>
            <UiButton class="text-button" @click="goLogin">去登录</UiButton>
          </div>

          <div v-else-if="cloudStatus === 'loading'" class="cloud-skeletons" aria-busy="true" aria-label="正在加载 B 站收藏夹">
            <UiSkeleton v-for="idx in 3" :key="idx" height="2.25rem" />
          </div>

          <div v-else-if="cloudStatus === 'error'" class="cloud-inline-state" role="alert">
            <p>{{ cloudError }}</p>
            <div class="inline-actions">
              <UiButton v-if="cloudAuthExpired" class="primary" @click="goLogin">去登录</UiButton>
              <UiButton v-else class="text-button" @click="loadCloudFolders">重试</UiButton>
            </div>
          </div>

          <div v-else-if="cloudFolders.length" class="folder-list" data-scroll-surface="y">
            <label
              v-for="folder in cloudFolders"
              :key="folder.id"
              class="folder-row"
            >
              <UiCheckbox
                :model-value="cloudDraft.has(folder.id)"
                :disabled="submitting"
                :aria-label="folder.title"
                @change="checked => toggleCloud(folder.id, checked)"
              />
              <span class="folder-name">{{ folder.title }}</span>
              <Lock v-if="folder.isPrivate" class="private-lock" aria-label="私密收藏夹" title="私密收藏夹" />
              <span class="folder-count">{{ folder.mediaCount }}</span>
            </label>
          </div>

          <p v-else class="section-empty">暂无云端收藏夹</p>

          <div v-if="cloudError && cloudStatus === 'ready'" class="cloud-inline-state is-error" role="alert">
            <span>{{ cloudError }}</span>
            <div class="inline-actions">
              <UiButton v-if="cloudAuthExpired" class="text-button" @click="goLogin">去登录</UiButton>
              <UiButton v-else-if="failedDeal" class="text-button" :loading="cloudPending" @click="retryDeal">重试</UiButton>
            </div>
          </div>
        </section>
      </div>

      <footer class="dialog-actions">
        <UiButton :disabled="submitting" @click="onClose">取消</UiButton>
        <UiButton class="primary" :loading="submitting" @click="onSubmit">完成</UiButton>
      </footer>
      </div>
    </UiDialog>
  </Transition>
</template>

<style scoped>
.fav-picker {
  display: flex;
  flex-direction: column;
  max-height: calc(85dvh - 6.25rem);
  min-height: 0;
}

.picker-sections {
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  display: grid;
  gap: 1rem;
  padding-right: .15rem;
}

.picker-section {
  display: grid;
  gap: .5rem;
  padding-top: 1rem;
  border-top: 1px solid var(--border-subtle);
}

.picker-section:first-child {
  padding-top: 0;
  border-top: 0;
}

.section-heading {
  display: inline-flex;
  align-items: center;
  gap: .45rem;
  margin: 0;
  font-size: var(--text-meta, .8125rem);
  font-weight: 550;
  color: var(--muted);
}

.section-icon {
  width: .9rem;
  height: .9rem;
}

.folder-list {
  display: grid;
  gap: .2rem;
  max-height: min(11rem, 26dvh);
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
}

.folder-row {
  display: flex;
  align-items: center;
  gap: .6rem;
  min-height: 2.75rem;
  padding: .3rem .65rem;
  border-radius: var(--radius-sm, 10px);
  cursor: pointer;
  font-size: var(--text-body, .875rem);
  transition:
    background var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.folder-row:hover {
  background: var(--surface-2);
}

.folder-row:active {
  background: var(--surface-hover);
  opacity: .8;
}

.folder-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--ink);
  font-weight: 450;
}

.private-lock {
  width: .8rem;
  height: .8rem;
  color: var(--muted);
  flex-shrink: 0;
}

.folder-count {
  padding: .1rem .5rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  font-size: .72rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  flex-shrink: 0;
}

.cloud-skeletons {
  display: grid;
  gap: .5rem;
}

.cloud-inline-state {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  padding: .6rem .75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  font-size: var(--text-meta, .8125rem);
  color: var(--muted);
}

.cloud-inline-state p {
  margin: 0;
}

.cloud-inline-state.is-error {
  border-color: var(--danger);
  background: var(--danger-soft);
  color: var(--danger);
}

.inline-actions {
  display: flex;
  align-items: center;
  gap: .45rem;
  flex-shrink: 0;
}

.section-empty {
  margin: 0;
  padding: .35rem .25rem;
  font-size: var(--text-meta, .8125rem);
  color: var(--muted);
}

.section-message {
  margin: 0;
  font-size: var(--text-micro, .75rem);
  color: var(--muted);
}

.dialog-actions {
  flex-shrink: 0;
  display: flex;
  justify-content: flex-end;
  gap: .5rem;
  margin-top: .85rem;
  padding-top: .85rem;
  border-top: 1px solid var(--border-subtle);
  background: var(--surface-3);
}
</style>
