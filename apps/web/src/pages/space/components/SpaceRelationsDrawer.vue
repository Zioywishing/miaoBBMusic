<script setup lang="ts">
import { computed, inject, nextTick, onDeactivated, ref, watch } from 'vue'
import { routeLocationKey } from 'vue-router'
import { FolderCog, Lock, Search, SlidersHorizontal, Star, X } from '@lucide/vue'
import { EditorialTabs, UiButton, UiDrawer, UiSkeleton, UiSpinner, type EditorialTabItem } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import type { SpaceRelationBucketView, SpaceRelationsViewModel } from '@/pages/space/types'
import type { SpaceRelationTab, SpaceRelationUser } from '@/types/space'

defineOptions({ name: 'SpaceRelationsDrawer' })

const props = defineProps<{
  model: SpaceRelationsViewModel
}>()

const emit = defineEmits<{
  close: []
  tabChange: [tab: SpaceRelationTab]
  searchInput: [value: string]
  submitSearch: []
  clearSearch: []
  loadMore: []
  retry: []
  selectTag: [tagId: number | null]
  openManageGroups: []
  openAssignGroup: [user: SpaceRelationUser]
  toggleFollow: [user: SpaceRelationUser]
  openUser: [mid: string]
  goLogin: []
}>()

const route = inject(routeLocationKey, null)
const bodyAnchorRef = ref<HTMLElement | null>(null)
const tagRailRef = ref<HTMLElement | null>(null)
const scrollerEl = ref<HTMLElement | undefined>(undefined)
const brokenAvatars = ref<Record<string, boolean>>({})

const drawerTitle = computed(() =>
  props.model.isSelf
    ? '我的关注与粉丝'
    : `${props.model.ownerName.trim() || 'UP 主'}的社交关系`,
)

const tabItems = computed<EditorialTabItem[]>(() => [
  {
    value: 'followings',
    label: '关注',
    badge: props.model.followingCountLabel || undefined,
  },
  {
    value: 'followers',
    label: '粉丝',
    badge: props.model.fansCountLabel || undefined,
  },
])

const activeBucket = computed<SpaceRelationBucketView>(() =>
  props.model.activeTab === 'followings' ? props.model.followings : props.model.followers,
)

const showSelfSearch = computed(
  () => props.model.isSelf && props.model.activeTab === 'followings',
)

const showSelfGroups = computed(
  () => props.model.isSelf && props.model.activeTab === 'followings',
)

const isSearchingAll = computed(
  () => showSelfGroups.value && Boolean(props.model.appliedKeyword.trim()),
)

watch(isSearchingAll, (searching) => {
  if (searching && tagRailRef.value) {
    tagRailRef.value.scrollLeft = 0
  }
})

const effectiveActiveTagId = computed<number | null>(() =>
  isSearchingAll.value ? null : (props.model.activeTagId ?? null),
)

const privacyCopy = computed(() =>
  props.model.activeTab === 'followings'
    ? '该用户已隐藏关注列表'
    : '该用户已隐藏粉丝列表',
)

const infinite = useInfiniteScroll({
  scrollerEl,
  hasMore: () =>
    props.model.open &&
    activeBucket.value.hasMore &&
    !activeBucket.value.error &&
    !activeBucket.value.privacyHidden &&
    !activeBucket.value.limitedByPrivacy,
  loading: () => activeBucket.value.loading || activeBucket.value.loadingMore,
  onLoadMore() {
    emit('loadMore')
  },
})

watch(
  () => [props.model.open, bodyAnchorRef.value] as const,
  ([open, el]) => {
    if (!open) {
      scrollerEl.value = undefined
      return
    }
    brokenAvatars.value = {}
    void nextTick(() => {
      const host = el?.closest('.modal-body')
      scrollerEl.value = host instanceof HTMLElement ? host : undefined
    })
  },
  { immediate: true },
)

function resetDrawerScrollTop() {
  const host = scrollerEl.value ?? bodyAnchorRef.value?.closest<HTMLElement>('.modal-body') ?? undefined
  if (host) {
    host.scrollTop = 0
  }
}

watch(
  [
    () => props.model.activeTab,
    () => props.model.appliedKeyword,
    () => props.model.activeTagId,
  ] as const,
  () => {
    infinite.resetAutoFills()
    resetDrawerScrollTop()
    void nextTick(() => {
      resetDrawerScrollTop()
    })
  },
)

if (route) {
  watch(
    () => route.fullPath,
    () => {
      if (props.model.open) {
        emit('close')
      }
    },
  )
}

onDeactivated(() => {
  if (props.model.open) {
    emit('close')
  }
})

function onTabChange(value: string | number) {
  const next = String(value)
  if (next === 'followings' || next === 'followers') {
    emit('tabChange', next)
  }
}

function onSearchInput(event: Event) {
  const target = event.target as HTMLInputElement | null
  emit('searchInput', target?.value ?? '')
}

function onSearchKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    if (props.model.searchKeyword.length > 0) {
      event.preventDefault()
      event.stopPropagation()
      const hostDialog = bodyAnchorRef.value?.closest('dialog')
      if (hostDialog instanceof HTMLElement) {
        hostDialog.dataset.popoverEscTs = String(Date.now())
      }
      emit('clearSearch')
    }
    return
  }
  event.stopPropagation()
  if (event.key === 'Enter') {
    event.preventDefault()
    emit('submitSearch')
  }
}

function onOpenUser(mid: string) {
  emit('close')
  emit('openUser', mid)
}

function onGoLogin() {
  emit('close')
  emit('goLogin')
}

function markAvatarBroken(mid: string) {
  brokenAvatars.value = { ...brokenAvatars.value, [mid]: true }
}

function userInitial(name: string): string {
  const trimmed = name.trim()
  return trimmed ? trimmed.slice(0, 1).toUpperCase() : 'U'
}

function relationButtonLabel(user: SpaceRelationUser): string {
  if (!user.following) return '关注'
  return user.mutual ? '互相关注' : '已关注'
}
</script>

<template>
  <UiDrawer
    v-if="model.open"
    class="space-relations-drawer"
    :title="drawerTitle"
    data-testid="space-relations-drawer"
    @close="emit('close')"
  >
    <div ref="bodyAnchorRef" class="relations-body">
      <div class="relations-sticky-head">
        <EditorialTabs
          variant="pill"
          stretch
          aria-label="关注与粉丝切换"
          :model-value="model.activeTab"
          :items="tabItems"
          @change="onTabChange"
        />

        <div
          v-if="showSelfSearch"
          class="relations-search-field"
          data-testid="relations-search-box"
        >
          <Search class="relations-search-icon" aria-hidden="true" />
          <input
            type="search"
            class="relations-search-input"
            placeholder="搜索已关注的 UP 主…"
            aria-label="搜索已关注的 UP 主"
            data-testid="relations-search-input"
            :value="model.searchKeyword"
            @input="onSearchInput"
            @keydown="onSearchKeydown"
          />
          <button
            v-if="model.searchKeyword.length > 0"
            type="button"
            class="relations-search-clear"
            aria-label="清除搜索"
            data-testid="relations-search-clear"
            @click="emit('clearSearch')"
          >
            <X aria-hidden="true" />
          </button>
        </div>

        <p
          v-if="isSearchingAll"
          class="relations-search-scope-hint"
          role="status"
          data-testid="relations-search-scope-hint"
        >
          正在全部关注中搜索
        </p>

        <div
          v-if="showSelfGroups"
          class="relations-tag-bar"
          :class="{ 'is-search-dimmed': isSearchingAll }"
          data-testid="relations-tag-bar"
        >
          <div
            v-if="model.tagsLoading && !(model.tags && model.tags.length > 0)"
            class="relations-tag-skeletons"
            aria-busy="true"
          >
            <UiSkeleton v-for="slot in 4" :key="slot" width="4.25rem" height="2rem" class="tag-pill-skeleton" />
          </div>
          <div v-else class="relations-tag-rail-wrap">
            <div
              ref="tagRailRef" class="relations-tag-rail"
              role="tablist"
              aria-label="关注分组筛选"
              data-scroll-surface="x"
              data-no-pull-refresh="true"
              data-testid="relations-tag-rail"
            >
              <button
                type="button"
                role="tab"
                class="relations-tag-pill"
                :class="{ 'is-active': effectiveActiveTagId === null }"
                :aria-selected="effectiveActiveTagId === null"
                data-testid="relations-tag-pill-all"
                @click="emit('selectTag', null)"
              >
                <span>全部关注</span>
              </button>
              <button
                v-for="tag in (model.tags ?? [])"
                :key="tag.tagId"
                type="button"
                role="tab"
                class="relations-tag-pill"
                :class="{ 'is-active': effectiveActiveTagId === tag.tagId }"
                :aria-selected="effectiveActiveTagId === tag.tagId"
                :data-testid="`relations-tag-pill-${tag.tagId}`"
                @click="emit('selectTag', tag.tagId)"
              >
                <Star
                  v-if="tag.isSpecial || tag.tagId === -10"
                  class="tag-pill-star"
                  aria-hidden="true"
                />
                <span>{{ tag.name }}</span>
                <span class="tag-pill-count">{{ tag.count }}</span>
              </button>
            </div>
          </div>
          <button
            type="button"
            class="relations-manage-tags-btn"
            aria-label="管理关注分组"
            title="管理关注分组"
            data-testid="relations-manage-tags-btn"
            @click="emit('openManageGroups')"
          >
            <SlidersHorizontal aria-hidden="true" />
          </button>
        </div>
      </div>

      <div v-if="model.feedback" class="relations-feedback" role="status" data-testid="relations-feedback">
        <span>{{ model.feedback }}</span>
        <UiButton
          v-if="model.feedbackRequiresLogin"
          class="text-button relations-feedback-login"
          @click="onGoLogin"
        >
          去登录
        </UiButton>
      </div>

      <!-- 1. Initial Skeleton -->
      <div
        v-if="activeBucket.loading && activeBucket.items.length === 0"
        class="relations-skeleton-list"
        aria-busy="true"
        data-testid="relations-skeleton"
      >
        <div v-for="i in 6" :key="i" class="relations-skeleton-row">
          <UiSkeleton width="2.5rem" height="2.5rem" class="skeleton-avatar" label="正在加载用户" />
          <div class="skeleton-copy">
            <UiSkeleton width="6.5rem" height="0.9rem" />
            <UiSkeleton width="10rem" height="0.75rem" />
          </div>
          <UiSkeleton width="4rem" height="2rem" class="skeleton-pill" />
        </div>
      </div>

      <!-- 2. Privacy Hidden (22115) -->
      <div
        v-else-if="activeBucket.privacyHidden"
        class="relations-state-card"
        role="status"
        data-testid="relations-privacy-hidden"
      >
        <Lock class="relations-state-icon" aria-hidden="true" />
        <p class="relations-state-title">{{ privacyCopy }}</p>
        <p class="relations-state-hint">受用户隐私设置保护，暂不支持查看</p>
      </div>

      <!-- 3. Auth Required (-101) -->
      <div
        v-else-if="activeBucket.requiresLogin && activeBucket.items.length === 0"
        class="relations-state-card"
        role="status"
        data-testid="relations-auth-required"
      >
        <p class="relations-state-title">{{ activeBucket.error || '登录后查看完整关注与粉丝列表' }}</p>
        <UiButton class="primary relations-state-cta" @click="onGoLogin">去登录</UiButton>
      </div>

      <!-- 4. Initial Error -->
      <div
        v-else-if="activeBucket.status === 'error' && activeBucket.items.length === 0"
        class="relations-state-card"
        role="alert"
        data-testid="relations-error"
      >
        <p class="relations-state-title">{{ activeBucket.error || '暂时无法加载列表，请重试' }}</p>
        <UiButton class="relations-state-cta" @click="emit('retry')">重试</UiButton>
      </div>

      <!-- 5. Empty / Empty Search -->
      <div
        v-else-if="activeBucket.items.length === 0"
        class="relations-state-card"
        data-testid="relations-empty"
      >
        <p class="relations-state-title">
          {{
            showSelfSearch && model.appliedKeyword
              ? `未找到名称含“${model.appliedKeyword}”的已关注 UP 主`
              : showSelfGroups && model.activeTagId !== null && model.activeTagId !== undefined
                ? '该分组暂无关注的 UP 主'
                : model.activeTab === 'followings'
                  ? '暂无关注'
                  : '暂无粉丝'
          }}
        </p>
        <UiButton
          v-if="showSelfSearch && model.appliedKeyword"
          class="text-button relations-clear-cta"
          @click="emit('clearSearch')"
        >
          清除搜索
        </UiButton>
      </div>

      <!-- 6. Relation List -->
      <template v-else>
        <ul class="relation-list" role="list" data-testid="relations-list">
          <li
            v-for="user in activeBucket.items"
            :key="user.mid"
            class="relation-user-row"
            data-testid="relation-user-row"
          >
            <button
              type="button"
              class="user-identity-btn"
              :aria-label="`进入 ${user.name} 的空间`"
              data-testid="relation-user-link"
              @click="onOpenUser(user.mid)"
            >
              <span class="user-avatar" aria-hidden="true">
                <img
                  v-if="user.avatarId && !brokenAvatars[user.mid]"
                  :src="user.avatarId"
                  alt=""
                  loading="lazy"
                  decoding="async"
                  @error="markAvatarBroken(user.mid)"
                />
                <span v-else class="user-avatar-initial">{{ userInitial(user.name) }}</span>
              </span>
              <span class="user-copy">
                <span class="user-name">{{ user.name }}</span>
                <span v-if="user.sign" class="user-sign">{{ user.sign }}</span>
              </span>
            </button>

            <div v-if="user.mid !== model.currentUserMid" class="relation-row-actions">
              <button
                type="button"
                class="relation-follow-btn"
                :class="{
                  'is-following': user.following,
                  'is-mutual': user.following && user.mutual,
                }"
                :disabled="model.togglingMids.has(user.mid)"
                :aria-pressed="user.following"
                :aria-label="`${user.following ? '取消关注' : '关注'} ${user.name}`"
                data-testid="relation-follow-btn"
                @click="emit('toggleFollow', user)"
              >
                {{ relationButtonLabel(user) }}
              </button>
              <button
                v-if="showSelfGroups && user.following"
                type="button"
                class="relation-group-btn"
                aria-label="设置关注分组"
                title="设置关注分组"
                data-testid="relation-row-group-btn"
                @click="emit('openAssignGroup', user)"
              >
                <FolderCog aria-hidden="true" />
              </button>
            </div>
          </li>
        </ul>

        <div
          v-if="activeBucket.error && activeBucket.items.length > 0"
          class="relations-inline-error"
          role="alert"
        >
          <span>{{ activeBucket.error }}</span>
          <button type="button" class="relations-inline-retry" @click="emit('retry')">点击重试</button>
        </div>

        <div :ref="infinite.setSentinel" class="relations-sentinel" aria-hidden="true" />

        <div v-if="activeBucket.loadingMore" class="relations-footer-loading" role="status">
          <UiSpinner class="relations-spinner" />
        </div>
        <p
          v-else-if="activeBucket.limitedByPrivacy"
          class="relations-footer-note"
          data-testid="relations-privacy-limit"
        >
          受 B 站隐私限制，仅可查看前 5 页
        </p>
        <p v-else-if="!activeBucket.hasMore" class="relations-footer-note">
          已经到底了
        </p>
      </template>
    </div>
  </UiDrawer>
</template>

<style scoped>
.space-relations-drawer :deep(header h2) {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.relations-body {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-content: start;
  min-width: 0;
}

.relations-sticky-head {
  position: sticky;
  top: 0;
  z-index: 2;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.625rem;
  min-width: 0;
  padding: 0 0 0.75rem;
  margin-bottom: 0.25rem;
  background: var(--surface-1);
  border-bottom: 1px solid var(--border-subtle);
}

.relations-search-field {
  display: flex;
  align-items: center;
  gap: 0.45rem;
  min-width: 0;
  min-height: 2.375rem;
  padding: 0 0.35rem 0 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.relations-search-field:focus-within {
  border-color: var(--focus);
  background: var(--surface-1);
}

.relations-search-icon {
  width: 0.95rem;
  height: 0.95rem;
  color: var(--muted);
  flex-shrink: 0;
}

.relations-search-input {
  flex: 1 1 auto;
  min-width: 0;
  width: 100%;
  min-height: 2.25rem;
  padding: 0.25rem 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.4;
}

.relations-search-input:focus {
  outline: none;
}

.relations-search-input::placeholder {
  color: var(--ink-tertiary, var(--muted));
}

.relations-search-input::-webkit-search-cancel-button {
  -webkit-appearance: none;
  appearance: none;
}

.relations-search-clear {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2rem;
  height: 2rem;
  min-width: 2rem;
  min-height: 2rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  flex-shrink: 0;
}

.relations-search-clear:hover {
  background: var(--surface-hover);
  color: var(--ink);
}

.relations-search-clear svg {
  width: 0.875rem;
  height: 0.875rem;
}

.relations-feedback {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  margin: 0.5rem 0 0.25rem;
  padding: 0.5rem 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  color: var(--ink-secondary);
  font-size: var(--text-meta, 0.8125rem);
}

.relations-feedback-login {
  min-height: 2rem;
  padding: 0.2rem 0.55rem;
  color: var(--ink);
  font-weight: 550;
  font-size: var(--text-meta, 0.8125rem);
}

.relations-skeleton-list {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
}

.relations-skeleton-row {
  display: grid;
  grid-template-columns: 2.5rem minmax(0, 1fr) auto;
  align-items: center;
  gap: 0.75rem;
  padding: 0.7rem 0.25rem;
  border-bottom: 1px solid var(--border-subtle);
}

.skeleton-avatar :deep(.ui-skeleton-line) {
  border-radius: 50%;
}

.skeleton-pill :deep(.ui-skeleton-line) {
  border-radius: var(--radius-pill, 999px);
}

.skeleton-copy {
  display: grid;
  gap: 0.35rem;
  min-width: 0;
}

.relations-state-card {
  display: grid;
  justify-items: center;
  text-align: center;
  gap: 0.45rem;
  margin-top: 1rem;
  padding: 2rem 1.25rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
}

.relations-state-icon {
  width: 1.25rem;
  height: 1.25rem;
  color: var(--muted);
  margin-bottom: 0.15rem;
}

.relations-state-title {
  margin: 0;
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  color: var(--ink-secondary);
  line-height: 1.5;
}

.relations-state-hint {
  margin: 0;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  line-height: 1.45;
}

.relations-state-cta {
  margin-top: 0.4rem;
  border-radius: var(--radius-pill, 999px);
}

.relations-clear-cta {
  margin-top: 0.2rem;
  color: var(--ink);
  font-weight: 500;
}

.relation-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
}

.relation-user-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 0.65rem;
  min-width: 0;
  padding: 0.65rem 0.4rem;
  border-bottom: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  transition: background var(--motion-duration) var(--motion-easing);
}

.relation-user-row:last-child {
  border-bottom-color: transparent;
}

.relation-user-row:hover {
  background: var(--surface-hover);
}

.user-identity-btn {
  display: grid;
  grid-template-columns: 2.5rem minmax(0, 1fr);
  align-items: center;
  gap: 0.7rem;
  min-width: 0;
  padding: 0;
  border: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.user-identity-btn:active {
  opacity: 0.78;
}

.user-identity-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
  border-radius: var(--radius-xs, 6px);
}

.user-avatar {
  display: grid;
  place-items: center;
  width: 2.5rem;
  height: 2.5rem;
  border-radius: 50%;
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--muted);
  overflow: hidden;
  flex-shrink: 0;
}

.user-avatar img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.user-avatar-initial {
  font-size: 0.875rem;
  font-weight: 600;
}

.user-copy {
  display: grid;
  gap: 0.14rem;
  min-width: 0;
}

.user-name {
  font-size: var(--text-body, 0.875rem);
  font-weight: 600;
  color: var(--ink);
  line-height: 1.35;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.user-sign {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  line-height: 1.35;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.relations-search-scope-hint {
  margin: -0.2rem 0 0;
  padding-left: 0.15rem;
  font-size: 0.72rem;
  color: var(--muted);
  line-height: 1.35;
}

.relations-tag-bar {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 0.4rem;
  min-width: 0;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.relations-tag-bar.is-search-dimmed {
  opacity: 0.52;
}

.relations-tag-skeletons {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  overflow: clip;
  min-width: 0;
}

.tag-pill-skeleton {
  border-radius: var(--radius-pill, 999px);
  flex: 0 0 auto;
}

.relations-tag-rail-wrap {
  position: relative;
  min-width: 0;
  overflow: clip;
}

.relations-tag-rail {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  overflow-x: auto;
  overflow-y: clip;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
  padding: 0.1rem 1.5rem 0.1rem 0;
  -webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.5rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.5rem), transparent 100%);
}

.relations-tag-rail::-webkit-scrollbar {
  display: none;
}

.relations-tag-pill {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  flex: 0 0 auto;
  height: 2rem;
  padding: 0 0.7rem;
  border-radius: var(--radius-pill, 999px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--ink-secondary);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.relations-tag-pill:hover {
  background: var(--surface-hover);
  color: var(--ink);
}

.relations-tag-pill.is-active {
  background: var(--cta-bg);
  color: var(--cta-ink);
  border-color: transparent;
  font-weight: 600;
}

.relations-tag-pill:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 1px;
}

.tag-pill-star {
  width: 0.75rem;
  height: 0.75rem;
  flex-shrink: 0;
}

.tag-pill-count {
  font-size: 0.7rem;
  opacity: 0.72;
  font-variant-numeric: tabular-nums;
}

.relations-manage-tags-btn {
  display: grid;
  place-items: center;
  width: 2rem;
  height: 2rem;
  min-width: 2rem;
  min-height: 2rem;
  padding: 0;
  border-radius: var(--radius-pill, 999px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--ink-secondary);
  cursor: pointer;
  flex-shrink: 0;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing);
}

.relations-manage-tags-btn:hover {
  background: var(--surface-hover);
  border-color: var(--border-strong);
  color: var(--ink);
}

.relations-manage-tags-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 1px;
}

.relations-manage-tags-btn svg {
  width: 0.9rem;
  height: 0.9rem;
}

.relation-row-actions {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  flex-shrink: 0;
}

.relation-group-btn {
  position: relative;
  display: grid;
  place-items: center;
  width: 2.125rem;
  height: 2.125rem;
  min-width: 2.125rem;
  min-height: 2.125rem;
  padding: 0;
  border-radius: var(--radius-pill, 999px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--ink-secondary);
  cursor: pointer;
  flex-shrink: 0;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing);
}

.relation-group-btn::after {
  content: '';
  position: absolute;
  inset: -0.32rem;
}

.relation-group-btn:hover {
  background: var(--surface-hover);
  border-color: var(--border-strong);
  color: var(--ink);
}

.relation-group-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 1px;
}

.relation-group-btn svg {
  width: 0.9rem;
  height: 0.9rem;
}

.relation-follow-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2.125rem;
  padding: 0 0.75rem;
  border: 1px solid transparent;
  border-radius: var(--radius-pill, 999px);
  background: var(--cta-bg);
  color: var(--cta-ink);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 550;
  line-height: 1;
  white-space: nowrap;
  flex-shrink: 0;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.relation-follow-btn:hover:not(:disabled) {
  background: var(--cta-hover, var(--cta-bg));
}

.relation-follow-btn.is-following {
  background: var(--surface-2);
  color: var(--ink-secondary);
  border-color: var(--border-subtle);
}

.relation-follow-btn.is-following:hover:not(:disabled) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
  color: var(--ink);
}

.relation-follow-btn:active:not(:disabled) {
  opacity: 0.78;
}

.relation-follow-btn:disabled {
  opacity: 0.55;
  cursor: default;
}

.relation-follow-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.relations-inline-error {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  margin-top: 0.5rem;
  padding: 0.5rem 0.75rem;
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
}

.relations-inline-retry {
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-weight: 550;
  cursor: pointer;
  padding: 0.25rem 0.4rem;
}

.relations-sentinel {
  width: 100%;
  height: 1px;
}

.relations-footer-loading {
  display: flex;
  justify-content: center;
  padding: 0.9rem 0 0.4rem;
}

.relations-spinner {
  width: 0.95rem;
  height: 0.95rem;
  color: var(--muted);
}

.relations-footer-note {
  margin: 0;
  padding: 0.9rem 0 0.4rem;
  text-align: center;
  font-size: var(--text-micro, 0.75rem);
  color: var(--ink-tertiary, var(--muted));
  line-height: 1.45;
}

@media (max-width: 600px), (pointer: coarse) {
  .relations-search-field {
    min-height: 2.625rem;
  }

  .relations-tag-pill {
    height: auto;
    min-height: 2.25rem;
  }

  .relations-manage-tags-btn {
    width: 2.25rem;
    height: 2.25rem;
    min-width: 2.25rem;
    min-height: 2.25rem;
  }

  .relation-follow-btn {
    min-height: 2.375rem;
  }
}

@media (max-width: 360px) {
  .relation-user-row {
    gap: 0.45rem;
    padding: 0.6rem 0.2rem;
  }

  .user-identity-btn {
    grid-template-columns: 2.25rem minmax(0, 1fr);
    gap: 0.5rem;
  }

  .user-avatar {
    width: 2.25rem;
    height: 2.25rem;
  }

  .relation-follow-btn {
    padding: 0 0.55rem;
    max-width: 4.5rem;
  }
}
</style>
