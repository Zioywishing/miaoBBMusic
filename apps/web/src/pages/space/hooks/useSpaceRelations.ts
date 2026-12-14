import {
  computed,
  getCurrentInstance,
  getCurrentScope,
  onBeforeUnmount,
  onScopeDispose,
  ref,
  toValue,
  watch,
  type MaybeRefOrGetter,
} from 'vue'
import type {
  FollowGroupDialogState,
  SpaceRelationBucketView,
  SpaceRelationsViewModel,
} from '@/pages/space/types'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { AppError } from '@/types/app'
import type { RelationTag, SpaceRelationTab, SpaceRelationUser } from '@/types/space'
import { humanizeAppError } from '@/utils/errorMessage'

const PAGE_SIZE = 20
const SEARCH_DEBOUNCE_MS = 350
export const RELATION_TAG_NAME_MAX = 16

export interface UseSpaceRelationsOptions {
  services: NativeServices
  mid: MaybeRefOrGetter<string>
  ownerName: MaybeRefOrGetter<string>
  followingCountLabel: MaybeRefOrGetter<string>
  fansCountLabel: MaybeRefOrGetter<string>
  onSelfFollowingDelta?: (delta: number) => void
  onGroupFeedback?: (message: string) => void
}

function createEmptyBucket(): SpaceRelationBucketView {
  return {
    items: [],
    page: 0,
    total: 0,
    hasMore: false,
    loading: false,
    loadingMore: false,
    status: 'idle',
    error: null,
    requiresLogin: false,
    privacyHidden: false,
    limitedByPrivacy: false,
    loaded: false,
  }
}

function createInitialFollowGroupDialog(): FollowGroupDialogState {
  return {
    open: false,
    mode: 'assign',
    targetMid: null,
    targetName: '',
    loading: false,
    saving: false,
    creating: false,
    mutatingTagId: null,
    error: '',
    selectedTagIds: [],
    deleteTarget: null,
    deleting: false,
    deleteError: '',
  }
}

function sortRelationTags(list: readonly RelationTag[]): RelationTag[] {
  const special: RelationTag[] = []
  const defaults: RelationTag[] = []
  const custom: RelationTag[] = []
  for (const tag of list) {
    if (tag.isSpecial || tag.tagId === -10) special.push(tag)
    else if (tag.isDefault || tag.tagId === 0) defaults.push(tag)
    else custom.push(tag)
  }
  return [...special, ...defaults, ...custom]
}

function charLength(value: string): number {
  return Array.from(value).length
}

export function useSpaceRelations(options: UseSpaceRelationsOptions) {
  const authStore = useAuthStore()

  const isOpen = ref(false)
  const activeTab = ref<SpaceRelationTab>('followings')
  const searchKeyword = ref('')
  const appliedKeyword = ref('')
  const followings = ref<SpaceRelationBucketView>(createEmptyBucket())
  const followers = ref<SpaceRelationBucketView>(createEmptyBucket())
  const togglingMids = ref<Set<string>>(new Set())
  const feedback = ref('')
  const feedbackRequiresLogin = ref(false)

  // Self follow-groups state (strictly 0 RPC unless isSelf+followings or explicit assign dialog)
  const tags = ref<RelationTag[]>([])
  const tagsLoading = ref(false)
  const tagsLoaded = ref(false)
  const tagsError = ref<string | null>(null)
  const activeTagId = ref<number | null>(null)
  const groupDialog = ref<FollowGroupDialogState>(createInitialFollowGroupDialog())

  const wasMutualMids = new Set<string>()
  let followingsToken = 0
  let followersToken = 0
  let tagsToken = 0
  let dialogToken = 0
  let debounceTimer: ReturnType<typeof setTimeout> | null = null

  const normalizedMid = computed(() => toValue(options.mid).trim())
  const currentUserMid = computed(() =>
    authStore.status === 'authenticated' ? authStore.user?.userId?.trim() || null : null,
  )
  const isSelf = computed(() =>
    Boolean(currentUserMid.value && normalizedMid.value && currentUserMid.value === normalizedMid.value),
  )

  function clearDebounce() {
    if (debounceTimer !== null) {
      clearTimeout(debounceTimer)
      debounceTimer = null
    }
  }

  function resetAllBuckets() {
    followingsToken += 1
    followersToken += 1
    clearDebounce()
    followings.value = createEmptyBucket()
    followers.value = createEmptyBucket()
    searchKeyword.value = ''
    appliedKeyword.value = ''
    activeTagId.value = null
    togglingMids.value = new Set()
    feedback.value = ''
    feedbackRequiresLogin.value = false
    wasMutualMids.clear()
  }

  function resetTagsState() {
    tagsToken += 1
    dialogToken += 1
    tags.value = []
    tagsLoading.value = false
    tagsLoaded.value = false
    tagsError.value = null
    activeTagId.value = null
    groupDialog.value = createInitialFollowGroupDialog()
  }

  function getBucketRef(tab: SpaceRelationTab) {
    return tab === 'followings' ? followings : followers
  }

  async function ensureTagsLoaded(force = false): Promise<RelationTag[]> {
    if (authStore.status !== 'authenticated') return []
    if (typeof options.services.relation?.tags !== 'function') return []
    if (!force && tagsLoaded.value && tags.value.length > 0) return tags.value

    const token = ++tagsToken
    tagsLoading.value = true
    tagsError.value = null
    try {
      const result = await options.services.relation.tags()
      if (token !== tagsToken) return tags.value
      tags.value = sortRelationTags(result)
      tagsLoaded.value = true
      return tags.value
    } catch (caught) {
      if (token !== tagsToken) return tags.value
      tagsError.value = humanizeAppError(caught, '加载关注分组失败，请重试')
      return tags.value
    } finally {
      if (token === tagsToken) {
        tagsLoading.value = false
      }
    }
  }

  async function loadTab(
    tab: SpaceRelationTab,
    opts: { append?: boolean; keyword?: string; tagId?: number | null } = {},
  ) {
    const mid = normalizedMid.value
    if (!mid) return
    const bucketRef = getBucketRef(tab)
    const current = bucketRef.value
    const append = Boolean(opts.append)

    if (append) {
      if (
        current.loading ||
        current.loadingMore ||
        !current.hasMore ||
        current.privacyHidden ||
        current.limitedByPrivacy
      ) {
        return
      }
    }

    const effectiveKeyword =
      tab === 'followings' && isSelf.value
        ? (opts.keyword !== undefined ? opts.keyword : appliedKeyword.value).trim()
        : ''

    const effectiveTagId =
      tab === 'followings' && isSelf.value && !effectiveKeyword
        ? (opts.tagId !== undefined ? opts.tagId : activeTagId.value)
        : null

    const nextPage = append ? Math.max(1, current.page) + 1 : 1
    const token = tab === 'followings' ? ++followingsToken : ++followersToken

    if (tab === 'followings' && !append) {
      appliedKeyword.value = effectiveKeyword
    }

    if (append) {
      bucketRef.value = {
        ...current,
        loadingMore: true,
        error: null,
        requiresLogin: false,
      }
    } else {
      bucketRef.value = {
        ...createEmptyBucket(),
        loading: true,
        status: 'loading',
      }
    }

    try {
      const result =
        tab === 'followings'
          ? effectiveTagId !== null
            ? await options.services.relation.tagMembers({
                tagId: effectiveTagId,
                page: nextPage,
                pageSize: PAGE_SIZE,
              })
            : await options.services.space.followings({
                mid,
                page: nextPage,
                pageSize: PAGE_SIZE,
                ...(effectiveKeyword ? { keyword: effectiveKeyword } : {}),
              })
          : await options.services.space.followers({
              mid,
              page: nextPage,
              pageSize: PAGE_SIZE,
            })

      const latestToken = tab === 'followings' ? followingsToken : followersToken
      if (token !== latestToken || normalizedMid.value !== mid) return

      if (result.privacyHidden) {
        bucketRef.value = {
          items: [],
          page: result.page || nextPage,
          total: 0,
          hasMore: false,
          loading: false,
          loadingMore: false,
          status: 'ready',
          error: null,
          requiresLogin: false,
          privacyHidden: true,
          limitedByPrivacy: false,
          loaded: true,
        }
        return
      }

      for (const user of result.items) {
        if (user.mutual) wasMutualMids.add(user.mid)
      }

      let mergedItems: SpaceRelationUser[]
      if (append) {
        const seen = new Set(bucketRef.value.items.map((u) => u.mid))
        mergedItems = [
          ...bucketRef.value.items,
          ...result.items.filter((u) => !seen.has(u.mid)),
        ]
      } else {
        mergedItems = [...result.items]
      }

      const limitedByPrivacy = Boolean(
        result.limitedByPrivacy ||
          (!isSelf.value &&
            !effectiveKeyword &&
            !result.hasMore &&
            result.total > mergedItems.length &&
            mergedItems.length > 0 &&
            (result.page || nextPage) >= 5),
      )

      bucketRef.value = {
        items: mergedItems,
        page: result.page || nextPage,
        total: result.total || mergedItems.length,
        hasMore: limitedByPrivacy ? false : Boolean(result.hasMore),
        loading: false,
        loadingMore: false,
        status: mergedItems.length > 0 ? 'ready' : 'empty',
        error: null,
        requiresLogin: false,
        privacyHidden: false,
        limitedByPrivacy,
        loaded: true,
      }
    } catch (caught) {
      const latestToken = tab === 'followings' ? followingsToken : followersToken
      if (token !== latestToken || normalizedMid.value !== mid) return
      const appError = caught instanceof AppError ? caught : new AppError('UNEXPECTED_ERROR', true)

      if (appError.code === 'RELATION_PRIVACY_RESTRICTED') {
        bucketRef.value = {
          items: [],
          page: nextPage,
          total: 0,
          hasMore: false,
          loading: false,
          loadingMore: false,
          status: 'ready',
          error: null,
          requiresLogin: false,
          privacyHidden: true,
          limitedByPrivacy: false,
          loaded: true,
        }
        return
      }

      if (appError.code === 'AUTH_REQUIRED') {
        bucketRef.value = {
          ...bucketRef.value,
          loading: false,
          loadingMore: false,
          status: append && bucketRef.value.items.length > 0 ? 'ready' : 'error',
          requiresLogin: true,
          error: '登录后查看完整关注与粉丝列表',
          loaded: true,
        }
        return
      }

      const humanized = humanizeAppError(
        caught,
        append && bucketRef.value.items.length > 0 ? '加载更多失败，请重试' : '暂时无法加载列表，请重试',
      )

      if (append && bucketRef.value.items.length > 0) {
        bucketRef.value = {
          ...bucketRef.value,
          loading: false,
          loadingMore: false,
          error: humanized,
        }
      } else {
        bucketRef.value = {
          ...bucketRef.value,
          loading: false,
          loadingMore: false,
          status: 'error',
          error: humanized,
          loaded: true,
        }
      }
    }
  }

  function patchUserAcrossBuckets(targetMid: string, following: boolean, mutual: boolean) {
    const updateList = (list: SpaceRelationUser[]) => {
      let changed = false
      const next = list.map((item) => {
        if (item.mid !== targetMid) return item
        changed = true
        return { ...item, following, mutual }
      })
      return changed ? next : list
    }

    const nextFollowings = updateList(followings.value.items)
    if (nextFollowings !== followings.value.items) {
      followings.value = { ...followings.value, items: nextFollowings }
    }
    const nextFollowers = updateList(followers.value.items)
    if (nextFollowers !== followers.value.items) {
      followers.value = { ...followers.value, items: nextFollowers }
    }
  }

  const actions = {
    open(tab: SpaceRelationTab) {
      isOpen.value = true
      activeTab.value = tab
      feedback.value = ''
      feedbackRequiresLogin.value = false
      if (isSelf.value && tab === 'followings') {
        void ensureTagsLoaded(false)
      }
      const bucket = getBucketRef(tab).value
      if (!bucket.loaded || bucket.status === 'error') {
        void loadTab(tab, { append: false })
      }
    },
    close() {
      isOpen.value = false
      clearDebounce()
      searchKeyword.value = ''
      const needsReset = appliedKeyword.value !== '' || activeTagId.value !== null
      appliedKeyword.value = ''
      activeTagId.value = null
      if (needsReset) {
        followingsToken += 1
        followings.value = createEmptyBucket()
      }
      feedback.value = ''
      feedbackRequiresLogin.value = false
    },
    selectTab(tab: SpaceRelationTab) {
      if (activeTab.value === tab) return
      clearDebounce()
      feedback.value = ''
      feedbackRequiresLogin.value = false
      activeTab.value = tab
      if (isSelf.value && tab === 'followings') {
        void ensureTagsLoaded(false)
      }
      const bucket = getBucketRef(tab).value
      if (!bucket.loaded || bucket.status === 'error') {
        void loadTab(tab, { append: false })
      }
    },
    selectTag(tagId: number | null) {
      if (!isSelf.value || activeTab.value !== 'followings') return
      clearDebounce()
      feedback.value = ''
      feedbackRequiresLogin.value = false

      const wasSearching = searchKeyword.value.trim().length > 0 || appliedKeyword.value.length > 0
      searchKeyword.value = ''
      appliedKeyword.value = ''

      if (
        activeTagId.value === tagId
        && !wasSearching
        && followings.value.loaded
        && followings.value.status !== 'error'
      ) {
        return
      }
      activeTagId.value = tagId
      void loadTab('followings', { append: false, keyword: '', tagId })
    },
    setSearchKeyword(raw: string) {
      if (!isSelf.value || activeTab.value !== 'followings') return
      searchKeyword.value = raw
      clearDebounce()
      debounceTimer = setTimeout(() => {
        debounceTimer = null
        if (!isOpen.value || !isSelf.value || activeTab.value !== 'followings') return
        const trimmed = searchKeyword.value.trim()
        if (trimmed === appliedKeyword.value && followings.value.loaded && followings.value.status !== 'error') {
          return
        }
        void loadTab('followings', { append: false, keyword: trimmed })
      }, SEARCH_DEBOUNCE_MS)
    },
    submitSearch() {
      clearDebounce()
      if (!isSelf.value || activeTab.value !== 'followings') return
      void loadTab('followings', { append: false, keyword: searchKeyword.value.trim() })
    },
    clearSearch() {
      clearDebounce()
      searchKeyword.value = ''
      if (!isSelf.value) return
      if (appliedKeyword.value !== '' || followings.value.status === 'error') {
        void loadTab('followings', { append: false, keyword: '' })
      }
    },
    loadMore() {
      return loadTab(activeTab.value, { append: true })
    },
    retry() {
      const tab = activeTab.value
      const bucket = getBucketRef(tab).value
      if (bucket.items.length > 0 && bucket.hasMore) {
        return loadTab(tab, { append: true })
      }
      if (isSelf.value && tab === 'followings' && !tagsLoaded.value) {
        void ensureTagsLoaded(true)
      }
      return loadTab(tab, {
        append: false,
        ...(tab === 'followings' && isSelf.value ? { keyword: searchKeyword.value.trim() } : {}),
      })
    },
    async toggleUserFollow(user: SpaceRelationUser) {
      const targetMid = user.mid.trim()
      if (!targetMid || targetMid === currentUserMid.value || togglingMids.value.has(targetMid)) return
      feedback.value = ''
      feedbackRequiresLogin.value = false

      if (authStore.status !== 'authenticated') {
        feedback.value = '请先登录后再关注或取消关注'
        feedbackRequiresLogin.value = true
        return
      }

      const prevFollowing = user.following
      const prevMutual = user.mutual
      if (prevMutual) wasMutualMids.add(targetMid)
      const nextFollowing = !prevFollowing
      const nextMutual = nextFollowing ? wasMutualMids.has(targetMid) : false

      const pending = new Set(togglingMids.value)
      pending.add(targetMid)
      togglingMids.value = pending
      patchUserAcrossBuckets(targetMid, nextFollowing, nextMutual)

      try {
        const result = await options.services.catalog.interact({
          action: nextFollowing ? 'follow' : 'unfollow',
          targetMid,
        })
        const finalFollowing =
          typeof result.following === 'boolean' ? result.following : nextFollowing
        const finalMutual = finalFollowing ? wasMutualMids.has(targetMid) : false
        patchUserAcrossBuckets(targetMid, finalFollowing, finalMutual)
        if (isSelf.value && finalFollowing !== prevFollowing) {
          options.onSelfFollowingDelta?.(finalFollowing ? 1 : -1)
          if (tagsLoaded.value) {
            void ensureTagsLoaded(true)
          }
        }
      } catch (caught) {
        patchUserAcrossBuckets(targetMid, prevFollowing, prevMutual)
        const appError = caught instanceof AppError ? caught : new AppError('UNEXPECTED_ERROR', true)
        if (appError.code === 'AUTH_REQUIRED') {
          feedback.value = '请先登录后再关注或取消关注'
          feedbackRequiresLogin.value = true
        } else {
          feedback.value = humanizeAppError(
            caught,
            nextFollowing ? '关注失败，请稍后重试' : '取消关注失败，请稍后重试',
          )
        }
      } finally {
        const nextPending = new Set(togglingMids.value)
        nextPending.delete(targetMid)
        togglingMids.value = nextPending
      }
    },

    // ---- Follow Group Dialog (Assign & Manage) ----
    async openAssignDialog(target: { mid: string; name: string }) {
      const fid = target.mid.trim()
      if (!fid || fid === currentUserMid.value) return
      if (authStore.status !== 'authenticated') return
      if (typeof options.services.relation?.userTags !== 'function') return

      const token = ++dialogToken
      groupDialog.value = {
        ...createInitialFollowGroupDialog(),
        open: true,
        mode: 'assign',
        targetMid: fid,
        targetName: target.name.trim() || `UID ${fid}`,
        loading: true,
      }

      try {
        const [, userTagsResult] = await Promise.all([
          ensureTagsLoaded(true),
          options.services.relation.userTags(fid),
        ])
        if (token !== dialogToken || !groupDialog.value.open) return
        groupDialog.value = {
          ...groupDialog.value,
          loading: false,
          selectedTagIds: userTagsResult.tagIds.filter((id) => id !== 0),
          error: '',
        }
      } catch (caught) {
        if (token !== dialogToken || !groupDialog.value.open) return
        groupDialog.value = {
          ...groupDialog.value,
          loading: false,
          error: humanizeAppError(caught, '加载关注分组失败，请重试'),
        }
      }
    },
    async openManageDialog() {
      if (authStore.status !== 'authenticated') return
      const token = ++dialogToken
      groupDialog.value = {
        ...createInitialFollowGroupDialog(),
        open: true,
        mode: 'manage',
        loading: !tagsLoaded.value,
      }
      try {
        await ensureTagsLoaded(true)
        if (token !== dialogToken || !groupDialog.value.open) return
        groupDialog.value = {
          ...groupDialog.value,
          loading: false,
          error: tagsError.value ?? '',
        }
      } catch (caught) {
        if (token !== dialogToken || !groupDialog.value.open) return
        groupDialog.value = {
          ...groupDialog.value,
          loading: false,
          error: humanizeAppError(caught, '加载关注分组失败，请重试'),
        }
      }
    },
    closeFollowGroupDialog() {
      const d = groupDialog.value
      if (d.saving || d.creating || d.deleting || d.mutatingTagId !== null) return
      dialogToken += 1
      groupDialog.value = createInitialFollowGroupDialog()
    },
    toggleDialogTag(tagId: number) {
      const d = groupDialog.value
      if (!d.open || d.mode !== 'assign' || d.loading || d.saving || tagId === 0) return
      const exists = d.selectedTagIds.includes(tagId)
      const next = exists
        ? d.selectedTagIds.filter((id) => id !== tagId)
        : [...d.selectedTagIds, tagId]
      groupDialog.value = { ...d, selectedTagIds: next, error: '' }
    },
    async createTagInline(rawName: string): Promise<boolean> {
      const d = groupDialog.value
      if (!d.open || d.creating || d.saving || d.deleting || d.mutatingTagId !== null) return false
      const trimmed = rawName.trim()
      const len = charLength(trimmed)
      if (len === 0) {
        groupDialog.value = { ...d, error: '请输入分组名称' }
        return false
      }
      if (len > RELATION_TAG_NAME_MAX) {
        groupDialog.value = { ...d, error: `分组名称不能超过 ${RELATION_TAG_NAME_MAX} 个字符` }
        return false
      }

      groupDialog.value = { ...d, creating: true, error: '' }
      try {
        const created = await options.services.relation.createTag(trimmed)
        tags.value = sortRelationTags([...tags.value.filter((t) => t.tagId !== created.tagId), created])
        tagsLoaded.value = true
        const nextSelected =
          groupDialog.value.mode === 'assign' && !groupDialog.value.selectedTagIds.includes(created.tagId)
            ? [...groupDialog.value.selectedTagIds, created.tagId]
            : groupDialog.value.selectedTagIds
        groupDialog.value = {
          ...groupDialog.value,
          creating: false,
          selectedTagIds: nextSelected,
          error: '',
        }
        return true
      } catch (caught) {
        groupDialog.value = {
          ...groupDialog.value,
          creating: false,
          error: humanizeAppError(caught, '新建分组失败，请重试'),
        }
        return false
      }
    },
    async saveAssignedTags(): Promise<boolean> {
      const d = groupDialog.value
      if (!d.open || d.mode !== 'assign' || !d.targetMid || d.loading || d.saving || d.creating) {
        return false
      }
      const fid = d.targetMid
      const nonDefault = Array.from(new Set(d.selectedTagIds.filter((id) => id !== 0)))
      const payloadTagIds = nonDefault.length > 0 ? nonDefault : [0]

      groupDialog.value = { ...d, saving: true, error: '' }
      try {
        const res = await options.services.relation.setUserTags({ fid, tagIds: payloadTagIds })
        await ensureTagsLoaded(true)

        // If drawer is currently viewing a specific tag and this UP no longer belongs to it, prune immediately
        if (
          isOpen.value
          && isSelf.value
          && activeTab.value === 'followings'
          && activeTagId.value !== null
          && !appliedKeyword.value
        ) {
          const curTag = activeTagId.value
          const belongs =
            curTag === 0
              ? res.tagIds.length === 0 || res.tagIds.includes(0)
              : res.tagIds.includes(curTag)
          if (!belongs) {
            const kept = followings.value.items.filter((item) => item.mid !== fid)
            if (kept.length !== followings.value.items.length) {
              followings.value = {
                ...followings.value,
                items: kept,
                total: Math.max(0, followings.value.total - 1),
                status: kept.length > 0 ? 'ready' : 'empty',
              }
            }
          }
        }

        const msg = res.tagIds.includes(-10) ? '已设为特别关注' : '已更新关注分组'
        groupDialog.value = createInitialFollowGroupDialog()
        if (isOpen.value) {
          feedback.value = msg
          feedbackRequiresLogin.value = false
        } else {
          options.onGroupFeedback?.(msg)
        }
        return true
      } catch (caught) {
        groupDialog.value = {
          ...groupDialog.value,
          saving: false,
          error: humanizeAppError(caught, '保存关注分组失败，请重试'),
        }
        return false
      }
    },
    async renameCustomTag(tagId: number, rawName: string): Promise<boolean> {
      const d = groupDialog.value
      if (!d.open || d.mode !== 'manage' || tagId <= 0) return false
      if (d.mutatingTagId !== null || d.creating || d.deleting) return false

      const trimmed = rawName.trim()
      const len = charLength(trimmed)
      if (len === 0) {
        groupDialog.value = { ...d, error: '请输入分组名称' }
        return false
      }
      if (len > RELATION_TAG_NAME_MAX) {
        groupDialog.value = { ...d, error: `分组名称不能超过 ${RELATION_TAG_NAME_MAX} 个字符` }
        return false
      }

      groupDialog.value = { ...d, mutatingTagId: tagId, error: '' }
      try {
        await options.services.relation.renameTag({ tagId, name: trimmed })
        tags.value = tags.value.map((t) => (t.tagId === tagId ? { ...t, name: trimmed } : t))
        await ensureTagsLoaded(true)
        groupDialog.value = { ...groupDialog.value, mutatingTagId: null, error: '' }
        return true
      } catch (caught) {
        groupDialog.value = {
          ...groupDialog.value,
          mutatingTagId: null,
          error: humanizeAppError(caught, '重命名分组失败，请重试'),
        }
        return false
      }
    },
    openDeleteTagConfirm(tag: RelationTag) {
      const d = groupDialog.value
      if (!d.open || d.mode !== 'manage' || tag.tagId <= 0 || d.deleting || d.mutatingTagId !== null) return
      groupDialog.value = {
        ...d,
        deleteTarget: tag,
        deleting: false,
        deleteError: '',
      }
    },
    closeDeleteTagConfirm() {
      const d = groupDialog.value
      if (d.deleting) return
      groupDialog.value = { ...d, deleteTarget: null, deleteError: '' }
    },
    async confirmDeleteTag(): Promise<boolean> {
      const d = groupDialog.value
      const target = d.deleteTarget
      if (!d.open || !target || target.tagId <= 0 || d.deleting) return false

      groupDialog.value = { ...d, deleting: true, deleteError: '' }
      try {
        await options.services.relation.deleteTag(target.tagId)
        tags.value = tags.value.filter((t) => t.tagId !== target.tagId)
        await ensureTagsLoaded(true)
        if (activeTagId.value === target.tagId) {
          activeTagId.value = null
          if (isOpen.value && isSelf.value && activeTab.value === 'followings') {
            void loadTab('followings', { append: false, keyword: '', tagId: null })
          }
        }
        groupDialog.value = {
          ...groupDialog.value,
          deleteTarget: null,
          deleting: false,
          deleteError: '',
        }
        feedback.value = `已删除分组「${target.name}」`
        feedbackRequiresLogin.value = false
        return true
      } catch (caught) {
        groupDialog.value = {
          ...groupDialog.value,
          deleting: false,
          deleteError: humanizeAppError(caught, '删除分组失败，请重试'),
        }
        return false
      }
    },
  }

  watch(normalizedMid, (next, prev) => {
    if (next === prev) return
    isOpen.value = false
    resetAllBuckets()
    if (groupDialog.value.open) {
      dialogToken += 1
      groupDialog.value = createInitialFollowGroupDialog()
    }
  })

  watch(
    () => [authStore.status, authStore.user?.userId],
    () => {
      resetAllBuckets()
      resetTagsState()
      if (isOpen.value) {
        if (isSelf.value && activeTab.value === 'followings') {
          void ensureTagsLoaded(false)
        }
        void loadTab(activeTab.value, { append: false })
      }
    },
  )

  if (getCurrentInstance()) {
    onBeforeUnmount(clearDebounce)
  } else if (getCurrentScope()) {
    onScopeDispose(clearDebounce)
  }

  const vm = computed<SpaceRelationsViewModel>(() => ({
    open: isOpen.value,
    activeTab: activeTab.value,
    isSelf: isSelf.value,
    currentUserMid: currentUserMid.value,
    ownerName: toValue(options.ownerName).trim(),
    followingCountLabel: toValue(options.followingCountLabel).trim(),
    fansCountLabel: toValue(options.fansCountLabel).trim(),
    searchKeyword: searchKeyword.value,
    appliedKeyword: appliedKeyword.value,
    followings: followings.value,
    followers: followers.value,
    togglingMids: togglingMids.value,
    feedback: feedback.value,
    feedbackRequiresLogin: feedbackRequiresLogin.value,
    tags: tags.value,
    tagsLoading: tagsLoading.value,
    tagsLoaded: tagsLoaded.value,
    tagsError: tagsError.value,
    activeTagId: activeTagId.value,
  }))

  return { vm, groupDialog, actions }
}
