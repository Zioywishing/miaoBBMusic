<script setup lang="ts">
import { computed, getCurrentInstance, inject, onBeforeUnmount, ref, watch, type ComponentPublicInstance } from 'vue'
import type { Pinia } from 'pinia'
import { routerKey } from 'vue-router'
import {
  BookmarkX,
  Check,
  ChevronDown,
  Clock,
  Coins,
  Heart,
  Link2,
  ListPlus,
  MoreHorizontal,
  Sparkles,
  Star,
  ThumbsUp,
  UserCheck,
  UserPlus,
} from '@lucide/vue'
import ModalDialog from '@/components/ModalDialog.vue'
import { UiButton, UiCheckbox } from '@/components/ui'
import { useServices } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import { useSettingsStore } from '@/stores/settings'
import { usePlayerStore } from '@/stores/player'
import { usePgcFollowStore } from '@/stores/pgcFollow'
import { useWatchLaterStore } from '@/stores/watchLater'
import { AppError, type PgcMeta, type VideoRelationModel, type VideoStatsModel } from '@/types/app'
import { humanizeAppError } from '@/utils/errorMessage'
import { buildBilibiliShareUrl, formatTimestampClock } from '@/utils/bilibiliUrl'
import type { PgcFollowStatus, PgcFollowStatusFilter } from '@/types/pgcFollow'
import type { WatchLaterItem } from '@/types/watchLater'

const props = withDefaults(
  defineProps<{
    videoId: string
    bvid?: string
    aid?: number | null
    title?: string
    coverUrl?: string
    partNumber?: number | null
    authorId?: string | null
    authorName: string
    authorAvatar?: string | null
    plays?: number
    danmakuCount?: number | null
    pubdate?: number | null
    stats?: VideoStatsModel | null
    relation?: VideoRelationModel | null
    pgc?: PgcMeta | null
    alreadyFavorite: boolean
    disabled?: boolean
  }>(),
  {
    bvid: '',
    aid: null,
    title: '',
    coverUrl: '',
    partNumber: 1,
    authorId: null,
    authorAvatar: null,
    plays: 0,
    danmakuCount: null,
    pubdate: null,
    stats: null,
    relation: null,
    pgc: null,
    disabled: false,
  },
)

const emit = defineEmits<{
  openFavorite: []
  addQueue: []
  openSpace: [mid: string]
  relationChange: [relation: VideoRelationModel, stats: VideoStatsModel | null]
  pgcFollowChange: [following: boolean]
}>()

const services = useServices()
const authStore = useAuthStore()
const settingsStore = useSettingsStore()
const watchLaterStore = useWatchLaterStore()
const pgcFollowStore = usePgcFollowStore()
const activePinia = (getCurrentInstance()?.appContext.config.globalProperties.$pinia as Pinia | undefined) ?? null
const playerStore = activePinia ? usePlayerStore(activePinia) : null
const router = inject(routerKey, undefined)

const moreBtnRef = ref<HTMLButtonElement | null>(null)
const morePopoverRef = ref<HTMLElement | null>(null)
const moreMenuOpen = ref(false)
const moreMenuAbove = ref(false)
const pgcFollowBtnRef = ref<ComponentPublicInstance | HTMLElement | null>(null)
const pgcStatusPopoverRef = ref<HTMLElement | null>(null)
const pgcStatusMenuOpen = ref(false)
const pgcStatusMenuAbove = ref(false)
const avatarBroken = ref(false)
const liked = ref(false)
const coined = ref(0)
const favorited = ref(false)
const following = ref(false)
const localFollowStatus = ref<PgcFollowStatusFilter>(0)

const likeCount = ref(0)
const coinCount = ref(0)
const favoriteCount = ref(0)

const pendingAction = ref<'' | 'like' | 'coin' | 'triple' | 'follow' | 'pgcStatus' | 'watchLater'>('')
const inWatchLater = computed(() => watchLaterStore.hasVideo(props.videoId))
const currentSeconds = computed(() => {
  const session = playerStore?.session
  if (!session || session.videoId !== props.videoId) return 0
  return Math.max(0, Math.floor(session.positionMs / 1000))
})
const currentTimestampLabel = computed(() => formatTimestampClock(currentSeconds.value))
const feedback = ref('')
const feedbackNeedsLogin = ref(false)
const feedbackError = ref(false)

const coinDialogOpen = ref(false)
const coinAmount = ref<1 | 2>(1)
const coinSelectLike = ref(true)
const queuedFlash = ref(false)
let queuedTimer: ReturnType<typeof setTimeout> | null = null
let statusTimer: ReturnType<typeof setTimeout> | null = null
let syncedPgcSeasonId: number | null = null

function syncFromProps() {
  avatarBroken.value = false
  liked.value = Boolean(props.relation?.liked)
  coined.value = props.relation?.coined ?? 0
  favorited.value = Boolean(props.relation?.favorited)
  following.value = props.pgc ? Boolean(props.pgc.following) : Boolean(props.relation?.following)
  const nextSeasonId = props.pgc?.seasonId ?? null
  const sameSeason = nextSeasonId !== null && nextSeasonId === syncedPgcSeasonId
  syncedPgcSeasonId = nextSeasonId
  const rawStatus = props.pgc?.followStatus
  if (!props.pgc?.following) {
    localFollowStatus.value = 0
  } else if (rawStatus === 1 || rawStatus === 2 || rawStatus === 3) {
    localFollowStatus.value = rawStatus
  } else if (!sameSeason) {
    localFollowStatus.value = 0
  }
  likeCount.value = props.stats?.like ?? 0
  coinCount.value = props.stats?.coin ?? 0
  favoriteCount.value = props.stats?.favorite ?? 0
}

watch(
  () => [props.videoId, props.relation, props.stats, props.pgc?.seasonId, props.pgc?.following, props.pgc?.followStatus] as const,
  () => {
    syncFromProps()
  },
  { immediate: true },
)

watch(
  () => props.videoId,
  () => {
    pendingAction.value = ''
    feedback.value = ''
    feedbackNeedsLogin.value = false
    feedbackError.value = false
    coinDialogOpen.value = false
    moreMenuOpen.value = false
    pgcStatusMenuOpen.value = false
    queuedFlash.value = false
  },
)

function onGlobalKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape') return
  if (pgcStatusMenuOpen.value) {
    event.preventDefault()
    event.stopPropagation()
    closePgcStatusMenu(true)
    return
  }
  if (moreMenuOpen.value) {
    event.preventDefault()
    event.stopPropagation()
    closeMoreMenu(true)
  }
}

function onGlobalViewportChange(event: Event) {
  if (!moreMenuOpen.value && !pgcStatusMenuOpen.value) return
  if (event.type === 'scroll') {
    const target = event.target
    if (
      target instanceof Node
      && (morePopoverRef.value?.contains(target) || pgcStatusPopoverRef.value?.contains(target))
    ) {
      return
    }
  }
  if (moreMenuOpen.value) closeMoreMenu(false)
  if (pgcStatusMenuOpen.value) closePgcStatusMenu(false)
}

watch(() => moreMenuOpen.value || pgcStatusMenuOpen.value, (open) => {
  if (typeof document === 'undefined') return
  if (open) {
    document.addEventListener('keydown', onGlobalKeydown, true)
    document.addEventListener('scroll', onGlobalViewportChange, true)
    if (typeof window !== 'undefined') {
      window.addEventListener('resize', onGlobalViewportChange)
    }
  } else {
    document.removeEventListener('keydown', onGlobalKeydown, true)
    document.removeEventListener('scroll', onGlobalViewportChange, true)
    if (typeof window !== 'undefined') {
      window.removeEventListener('resize', onGlobalViewportChange)
    }
  }
})

const isPgc = computed(() => Boolean(props.pgc))
const canAidInteract = computed(() => !props.pgc || props.pgc.canInteract)
const PGC_STATUS_OPTIONS: ReadonlyArray<{ value: PgcFollowStatus; label: string }> = [
  { value: 1, label: '想看' },
  { value: 2, label: '在看' },
  { value: 3, label: '看过' },
]

const pgcFollowVerb = computed(() =>
  props.pgc && (props.pgc.seasonType === 1 || props.pgc.seasonType === 4) ? '追番' : '追剧',
)

const pgcFollowedLabel = computed(() => {
  if (localFollowStatus.value === 1) return '想看'
  if (localFollowStatus.value === 2) return '在看'
  if (localFollowStatus.value === 3) return '看过'
  return `已${pgcFollowVerb.value}`
})
const pgcTypeLabel = computed(() => {
  switch (props.pgc?.seasonType) {
    case 1:
      return '番剧'
    case 2:
      return '电影'
    case 3:
      return '纪录片'
    case 4:
      return '国创'
    case 5:
      return '电视剧'
    case 7:
      return '综艺'
    default:
      return ''
  }
})
const displayCreatorName = computed(
  () => props.authorName.trim() || props.pgc?.seasonTitle?.trim() || '',
)
function formatPublishStatus(raw?: string | null): string {
  const trimmed = raw?.trim() ?? ''
  if (!trimmed) return ''
  return trimmed
    .replace(/\s*[,，]+\s*/g, ' · ')
    .replace(/(?:\s*·\s*){2,}/g, ' · ')
    .replace(/^(?:\s*·\s*)|(?:\s*·\s*)$/g, '')
}

const normalizedPublishStatus = computed(() => formatPublishStatus(props.pgc?.publishStatus))

const pgcSubtitle = computed(() => {
  if (!props.pgc) return ''
  const parts: string[] = []
  if (pgcTypeLabel.value) parts.push(pgcTypeLabel.value)
  if (normalizedPublishStatus.value) {
    parts.push(normalizedPublishStatus.value)
  } else if (props.pgc.ratingScore?.trim()) {
    parts.push(`${props.pgc.ratingScore.trim()}分`)
  }
  return parts.join(' · ')
})
const displayAvatarUrl = computed(() => props.authorAvatar || (props.pgc ? props.coverUrl : null) || null)
const displayBvid = computed(() => props.bvid || props.videoId)
const canShareLink = computed(() => Boolean(props.pgc?.epId || displayBvid.value))
const isFavorited = computed(() => favorited.value || props.alreadyFavorite)
const isTripled = computed(() => liked.value && coined.value > 0 && isFavorited.value)
const alreadyCloudTripled = computed(() => liked.value && coined.value > 0 && favorited.value)

const HOLD_GRACE_MS = 180
const HOLD_TRIGGER_MS = 750
const HOLD_DURATION_MS = HOLD_TRIGGER_MS - HOLD_GRACE_MS
const HOLD_MOVE_CANCEL_PX = 12
const HOLD_RING_RADIUS = 9.5
const HOLD_RING_CIRCUMFERENCE = 2 * Math.PI * HOLD_RING_RADIUS
const HOLD_SUPPRESS_CLICK_MS = 400
const TRIPLE_BURST_MS = 180

type TripleHoldState = 'idle' | 'arming' | 'holding' | 'triggered'

const holdState = ref<TripleHoldState>('idle')
const holdProgress = ref(0)
const tripleBurst = ref(false)
const holdRingDashOffset = computed(() =>
  (HOLD_RING_CIRCUMFERENCE * (1 - Math.max(0, Math.min(1, holdProgress.value)))).toFixed(2),
)

let holdPointerId: number | null = null
let holdStartX = 0
let holdStartY = 0
let holdStartedAt = 0
let holdGraceTimer: ReturnType<typeof setTimeout> | null = null
let holdTriggerTimer: ReturnType<typeof setTimeout> | null = null
let holdRafId: number | null = null
let suppressNextClick = false
let suppressClickTimer: ReturnType<typeof setTimeout> | null = null
let tripleBurstTimer: ReturnType<typeof setTimeout> | null = null
let holdWindowBlurBound = false

function clearSuppressClickTimer() {
  if (suppressClickTimer) {
    clearTimeout(suppressClickTimer)
    suppressClickTimer = null
  }
}

function clearTripleBurstTimer() {
  if (tripleBurstTimer) {
    clearTimeout(tripleBurstTimer)
    tripleBurstTimer = null
  }
}

function unbindHoldWindowBlur() {
  if (holdWindowBlurBound && typeof window !== 'undefined') {
    window.removeEventListener('blur', onHoldWindowBlur)
    holdWindowBlurBound = false
  }
}

function stopHoldRaf() {
  if (holdRafId !== null && typeof cancelAnimationFrame === 'function') {
    cancelAnimationFrame(holdRafId)
  }
  holdRafId = null
}

function cancelTripleHold() {
  if (holdGraceTimer) {
    clearTimeout(holdGraceTimer)
    holdGraceTimer = null
  }
  if (holdTriggerTimer) {
    clearTimeout(holdTriggerTimer)
    holdTriggerTimer = null
  }
  stopHoldRaf()
  unbindHoldWindowBlur()
  holdPointerId = null
  holdState.value = 'idle'
  holdProgress.value = 0
}

let holdSuppressedPointerActive = false

function armSuppressClickExpiry() {
  clearSuppressClickTimer()
  suppressClickTimer = setTimeout(() => {
    suppressNextClick = false
    holdSuppressedPointerActive = false
    suppressClickTimer = null
  }, HOLD_SUPPRESS_CLICK_MS)
}

function onHoldWindowBlur() {
  const wasHolding = holdState.value === 'holding'
  cancelTripleHold()
  if (wasHolding || holdSuppressedPointerActive) {
    holdSuppressedPointerActive = false
    suppressNextClick = true
    armSuppressClickExpiry()
  }
}

function canArmTripleHold(): boolean {
  if (props.disabled || !canAidInteract.value || Boolean(pendingAction.value)) return false
  if (authStore.status !== 'authenticated') return false
  if (alreadyCloudTripled.value) return false
  return true
}

function tickHoldProgress() {
  if (holdState.value !== 'holding') {
    holdRafId = null
    return
  }
  const elapsed = Math.max(0, Date.now() - holdStartedAt)
  holdProgress.value = Math.min(1, elapsed / HOLD_DURATION_MS)
  if (holdProgress.value < 1 && typeof requestAnimationFrame === 'function') {
    holdRafId = requestAnimationFrame(tickHoldProgress)
  } else {
    holdRafId = null
  }
}

function completeTripleHold() {
  cancelTripleHold()
  if (!canArmTripleHold()) return
  suppressNextClick = true
  holdSuppressedPointerActive = true
  clearSuppressClickTimer()
  tripleBurst.value = true
  clearTripleBurstTimer()
  tripleBurstTimer = setTimeout(() => {
    tripleBurst.value = false
    tripleBurstTimer = null
  }, TRIPLE_BURST_MS)
  void triggerTriple()
}

function onLikePointerDown(event: PointerEvent) {
  suppressNextClick = false
  holdSuppressedPointerActive = false
  clearSuppressClickTimer()
  if (!canArmTripleHold()) return
  if (typeof event.button === 'number' && event.button !== 0 && event.pointerType !== 'touch') {
    return
  }
  cancelTripleHold()
  holdPointerId = typeof event.pointerId === 'number' ? event.pointerId : null
  holdStartX = typeof event.clientX === 'number' ? event.clientX : 0
  holdStartY = typeof event.clientY === 'number' ? event.clientY : 0
  holdState.value = 'arming'
  holdProgress.value = 0

  if (typeof window !== 'undefined' && !holdWindowBlurBound) {
    window.addEventListener('blur', onHoldWindowBlur)
    holdWindowBlurBound = true
  }

  holdGraceTimer = setTimeout(() => {
    holdGraceTimer = null
    if (holdState.value !== 'arming' || !canArmTripleHold()) {
      cancelTripleHold()
      return
    }
    holdState.value = 'holding'
    holdStartedAt = Date.now()
    holdProgress.value = 0
    if (typeof requestAnimationFrame === 'function') {
      holdRafId = requestAnimationFrame(tickHoldProgress)
    }
    holdTriggerTimer = setTimeout(() => {
      holdTriggerTimer = null
      completeTripleHold()
    }, HOLD_DURATION_MS)
  }, HOLD_GRACE_MS)
}

function onLikePointerMove(event: PointerEvent) {
  if (holdState.value !== 'arming' && holdState.value !== 'holding') return
  if (holdPointerId !== null && typeof event.pointerId === 'number' && event.pointerId !== holdPointerId) {
    return
  }
  const clientX = typeof event.clientX === 'number' ? event.clientX : holdStartX
  const clientY = typeof event.clientY === 'number' ? event.clientY : holdStartY
  if (Math.hypot(clientX - holdStartX, clientY - holdStartY) > HOLD_MOVE_CANCEL_PX) {
    const wasHolding = holdState.value === 'holding'
    cancelTripleHold()
    if (wasHolding) {
      suppressNextClick = true
      armSuppressClickExpiry()
    }
  }
}

function onLikePointerUp(event: PointerEvent) {
  if (holdPointerId !== null && typeof event.pointerId === 'number' && event.pointerId !== holdPointerId) {
    return
  }
  const wasHolding = holdState.value === 'holding'
  cancelTripleHold()
  if (wasHolding || holdSuppressedPointerActive) {
    holdSuppressedPointerActive = false
    suppressNextClick = true
    armSuppressClickExpiry()
  }
}

function onLikePointerCancel() {
  const wasHolding = holdState.value === 'holding'
  cancelTripleHold()
  if (wasHolding || holdSuppressedPointerActive) {
    holdSuppressedPointerActive = false
    suppressNextClick = true
    armSuppressClickExpiry()
  }
}

function onLikePointerLeave() {
  const wasHolding = holdState.value === 'holding'
  if (holdState.value === 'arming' || holdState.value === 'holding') {
    cancelTripleHold()
  }
  if (wasHolding || holdSuppressedPointerActive) {
    holdSuppressedPointerActive = false
    suppressNextClick = true
    armSuppressClickExpiry()
  }
}

function onLikeClick() {
  if (suppressNextClick) {
    suppressNextClick = false
    holdSuppressedPointerActive = false
    clearSuppressClickTimer()
    return
  }
  cancelTripleHold()
  void toggleLike()
}

watch(
  () => [props.videoId, props.disabled, canAidInteract.value, authStore.status] as const,
  () => {
    cancelTripleHold()
    suppressNextClick = false
    clearSuppressClickTimer()
    tripleBurst.value = false
    clearTripleBurstTimer()
  },
)
const avatarInitial = computed(() => {
  const trimmed = displayCreatorName.value.trim()
  return trimmed ? trimmed.slice(0, 1).toUpperCase() : 'U'
})

const viewCount = computed(() => props.stats?.view ?? props.plays ?? 0)
const danmakuTotal = computed(() => props.stats?.danmaku ?? props.danmakuCount ?? null)
const pubdateLabel = computed(() => (props.pubdate ? formatDate(props.pubdate) : ''))

const metaParts = computed(() => {
  const parts: string[] = []
  if (viewCount.value > 0) parts.push(`${formatCompactCount(viewCount.value)}播放`)
  if (settingsStore.showDanmaku && danmakuTotal.value !== null) {
    parts.push(`${formatCompactCount(danmakuTotal.value)}弹幕`)
  }
  if (pubdateLabel.value) {
    parts.push(pubdateLabel.value)
  } else if (normalizedPublishStatus.value) {
    parts.push(normalizedPublishStatus.value)
  }
  if (props.pgc?.ratingScore?.trim() && normalizedPublishStatus.value) {
    parts.push(`${props.pgc.ratingScore.trim()}分`)
  }
  return parts
})

const likeLabel = computed(() =>
  likeCount.value > 0 ? formatCompactCount(likeCount.value) : '赞',
)
const coinLabel = computed(() =>
  coinCount.value > 0 ? formatCompactCount(coinCount.value) : '投币',
)
const favoriteLabel = computed(() =>
  favoriteCount.value > 0
    ? formatCompactCount(favoriteCount.value)
    : isFavorited.value
      ? '已收藏'
      : '收藏',
)

function resolvePgcFollowBtnEl(): HTMLElement | null {
  const raw = pgcFollowBtnRef.value
  if (!raw) return null
  if (raw instanceof HTMLElement) return raw
  return raw.$el instanceof HTMLElement ? raw.$el : null
}

function togglePgcStatusMenu() {
  if (props.disabled || !props.pgc || !following.value) return
  const nextOpen = !pgcStatusMenuOpen.value
  if (nextOpen) {
    moreMenuOpen.value = false
    if (typeof window !== 'undefined') {
      const rect = resolvePgcFollowBtnEl()?.getBoundingClientRect()
      if (rect) {
        const spaceBelow = window.innerHeight - rect.bottom
        pgcStatusMenuAbove.value = spaceBelow < 200 && rect.top > spaceBelow
      } else {
        pgcStatusMenuAbove.value = false
      }
    }
  }
  pgcStatusMenuOpen.value = nextOpen
}

function closePgcStatusMenu(restoreFocus = false) {
  pgcStatusMenuOpen.value = false
  if (restoreFocus) {
    resolvePgcFollowBtnEl()?.focus({ preventScroll: true })
  }
}

function toggleMoreMenu() {
  if (props.disabled) return
  pgcStatusMenuOpen.value = false
  const nextOpen = !moreMenuOpen.value
  if (nextOpen && typeof window !== 'undefined') {
    const rect = moreBtnRef.value?.getBoundingClientRect()
    if (rect) {
      const spaceBelow = window.innerHeight - rect.bottom
      moreMenuAbove.value = spaceBelow < 340 && rect.top > spaceBelow
    } else {
      moreMenuAbove.value = false
    }
  }
  moreMenuOpen.value = nextOpen
}

function closeMoreMenu(restoreFocus = false) {
  moreMenuOpen.value = false
  if (restoreFocus) {
    moreBtnRef.value?.focus({ preventScroll: true })
  }
}

function showTransientStatus(text: string) {
  feedback.value = text
  feedbackNeedsLogin.value = false
  feedbackError.value = false
  if (statusTimer) clearTimeout(statusTimer)
  statusTimer = setTimeout(() => {
    if (feedback.value === text) {
      feedback.value = ''
    }
    statusTimer = null
  }, 1_800)
}

function emitUpdatedState() {
  const nextRelation: VideoRelationModel = {
    liked: liked.value,
    coined: coined.value,
    favorited: favorited.value,
    following: following.value,
  }
  const nextStats: VideoStatsModel | null = props.stats
    ? {
        ...props.stats,
        like: likeCount.value,
        coin: coinCount.value,
        favorite: favoriteCount.value,
      }
    : null
  emit('relationChange', nextRelation, nextStats)
}

function handleError(caught: unknown, fallbackMessage: string) {
  if (statusTimer) {
    clearTimeout(statusTimer)
    statusTimer = null
  }
  if (caught instanceof AppError && caught.code === 'AUTH_REQUIRED') {
    feedback.value = '登录后即可进行点赞、投币、关注等互动操作'
    feedbackNeedsLogin.value = true
    feedbackError.value = false
    return
  }
  feedback.value = humanizeAppError(caught, fallbackMessage)
  feedbackNeedsLogin.value = false
  feedbackError.value = true
}

function clearFeedback() {
  if (statusTimer) {
    clearTimeout(statusTimer)
    statusTimer = null
  }
  feedback.value = ''
  feedbackNeedsLogin.value = false
  feedbackError.value = false
}

function openAuthor() {
  if (!props.authorId) return
  emit('openSpace', props.authorId)
}

function goToLogin() {
  void router?.push('/login')
}

function handleMenuAddQueue() {
  if (props.disabled) return
  emit('addQueue')
  queuedFlash.value = true
  closeMoreMenu(true)
  showTransientStatus('已加入播放队列')
  if (queuedTimer) clearTimeout(queuedTimer)
  queuedTimer = setTimeout(() => {
    queuedFlash.value = false
    queuedTimer = null
  }, 1_600)
}

async function handleMenuTriple() {
  closeMoreMenu(true)
  await triggerTriple()
}

async function copyTextValue(value: string): Promise<boolean> {
  if (!value) return false
  let ok = false
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(value)
      ok = true
    }
  } catch {
    ok = false
  }
  if (!ok && typeof document !== 'undefined') {
    try {
      const textarea = document.createElement('textarea')
      textarea.value = value
      textarea.setAttribute('readonly', '')
      textarea.style.position = 'fixed'
      textarea.style.opacity = '0'
      document.body.appendChild(textarea)
      textarea.select()
      ok = document.execCommand('copy')
      document.body.removeChild(textarea)
    } catch {
      ok = false
    }
  }
  return ok
}

async function handleMenuCopyShareLink(withTimestamp: boolean) {
  const value = displayBvid.value
  if (!value && !props.pgc?.epId) return
  const seconds = withTimestamp ? currentSeconds.value : 0
  const url = buildBilibiliShareUrl(
    value,
    props.partNumber ?? 1,
    seconds > 0 ? seconds : null,
    props.pgc?.epId ?? null,
  )
  const ok = await copyTextValue(url)
  closeMoreMenu(true)
  if (ok) {
    showTransientStatus(
      withTimestamp && seconds > 0
        ? `已复制 ${formatTimestampClock(seconds)} 进度链接`
        : '已复制视频链接',
    )
  } else {
    feedback.value = `无法自动复制，链接：${url}`
    feedbackNeedsLogin.value = false
    feedbackError.value = false
  }
}


async function handleMenuWatchLater() {
  closeMoreMenu(true)
  if (props.disabled || !canAidInteract.value || pendingAction.value) return
  clearFeedback()
  if (authStore.status !== 'authenticated') {
    feedback.value = '登录后可使用稍后再看'
    feedbackNeedsLogin.value = true
    feedbackError.value = false
    return
  }

  const wasInWatchLater = watchLaterStore.hasVideo(props.videoId)
  pendingAction.value = 'watchLater'
  let removedItem: WatchLaterItem | undefined
  if (wasInWatchLater) {
    removedItem = watchLaterStore.markRemoved(props.videoId)
  } else {
    watchLaterStore.markAdded(props.videoId, {
      videoId: props.videoId,
      bvid: displayBvid.value || props.videoId,
      aid: props.aid ?? null,
      partId: `${props.videoId}-part-1`,
      title: props.title || props.videoId,
      authorName: props.authorName,
      authorId: props.authorId ?? null,
      coverId: props.coverUrl || '',
      durationMs: 0,
      plays: props.plays ?? 0,
      tone: 'neutral',
      progressMs: 0,
      progressPercent: 0,
      watched: false,
      addAt: Math.floor(Date.now() / 1000),
      invalid: false,
    })
  }

  try {
    if (wasInWatchLater) {
      await services.watchLater.remove({
        videoId: props.videoId,
        aid: props.aid ?? undefined,
      })
      showTransientStatus('已移出稍后再看')
    } else {
      await services.watchLater.add({
        videoId: props.videoId,
        bvid: displayBvid.value || props.videoId,
        aid: props.aid ?? undefined,
      })
      showTransientStatus('已加入稍后再看')
    }
  } catch (caught) {
    if (wasInWatchLater) {
      watchLaterStore.markAdded(props.videoId, removedItem)
    } else {
      watchLaterStore.markRemoved(props.videoId)
    }
    handleError(caught, '稍后再看操作失败，请重试。')
  } finally {
    pendingAction.value = ''
  }
}

function requireAuth(message = '登录后即可进行点赞、投币、关注等互动操作'): boolean {
  if (authStore.status === 'authenticated') return true
  feedback.value = message
  feedbackNeedsLogin.value = true
  feedbackError.value = false
  return false
}

async function handleSelectPgcStatus(nextStatus: PgcFollowStatus) {
  closePgcStatusMenu(false)
  if (props.disabled || !props.pgc || pendingAction.value) return
  const verb = pgcFollowVerb.value
  clearFeedback()
  if (!requireAuth(`登录后即可调整${verb}状态`)) return
  if (localFollowStatus.value === nextStatus) return

  const prevStatus = localFollowStatus.value
  localFollowStatus.value = nextStatus
  pendingAction.value = 'pgcStatus'
  try {
    const result = await services.pgc.updateFollowStatus({
      seasonId: props.pgc.seasonId,
      status: nextStatus,
    })
    localFollowStatus.value = result.status
    pgcFollowStore.markStale()
    const label = PGC_STATUS_OPTIONS.find((item) => item.value === result.status)?.label ?? '已更新'
    showTransientStatus(`已标记为「${label}」`)
  } catch (caught) {
    localFollowStatus.value = prevStatus
    handleError(caught, `更新${verb}状态失败，请重试。`)
  } finally {
    pendingAction.value = ''
  }
}

async function handleUnfollowPgc() {
  closePgcStatusMenu(false)
  if (props.disabled || !props.pgc || pendingAction.value) return
  const verb = pgcFollowVerb.value
  clearFeedback()
  if (!requireAuth(`登录后即可取消${verb}`)) return

  const prevFollowing = following.value
  const prevStatus = localFollowStatus.value
  following.value = false
  localFollowStatus.value = 0
  pendingAction.value = 'follow'
  try {
    const result = await services.pgc.follow({
      seasonId: props.pgc.seasonId,
      follow: false,
    })
    following.value = typeof result.following === 'boolean' ? result.following : false
    if (!following.value) localFollowStatus.value = 0
    pgcFollowStore.markStale()
    emit('pgcFollowChange', following.value)
    emitUpdatedState()
  } catch (caught) {
    following.value = prevFollowing
    localFollowStatus.value = prevStatus
    handleError(caught, `取消${verb}失败，请重试。`)
  } finally {
    pendingAction.value = ''
  }
}

async function toggleFollow() {
  if (props.disabled || pendingAction.value) return
  if (props.pgc) {
    if (following.value) {
      togglePgcStatusMenu()
      return
    }
    const verb = pgcFollowVerb.value
    clearFeedback()
    if (!requireAuth(`登录后即可${verb}`)) return
    const prev = following.value
    following.value = true
    pendingAction.value = 'follow'
    try {
      const result = await services.pgc.follow({
        seasonId: props.pgc.seasonId,
        follow: true,
      })
      if (typeof result.following === 'boolean') following.value = result.following
      if (following.value && !localFollowStatus.value) {
        localFollowStatus.value = 2
      }
      pgcFollowStore.markStale()
      emit('pgcFollowChange', following.value)
      emitUpdatedState()
    } catch (caught) {
      following.value = prev
      handleError(caught, `${verb}失败，请重试。`)
    } finally {
      pendingAction.value = ''
    }
    return
  }

  if (!props.authorId) return
  clearFeedback()
  if (!requireAuth()) return
  const prev = following.value
  const next = !prev
  following.value = next
  pendingAction.value = 'follow'
  try {
    const result = await services.catalog.interact({
      videoId: props.videoId,
      action: next ? 'follow' : 'unfollow',
      targetMid: props.authorId,
    })
    if (typeof result.following === 'boolean') following.value = result.following
    emitUpdatedState()
  } catch (caught) {
    following.value = prev
    handleError(caught, next ? '关注失败，请重试。' : '取消关注失败，请重试。')
  } finally {
    pendingAction.value = ''
  }
}

async function toggleLike() {
  if (props.disabled || !canAidInteract.value || pendingAction.value) return
  clearFeedback()
  if (!requireAuth()) return
  const prevLiked = liked.value
  const prevCount = likeCount.value
  const nextLiked = !prevLiked
  liked.value = nextLiked
  likeCount.value = Math.max(0, prevCount + (nextLiked ? 1 : -1))
  pendingAction.value = 'like'
  try {
    const result = await services.catalog.interact({
      videoId: props.videoId,
      action: nextLiked ? 'like' : 'unlike',
    })
    if (typeof result.liked === 'boolean') liked.value = result.liked
    emitUpdatedState()
  } catch (caught) {
    liked.value = prevLiked
    likeCount.value = prevCount
    handleError(caught, '点赞操作失败，请重试。')
  } finally {
    pendingAction.value = ''
  }
}

function openCoinDialog() {
  if (props.disabled || !canAidInteract.value || pendingAction.value) return
  clearFeedback()
  if (!requireAuth()) return
  coinAmount.value = coined.value >= 1 ? 1 : 2
  coinSelectLike.value = !liked.value
  coinDialogOpen.value = true
}

async function submitCoin() {
  if (props.disabled || !canAidInteract.value || pendingAction.value) return
  clearFeedback()
  if (!requireAuth()) return
  const prevCoined = coined.value
  const prevCoinCount = coinCount.value
  const prevLiked = liked.value
  const prevLikeCount = likeCount.value

  const added = Math.max(0, Math.min(2 - prevCoined, coinAmount.value))
  coined.value = prevCoined + added
  coinCount.value = prevCoinCount + added
  if (coinSelectLike.value && !prevLiked) {
    liked.value = true
    likeCount.value = prevLikeCount + 1
  }

  pendingAction.value = 'coin'
  try {
    const result = await services.catalog.interact({
      videoId: props.videoId,
      action: 'coin',
      multiply: coinAmount.value,
      selectLike: coinSelectLike.value,
    })
    if (typeof result.coined === 'number') coined.value = result.coined
    if (typeof result.liked === 'boolean') liked.value = result.liked
    coinDialogOpen.value = false
    emitUpdatedState()
  } catch (caught) {
    coined.value = prevCoined
    coinCount.value = prevCoinCount
    liked.value = prevLiked
    likeCount.value = prevLikeCount
    coinDialogOpen.value = false
    handleError(caught, '投币失败，请重试。')
  } finally {
    pendingAction.value = ''
  }
}

async function triggerTriple() {
  if (props.disabled || !canAidInteract.value || pendingAction.value) return
  clearFeedback()
  if (!requireAuth()) return
  const prevLiked = liked.value
  const prevCoined = coined.value
  const prevFavorited = favorited.value
  const prevLikeCount = likeCount.value
  const prevCoinCount = coinCount.value
  const prevFavCount = favoriteCount.value

  if (!prevLiked) {
    liked.value = true
    likeCount.value = prevLikeCount + 1
  }
  if (prevCoined < 2) {
    coinCount.value = prevCoinCount + (2 - prevCoined)
    coined.value = 2
  }
  if (!prevFavorited) {
    favorited.value = true
    favoriteCount.value = prevFavCount + 1
  }

  pendingAction.value = 'triple'
  try {
    const result = await services.catalog.interact({
      videoId: props.videoId,
      action: 'triple',
    })
    if (typeof result.liked === 'boolean') liked.value = result.liked
    if (typeof result.coined === 'number') coined.value = result.coined
    if (typeof result.favorited === 'boolean') favorited.value = result.favorited
    emitUpdatedState()
    showTransientStatus('已完成一键三连')
  } catch (caught) {
    liked.value = prevLiked
    coined.value = prevCoined
    favorited.value = prevFavorited
    likeCount.value = prevLikeCount
    coinCount.value = prevCoinCount
    favoriteCount.value = prevFavCount
    handleError(caught, '一键三连失败，请重试。')
  } finally {
    pendingAction.value = ''
  }
}

function formatCompactCount(count: number): string {
  if (count >= 100_000_000) return `${(count / 100_000_000).toFixed(1).replace(/\.0$/, '')}亿`
  if (count >= 10_000) return `${(count / 10_000).toFixed(1).replace(/\.0$/, '')}万`
  return String(count)
}

function formatDate(timestamp: number): string {
  const ms = timestamp > 1_000_000_000_000 ? timestamp : timestamp * 1000
  const date = new Date(ms)
  if (Number.isNaN(date.getTime())) return ''
  const y = date.getFullYear()
  const m = String(date.getMonth() + 1).padStart(2, '0')
  const d = String(date.getDate()).padStart(2, '0')
  return `${y}-${m}-${d}`
}

onBeforeUnmount(() => {
  if (typeof document !== 'undefined') {
    document.removeEventListener('keydown', onGlobalKeydown, true)
    document.removeEventListener('scroll', onGlobalViewportChange, true)
  }
  if (typeof window !== 'undefined') {
    window.removeEventListener('resize', onGlobalViewportChange)
  }
  cancelTripleHold()
  suppressNextClick = false
  clearSuppressClickTimer()
  tripleBurst.value = false
  clearTripleBurstTimer()
  if (queuedTimer) clearTimeout(queuedTimer)
  if (statusTimer) clearTimeout(statusTimer)
})
</script>

<template>
  <div class="interact-bar">
    <div v-if="metaParts.length > 0" class="meta-strip">
      <span class="meta-stats">{{ metaParts.join(' · ') }}</span>
    </div>

    <div class="creator-action-strip">
      <div class="up-card">
      <button
        type="button"
        class="up-identity"
        :disabled="!authorId"
        :aria-label="authorId ? `前往 ${displayCreatorName} 的空间` : displayCreatorName"
        @click="openAuthor"
      >
        <span class="up-avatar">
          <img
            v-if="displayAvatarUrl && !avatarBroken"
            :src="displayAvatarUrl"
            :alt="displayCreatorName"
            loading="lazy"
            decoding="async"
            @error="avatarBroken = true"
          />
          <span v-else class="up-avatar-initial" aria-hidden="true">{{ avatarInitial }}</span>
        </span>
        <span class="up-text">
          <span class="up-name">{{ displayCreatorName }}</span>
          <span v-if="pgcSubtitle" class="up-sub">{{ pgcSubtitle }}</span>
        </span>
      </button>

      <div v-if="isPgc" class="pgc-follow-wrap">
        <UiButton
          ref="pgcFollowBtnRef"
          class="follow-btn"
          :class="following ? 'is-following' : 'primary'"
          :loading="pendingAction === 'follow' || pendingAction === 'pgcStatus'"
          :disabled="disabled || (!!pendingAction && pendingAction !== 'follow' && pendingAction !== 'pgcStatus')"
          :aria-pressed="following"
          :aria-haspopup="following ? 'menu' : undefined"
          :aria-expanded="following ? pgcStatusMenuOpen : undefined"
          data-testid="pgc-follow-btn"
          @click="toggleFollow"
        >
          <Check v-if="following" />
          <Heart v-else />
          <span>{{ following ? pgcFollowedLabel : pgcFollowVerb }}</span>
          <ChevronDown
            v-if="following"
            class="follow-caret"
            :class="{ 'is-open': pgcStatusMenuOpen }"
            aria-hidden="true"
          />
        </UiButton>

        <div
          v-if="pgcStatusMenuOpen"
          class="more-backdrop"
          data-testid="pgc-status-backdrop"
          @click.stop.prevent="closePgcStatusMenu(false)"
        />

        <div
          v-if="pgcStatusMenuOpen"
          ref="pgcStatusPopoverRef"
          class="pgc-status-popover"
          :class="{ 'is-above': pgcStatusMenuAbove }"
          role="menu"
          :aria-label="`${pgcFollowVerb}状态管理`"
          data-testid="pgc-follow-status-menu"
        >
          <button
            v-for="opt in PGC_STATUS_OPTIONS"
            :key="opt.value"
            type="button"
            role="menuitemradio"
            class="more-item pgc-status-item"
            :class="{ 'is-selected': localFollowStatus === opt.value }"
            :aria-checked="localFollowStatus === opt.value"
            :disabled="pendingAction === 'pgcStatus' || pendingAction === 'follow'"
            :data-testid="`pgc-status-option-${opt.value}`"
            @click="handleSelectPgcStatus(opt.value)"
          >
            <Check v-if="localFollowStatus === opt.value" class="pgc-status-check" aria-hidden="true" />
            <span v-else class="pgc-status-spacer" aria-hidden="true" />
            <span>{{ opt.label }}</span>
          </button>

          <div class="more-divider" />

          <button
            type="button"
            role="menuitem"
            class="more-item pgc-status-danger"
            :disabled="pendingAction === 'follow' || pendingAction === 'pgcStatus'"
            data-testid="pgc-status-unfollow"
            @click="handleUnfollowPgc"
          >
            <BookmarkX aria-hidden="true" />
            <span>取消{{ pgcFollowVerb }}</span>
          </button>
        </div>
      </div>

      <UiButton
        v-else-if="authorId"
        class="follow-btn"
        :class="following ? 'is-following' : 'primary'"
        :loading="pendingAction === 'follow'"
        :disabled="disabled || (!!pendingAction && pendingAction !== 'follow')"
        :aria-pressed="following"
        @click="toggleFollow"
      >
        <UserCheck v-if="following" />
        <UserPlus v-else />
        <span>{{ following ? '已关注' : '关注' }}</span>
      </UiButton>
      </div>

      <div class="interact-actions" role="group" aria-label="视频互动">
      <div class="interact-primary">
        <UiButton
          class="interact-btn like-btn"
          :class="{
            'is-active': liked,
            'is-triple-holding': holdState === 'holding',
            'is-triple-burst': tripleBurst,
          }"
          :style="holdState === 'holding' ? { '--hold-progress': holdProgress.toFixed(3) } : undefined"
          :loading="pendingAction === 'like'"
          :disabled="disabled || !canAidInteract || (!!pendingAction && pendingAction !== 'like')"
          :aria-pressed="liked"
          aria-label="点赞"
          data-testid="interact-like-btn"
          @click="onLikeClick"
          @pointerdown="onLikePointerDown"
          @pointermove="onLikePointerMove"
          @pointerup="onLikePointerUp"
          @pointercancel="onLikePointerCancel"
          @pointerleave="onLikePointerLeave"
          @contextmenu.prevent
        >
          <span class="like-icon-wrap">
            <svg
              v-if="holdState === 'holding'"
              class="triple-hold-ring"
              viewBox="0 0 22 22"
              aria-hidden="true"
              data-testid="triple-hold-ring"
            >
              <circle class="hold-ring-track" cx="11" cy="11" r="9.5" />
              <circle
                class="hold-ring-arc"
                cx="11"
                cy="11"
                r="9.5"
                :style="{ strokeDashoffset: holdRingDashOffset }"
              />
            </svg>
            <ThumbsUp :fill="liked || holdState === 'holding' ? 'currentColor' : 'none'" />
          </span>
          <span>{{ likeLabel }}</span>
        </UiButton>

        <UiButton
          class="interact-btn"
          :class="{
            'is-active': coined > 0,
            'is-triple-linked': holdState === 'holding',
            'is-triple-burst': tripleBurst,
          }"
          :loading="pendingAction === 'coin'"
          :disabled="disabled || !canAidInteract || (!!pendingAction && pendingAction !== 'coin')"
          :aria-pressed="coined > 0"
          aria-label="投币"
          data-testid="interact-coin-btn"
          @click="openCoinDialog"
        >
          <Coins />
          <span>{{ coinLabel }}</span>
        </UiButton>

        <UiButton
          class="interact-btn"
          :class="{
            'is-active': isFavorited,
            'is-triple-linked': holdState === 'holding',
            'is-triple-burst': tripleBurst,
          }"
          :disabled="disabled || !canAidInteract"
          :aria-pressed="isFavorited"
          aria-label="收藏"
          data-testid="interact-favorite-btn"
          @click="canAidInteract && emit('openFavorite')"
        >
          <Star :fill="isFavorited ? 'currentColor' : 'none'" />
          <span>{{ favoriteLabel }}</span>
        </UiButton>
      </div>

      <div class="more-menu-wrap">
        <button
          ref="moreBtnRef"
          type="button"
          class="interact-btn more-btn"
          :class="{ 'is-active': moreMenuOpen }"
          :disabled="disabled"
          aria-label="更多互动操作"
          aria-haspopup="menu"
          :aria-expanded="moreMenuOpen"
          @click="toggleMoreMenu"
        >
          <MoreHorizontal />
        </button>

        <div
          v-if="moreMenuOpen"
          class="more-backdrop"
          data-testid="interact-more-backdrop"
          aria-hidden="true"
          @click.stop.prevent="closeMoreMenu(true)"
          @pointerdown.stop
        />

        <Transition name="popover-motion">
          <div
            v-if="moreMenuOpen"
            ref="morePopoverRef"
            class="more-popover"
            :class="{ 'is-above': moreMenuAbove }"
            role="menu"
            aria-label="更多互动操作"
            data-scroll-surface="y"
            data-testid="interact-more-menu"
            @keydown.esc.stop.prevent="closeMoreMenu(true)"
          >
            <button
              type="button"
              role="menuitem"
              class="more-item"
              :class="{ 'is-active': isTripled }"
              :disabled="disabled || !canAidInteract || (!!pendingAction && pendingAction !== 'triple')"
              aria-label="一键三连"
              @click="handleMenuTriple"
            >
              <Sparkles :fill="isTripled ? 'currentColor' : 'none'" />
              <span>{{ isTripled ? '已三连' : '一键三连' }}</span>
            </button>

            <button
              type="button"
              role="menuitem"
              class="more-item"
              :class="{ 'is-active': queuedFlash }"
              :disabled="disabled"
              aria-label="加入播放队列"
              @click="handleMenuAddQueue"
            >
              <Check v-if="queuedFlash" />
              <ListPlus v-else />
              <span>{{ queuedFlash ? '已加入播放队列' : '加入播放队列' }}</span>
            </button>

            <button
              type="button"
              role="menuitem"
              class="more-item"
              :class="{ 'is-active': inWatchLater }"
              :disabled="disabled || !canAidInteract || (!!pendingAction && pendingAction !== 'watchLater')"
              :aria-label="inWatchLater ? '移出稍后再看' : '稍后再看'"
              data-testid="interact-watch-later"
              @click="handleMenuWatchLater"
            >
              <Check v-if="inWatchLater" />
              <Clock v-else />
              <span>{{ inWatchLater ? '移出稍后再看' : '加入稍后再看' }}</span>
            </button>

            <template v-if="canShareLink">
              <div class="more-divider" role="separator" />

              <button
                type="button"
                role="menuitem"
                class="more-item"
                :disabled="disabled"
                aria-label="复制视频链接"
                data-testid="interact-copy-link"
                @click="handleMenuCopyShareLink(false)"
              >
                <Link2 />
                <span>复制视频链接</span>
              </button>

              <button
                v-if="currentSeconds > 0"
                type="button"
                role="menuitem"
                class="more-item"
                :disabled="disabled"
                :aria-label="`复制当前进度链接（${currentTimestampLabel}）`"
                data-testid="interact-copy-timestamp-link"
                @click="handleMenuCopyShareLink(true)"
              >
                <Clock />
                <span>复制当前进度链接（{{ currentTimestampLabel }}）</span>
              </button>

            </template>
          </div>
        </Transition>
      </div>
      </div>
    </div>

    <div
      v-if="feedback"
      class="feedback-bar"
      :class="{ 'is-error': feedbackError }"
      :role="feedbackError ? 'alert' : 'status'"
    >
      <span>{{ feedback }}</span>
      <UiButton v-if="feedbackNeedsLogin" class="text-button feedback-login-btn" @click="goToLogin">
        去登录
      </UiButton>
    </div>

    <Transition name="dialog-motion">
      <ModalDialog v-if="coinDialogOpen" title="投币支持" @close="coinDialogOpen = false">
        <form class="coin-dialog" @submit.prevent="submitCoin">
          <p class="coin-hint">
            {{ coined >= 2 ? '该视频已投满 2 枚硬币' : `选择投币数量（已投 ${coined} 枚）` }}
          </p>
          <div class="coin-choices" role="radiogroup" aria-label="选择硬币数量">
            <button
              type="button"
              class="coin-choice"
              :class="{ active: coinAmount === 1 }"
              :aria-pressed="coinAmount === 1"
              :disabled="coined >= 2"
              @click="coinAmount = 1"
            >
              <Coins />
              <strong>1 枚硬币</strong>
            </button>
            <button
              type="button"
              class="coin-choice"
              :class="{ active: coinAmount === 2 }"
              :aria-pressed="coinAmount === 2"
              :disabled="coined >= 1"
              @click="coinAmount = 2"
            >
              <Coins />
              <strong>2 枚硬币</strong>
            </button>
          </div>
          <label class="coin-like-option">
            <UiCheckbox v-model="coinSelectLike" aria-label="同时点赞" />
            <span>同时点赞</span>
          </label>
          <div class="dialog-actions">
            <UiButton type="button" @click="coinDialogOpen = false">取消</UiButton>
            <UiButton
              type="submit"
              class="primary"
              :loading="pendingAction === 'coin'"
              :disabled="coined >= 2"
            >
              确认投币
            </UiButton>
          </div>
        </form>
      </ModalDialog>
    </Transition>
  </div>
</template>

<style scoped>
.interact-bar {
  display: grid;
  gap: .625rem;
}

.meta-strip {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  font-size: var(--text-meta, .8125rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  line-height: 1.45;
}

.meta-stats {
  min-width: 0;
}

.creator-action-strip {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: .75rem 1rem;
  padding-top: .15rem;
}

.up-card {
  display: inline-flex;
  align-items: center;
  gap: .75rem;
  min-width: 0;
  flex: 1 1 auto;
}

.up-identity {
  display: inline-flex;
  align-items: center;
  gap: .625rem;
  min-width: 0;
  min-height: 2.375rem;
  padding: .15rem .35rem .15rem 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--ink);
  text-align: left;
  cursor: pointer;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.up-identity:hover:not(:disabled) {
  background: transparent;
}

.up-identity:hover:not(:disabled) .up-name {
  text-decoration: underline;
  text-decoration-color: var(--border-strong);
  text-underline-offset: .22em;
}

.up-identity:disabled {
  cursor: default;
}

.up-identity:active:not(:disabled) {
  opacity: .76;
}

.up-avatar {
  display: grid;
  place-items: center;
  width: 2.25rem;
  height: 2.25rem;
  border-radius: 50%;
  border: 1px solid var(--border-inner);
  background: var(--surface-2);
  color: var(--muted);
  overflow: clip;
  flex-shrink: 0;
}

.up-avatar img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.up-avatar-initial {
  font-size: .84rem;
  font-weight: 600;
}

.up-text {
  display: grid;
  gap: .08rem;
  min-width: 0;
}

.up-name {
  max-width: 14rem;
  font-size: var(--text-body, .875rem);
  font-weight: 600;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.up-sub {
  max-width: 14rem;
  font-size: var(--text-micro, .75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  line-height: 1.3;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.follow-btn {
  flex-shrink: 0;
  min-height: 2.125rem;
  padding: .35rem 1rem;
  border-radius: var(--radius-pill, 999px);
  font-size: var(--text-meta, .8125rem);
  font-weight: 550;
  gap: .35rem;
}

.follow-btn svg {
  width: .9rem;
  height: .9rem;
}

.follow-btn.is-following {
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--ink-secondary);
  padding: .35rem .875rem;
}

.follow-btn.is-following:hover:not(:disabled) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
  color: var(--ink);
}

.follow-btn:active:not(:disabled) {
  opacity: .78;
}

.pgc-follow-wrap {
  position: relative;
  flex-shrink: 0;
}

.follow-caret {
  width: .8rem;
  height: .8rem;
  opacity: .68;
  transition: transform var(--motion-duration) var(--motion-easing);
}

.follow-caret.is-open {
  transform: rotate(180deg);
}

.pgc-status-popover {
  position: absolute;
  top: calc(100% + .35rem);
  right: 0;
  z-index: 50;
  display: grid;
  gap: .125rem;
  min-width: 9.25rem;
  max-width: calc(100vw - 16px);
  padding: .3rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-3);
  color: var(--ink);
  box-shadow: var(--shadow-md);
}

.pgc-status-popover.is-above {
  top: auto;
  bottom: calc(100% + .35rem);
}

.pgc-status-item.is-selected {
  color: var(--ink);
  font-weight: 600;
}

.pgc-status-check {
  width: .9375rem;
  height: .9375rem;
  flex-shrink: 0;
  color: var(--ink);
}

.pgc-status-spacer {
  display: inline-block;
  width: .9375rem;
  height: .9375rem;
  flex-shrink: 0;
}

.pgc-status-danger {
  color: var(--danger);
}

.pgc-status-danger:hover:not(:disabled) {
  background: var(--danger-soft, rgba(220, 38, 38, 0.1));
  color: var(--danger);
}

.interact-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: .5rem;
  flex-shrink: 0;
}

.interact-primary {
  display: flex;
  align-items: center;
  flex-wrap: nowrap;
  gap: .5rem;
  min-width: 0;
}

.interact-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: .4rem;
  min-height: 2.25rem;
  padding: .35rem .875rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink-secondary);
  font-size: var(--text-meta, .8125rem);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.interact-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
  color: var(--ink);
}

.interact-btn:active:not(:disabled) {
  background: var(--surface-hover);
  opacity: .78;
}

.interact-btn.is-active {
  background: var(--accent-soft);
  border-color: transparent;
  color: var(--ink);
  font-weight: 600;
}

.interact-btn.is-active svg {
  color: var(--accent);
}

.interact-btn svg {
  width: .95rem;
  height: .95rem;
  flex-shrink: 0;
}

.interact-btn.like-btn {
  touch-action: pan-y;
  user-select: none;
  -webkit-user-select: none;
  -webkit-touch-callout: none;
}

.like-icon-wrap {
  position: relative;
  display: inline-grid;
  place-items: center;
  width: .95rem;
  height: .95rem;
  flex-shrink: 0;
}

.interact-btn .like-icon-wrap .triple-hold-ring {
  position: absolute;
  inset: -4px;
  width: calc(100% + 8px);
  height: calc(100% + 8px);
  transform: rotate(-90deg);
  pointer-events: none;
}

.hold-ring-track {
  fill: none;
  stroke: var(--border-strong);
  stroke-width: 1.75;
}

.hold-ring-arc {
  fill: none;
  stroke: var(--accent, var(--ink));
  stroke-width: 1.75;
  stroke-linecap: round;
  stroke-dasharray: 59.69;
}

.interact-btn.is-triple-holding {
  border-color: var(--accent-border);
  background: var(--accent-soft);
  color: var(--accent-ink);
}

.interact-btn.is-triple-linked {
  border-color: var(--accent-border);
  background: var(--accent-soft);
  color: var(--accent-ink);
  transition:
    border-color 180ms var(--motion-easing),
    background 180ms var(--motion-easing),
    color 180ms var(--motion-easing);
}

.interact-btn.is-triple-holding svg,
.interact-btn.is-triple-linked svg {
  color: var(--accent);
}

@keyframes triple-pill-burst {
  0% {
    transform: scale(0.97);
  }
  100% {
    transform: scale(1);
  }
}

.interact-btn.is-triple-burst {
  animation: triple-pill-burst 180ms var(--motion-easing);
}

@media (prefers-reduced-motion: reduce) {
  .interact-btn .like-icon-wrap .triple-hold-ring {
    display: none;
  }

  .interact-btn.is-triple-holding,
  .interact-btn.is-triple-linked {
    box-shadow: inset 0 0 0 1.5px var(--accent);
  }

  .interact-btn.is-triple-burst {
    animation: none;
    transform: none;
  }
}

.more-menu-wrap {
  position: relative;
  flex-shrink: 0;
}

.more-btn {
  width: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border-radius: var(--radius-pill, 999px);
}

.more-btn.is-active {
  background: var(--surface-hover);
  border-color: var(--border-strong);
  color: var(--ink);
}

.more-btn.is-active svg {
  color: var(--ink);
}

.more-backdrop {
  position: fixed;
  inset: 0;
  z-index: 49;
  background: transparent;
}

.more-popover {
  position: absolute;
  top: calc(100% + .35rem);
  right: 0;
  z-index: 50;
  display: grid;
  gap: .125rem;
  width: max-content;
  min-width: 13.5rem;
  max-width: calc(100vw - 16px);
  max-height: min(24rem, calc(100dvh - 24px));
  overflow-y: auto;
  overflow-x: clip;
  padding: .3rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-3);
  color: var(--ink);
  box-shadow: var(--shadow-md);
}

.more-popover.is-above {
  top: auto;
  bottom: calc(100% + .35rem);
}

.more-divider {
  height: 1px;
  margin: .2rem .4rem;
  background: var(--border-subtle);
}

.more-item {
  display: flex;
  align-items: center;
  justify-content: flex-start;
  gap: .55rem;
  width: 100%;
  min-width: 0;
  min-height: 2.375rem;
  padding: .45rem .75rem;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--ink-secondary);
  font-size: var(--text-meta, .8125rem);
  text-align: left;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.more-item span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.more-item:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--ink);
}

.more-item:active:not(:disabled) {
  background: var(--surface-hover);
  opacity: .78;
}

.more-item.is-active {
  color: var(--accent-ink);
  font-weight: 600;
}

.more-item svg {
  width: .95rem;
  height: .95rem;
  color: var(--muted);
  flex-shrink: 0;
}

.more-item.is-active svg {
  color: var(--accent);
}

.feedback-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  padding: .5rem .85rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  color: var(--ink-secondary);
  font-size: var(--text-meta, .8125rem);
}

.feedback-bar.is-error {
  border-color: var(--danger);
  background: var(--danger-soft);
  color: var(--danger);
}

.feedback-login-btn {
  min-height: 2.25rem;
  padding: .25rem .65rem;
  color: var(--ink);
  font-weight: 550;
  font-size: var(--text-meta, .8125rem);
}

.coin-dialog {
  display: grid;
  gap: 1rem;
}

.coin-hint {
  font-size: var(--text-body, .875rem);
  color: var(--muted);
}

.coin-choices {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: .75rem;
}

.coin-choice {
  display: grid;
  justify-items: center;
  align-content: center;
  gap: .4rem;
  min-height: 5.25rem;
  padding: .85rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  color: var(--ink);
  font-size: var(--text-body, .875rem);
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing);
}

.coin-choice:hover:not(:disabled) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
}

.coin-choice.active {
  background: var(--accent-soft);
  border-color: var(--accent-border);
  color: var(--accent-ink);
}

.coin-choice.active svg {
  color: var(--accent);
}

.coin-like-option {
  display: inline-flex;
  align-items: center;
  gap: .5rem;
  font-size: var(--text-body, .875rem);
  color: var(--ink-secondary);
  cursor: pointer;
}

.dialog-actions {
  display: flex;
  justify-content: flex-end;
  gap: .5rem;
}

@media (max-width: 640px) {
  .creator-action-strip {
    flex-direction: column;
    align-items: stretch;
    gap: .625rem;
  }

  .up-card {
    justify-content: space-between;
    width: 100%;
  }

  .interact-actions {
    justify-content: space-between;
    width: 100%;
  }
}

@media (max-width: 600px), (pointer: coarse) {
  .interact-btn,
  .follow-btn,
  .more-item {
    min-height: 2.75rem;
  }

  .more-btn {
    width: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
  }
}

@media (max-width: 480px) {
  .interact-actions {
    gap: .35rem;
  }

  .interact-primary {
    gap: .35rem;
    flex: 1 1 auto;
  }

  .interact-btn {
    padding: .35rem .625rem;
    gap: .28rem;
    font-size: .78rem;
  }

  .more-btn {
    padding: 0;
  }

  .interact-btn svg,
  .like-icon-wrap {
    width: .9rem;
    height: .9rem;
  }

  .interact-btn .like-icon-wrap .triple-hold-ring {
    width: calc(100% + 8px);
    height: calc(100% + 8px);
  }
}

@media (max-width: 360px) {
  .follow-btn,
  .follow-btn.is-following {
    padding: 0 .78rem;
  }

  .interact-primary {
    gap: .25rem;
  }

  .interact-btn {
    padding: .35rem .5rem;
    gap: .22rem;
    font-size: .75rem;
  }

  .more-btn {
    width: 2.5rem;
    min-width: 2.5rem;
    padding: 0;
  }
}
</style>
