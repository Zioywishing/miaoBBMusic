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
import type { SpaceRelationBucketView, SpaceRelationsViewModel } from '@/pages/space/types'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { AppError } from '@/types/app'
import type { SpaceRelationTab, SpaceRelationUser } from '@/types/space'

const PAGE_SIZE = 20
const SEARCH_DEBOUNCE_MS = 350

export interface UseSpaceRelationsOptions {
  services: NativeServices
  mid: MaybeRefOrGetter<string>
  ownerName: MaybeRefOrGetter<string>
  followingCountLabel: MaybeRefOrGetter<string>
  fansCountLabel: MaybeRefOrGetter<string>
  onSelfFollowingDelta?: (delta: number) => void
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

  const wasMutualMids = new Set<string>()
  let followingsToken = 0
  let followersToken = 0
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
    togglingMids.value = new Set()
    feedback.value = ''
    feedbackRequiresLogin.value = false
    wasMutualMids.clear()
  }

  function getBucketRef(tab: SpaceRelationTab) {
    return tab === 'followings' ? followings : followers
  }

  async function loadTab(
    tab: SpaceRelationTab,
    opts: { append?: boolean; keyword?: string } = {},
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
          ? await options.services.space.followings({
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

      if (append && bucketRef.value.items.length > 0) {
        bucketRef.value = {
          ...bucketRef.value,
          loading: false,
          loadingMore: false,
          error: '加载更多失败，请重试',
        }
      } else {
        bucketRef.value = {
          ...bucketRef.value,
          loading: false,
          loadingMore: false,
          status: 'error',
          error: '暂时无法加载列表，请重试',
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
      const bucket = getBucketRef(tab).value
      if (!bucket.loaded || bucket.status === 'error') {
        void loadTab(tab, { append: false })
      }
    },
    close() {
      isOpen.value = false
      clearDebounce()
      searchKeyword.value = ''
      if (appliedKeyword.value !== '') {
        appliedKeyword.value = ''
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
      const bucket = getBucketRef(tab).value
      if (!bucket.loaded || bucket.status === 'error') {
        void loadTab(tab, { append: false })
      }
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
        }
      } catch (caught) {
        patchUserAcrossBuckets(targetMid, prevFollowing, prevMutual)
        const appError = caught instanceof AppError ? caught : new AppError('UNEXPECTED_ERROR', true)
        if (appError.code === 'AUTH_REQUIRED') {
          feedback.value = '请先登录后再关注或取消关注'
          feedbackRequiresLogin.value = true
        } else {
          feedback.value = nextFollowing ? '关注失败，请重试' : '取消关注失败，请重试'
        }
      } finally {
        const done = new Set(togglingMids.value)
        done.delete(targetMid)
        togglingMids.value = done
      }
    },
  }

  watch(normalizedMid, (nextMid, prevMid) => {
    if (nextMid !== prevMid) {
      isOpen.value = false
      resetAllBuckets()
    }
  })

  watch(currentUserMid, (nextUid, prevUid) => {
    if (nextUid !== prevUid) {
      resetAllBuckets()
      if (isOpen.value) {
        void loadTab(activeTab.value, { append: false })
      }
    }
  })

  if (getCurrentInstance()) {
    onBeforeUnmount(clearDebounce)
  }
  if (getCurrentScope()) {
    onScopeDispose(clearDebounce)
  }

  const vm = computed<SpaceRelationsViewModel>(() => ({
    open: isOpen.value,
    activeTab: activeTab.value,
    isSelf: isSelf.value,
    currentUserMid: currentUserMid.value,
    ownerName: toValue(options.ownerName),
    followingCountLabel: toValue(options.followingCountLabel),
    fansCountLabel: toValue(options.fansCountLabel),
    searchKeyword: searchKeyword.value,
    appliedKeyword: appliedKeyword.value,
    followings: followings.value,
    followers: followers.value,
    togglingMids: togglingMids.value,
    feedback: feedback.value,
    feedbackRequiresLogin: feedbackRequiresLogin.value,
  }))

  return { vm, actions }
}
