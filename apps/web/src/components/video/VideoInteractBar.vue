<script setup lang="ts">
import { computed, inject, onBeforeUnmount, ref, watch } from 'vue'
import { routerKey } from 'vue-router'
import {
  Check,
  Coins,
  Copy,
  ListPlus,
  Sparkles,
  Star,
  ThumbsUp,
  UserCheck,
  UserPlus,
} from '@lucide/vue'
import ModalDialog from '@/components/ModalDialog.vue'
import { UiButton, UiCheckbox } from '@/components/ui'
import { useServices } from '@/services/context'
import { AppError, type VideoRelationModel, type VideoStatsModel } from '@/types/app'

const props = withDefaults(
  defineProps<{
    videoId: string
    bvid?: string
    authorId?: string | null
    authorName: string
    authorAvatar?: string | null
    plays?: number
    danmakuCount?: number | null
    pubdate?: number | null
    stats?: VideoStatsModel | null
    relation?: VideoRelationModel | null
    alreadyFavorite: boolean
    disabled?: boolean
  }>(),
  {
    bvid: '',
    authorId: null,
    authorAvatar: null,
    plays: 0,
    danmakuCount: null,
    pubdate: null,
    stats: null,
    relation: null,
    disabled: false,
  },
)

const emit = defineEmits<{
  openFavorite: []
  addQueue: []
  openSpace: [mid: string]
  relationChange: [relation: VideoRelationModel, stats: VideoStatsModel | null]
}>()

const services = useServices()
const router = inject(routerKey, undefined)

const avatarBroken = ref(false)
const liked = ref(false)
const coined = ref(0)
const favorited = ref(false)
const following = ref(false)

const likeCount = ref(0)
const coinCount = ref(0)
const favoriteCount = ref(0)

const pendingAction = ref<'' | 'like' | 'coin' | 'triple' | 'follow'>('')
const feedback = ref('')
const feedbackNeedsLogin = ref(false)
const feedbackError = ref(false)

const coinDialogOpen = ref(false)
const coinAmount = ref<1 | 2>(1)
const coinSelectLike = ref(true)
const copied = ref(false)
const queuedFlash = ref(false)
let copiedTimer: ReturnType<typeof setTimeout> | null = null
let queuedTimer: ReturnType<typeof setTimeout> | null = null

function syncFromProps() {
  avatarBroken.value = false
  liked.value = Boolean(props.relation?.liked)
  coined.value = props.relation?.coined ?? 0
  favorited.value = Boolean(props.relation?.favorited)
  following.value = Boolean(props.relation?.following)
  likeCount.value = props.stats?.like ?? 0
  coinCount.value = props.stats?.coin ?? 0
  favoriteCount.value = props.stats?.favorite ?? 0
}

watch(
  () => [props.videoId, props.relation, props.stats] as const,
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
    copied.value = false
    queuedFlash.value = false
  },
)

const displayBvid = computed(() => props.bvid || props.videoId)
const isFavorited = computed(() => favorited.value || props.alreadyFavorite)
const isTripled = computed(() => liked.value && coined.value > 0 && isFavorited.value)
const avatarInitial = computed(() => {
  const trimmed = props.authorName.trim()
  return trimmed ? trimmed.slice(0, 1).toUpperCase() : 'U'
})

const viewCount = computed(() => props.stats?.view ?? props.plays ?? 0)
const danmakuTotal = computed(() => props.stats?.danmaku ?? props.danmakuCount ?? null)
const pubdateLabel = computed(() => (props.pubdate ? formatDate(props.pubdate) : ''))

const metaParts = computed(() => {
  const parts: string[] = []
  if (viewCount.value > 0) parts.push(`${formatCompactCount(viewCount.value)}播放`)
  if (danmakuTotal.value !== null) parts.push(`${formatCompactCount(danmakuTotal.value)}弹幕`)
  if (pubdateLabel.value) parts.push(pubdateLabel.value)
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
  if (caught instanceof AppError && caught.code === 'AUTH_REQUIRED') {
    feedback.value = '登录后即可进行点赞、投币、关注等互动操作'
    feedbackNeedsLogin.value = true
    feedbackError.value = false
    return
  }
  feedback.value =
    caught instanceof AppError && caught.message && caught.message !== caught.code
      ? caught.message
      : fallbackMessage
  feedbackNeedsLogin.value = false
  feedbackError.value = true
}

function clearFeedback() {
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

function handleAddQueue() {
  if (props.disabled) return
  emit('addQueue')
  queuedFlash.value = true
  if (queuedTimer) clearTimeout(queuedTimer)
  queuedTimer = setTimeout(() => {
    queuedFlash.value = false
    queuedTimer = null
  }, 1_600)
}

async function toggleFollow() {
  if (!props.authorId || props.disabled || pendingAction.value) return
  clearFeedback()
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
  if (props.disabled || pendingAction.value) return
  clearFeedback()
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
  if (props.disabled || pendingAction.value) return
  clearFeedback()
  coinAmount.value = coined.value >= 1 ? 1 : 2
  coinSelectLike.value = !liked.value
  coinDialogOpen.value = true
}

async function submitCoin() {
  if (props.disabled || pendingAction.value) return
  clearFeedback()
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
  if (props.disabled || pendingAction.value) return
  clearFeedback()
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

async function copyBvid() {
  const value = displayBvid.value
  if (!value) return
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
  if (ok) {
    copied.value = true
    if (copiedTimer) clearTimeout(copiedTimer)
    copiedTimer = setTimeout(() => {
      copied.value = false
      copiedTimer = null
    }, 1_800)
  } else {
    feedback.value = `无法自动复制，BV 号：${value}`
    feedbackNeedsLogin.value = false
    feedbackError.value = false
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
  if (copiedTimer) clearTimeout(copiedTimer)
  if (queuedTimer) clearTimeout(queuedTimer)
})
</script>

<template>
  <div class="interact-bar">
    <div class="meta-strip">
      <span v-if="metaParts.length > 0" class="meta-stats">{{ metaParts.join(' · ') }}</span>
      <button
        v-if="displayBvid"
        type="button"
        class="bvid-copy-btn"
        :class="{ 'is-copied': copied }"
        :disabled="disabled"
        aria-label="复制 BV 号"
        @click="copyBvid"
      >
        <span>{{ copied ? '已复制' : displayBvid }}</span>
        <Check v-if="copied" class="copy-icon" aria-hidden="true" />
        <Copy v-else class="copy-icon" aria-hidden="true" />
      </button>
    </div>

    <div class="up-card">
      <button
        type="button"
        class="up-identity"
        :disabled="!authorId"
        :aria-label="`前往 ${authorName} 的空间`"
        @click="openAuthor"
      >
        <span class="up-avatar">
          <img
            v-if="authorAvatar && !avatarBroken"
            :src="authorAvatar"
            :alt="authorName"
            loading="lazy"
            decoding="async"
            @error="avatarBroken = true"
          />
          <span v-else class="up-avatar-initial" aria-hidden="true">{{ avatarInitial }}</span>
        </span>
        <span class="up-name">{{ authorName }}</span>
      </button>

      <UiButton
        v-if="authorId"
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
      <UiButton
        class="interact-btn"
        :class="{ 'is-active': liked }"
        :loading="pendingAction === 'like'"
        :disabled="disabled || (!!pendingAction && pendingAction !== 'like')"
        :aria-pressed="liked"
        aria-label="点赞"
        @click="toggleLike"
      >
        <ThumbsUp :fill="liked ? 'currentColor' : 'none'" />
        <span>{{ likeLabel }}</span>
      </UiButton>

      <UiButton
        class="interact-btn"
        :class="{ 'is-active': coined > 0 }"
        :loading="pendingAction === 'coin'"
        :disabled="disabled || (!!pendingAction && pendingAction !== 'coin')"
        :aria-pressed="coined > 0"
        aria-label="投币"
        @click="openCoinDialog"
      >
        <Coins />
        <span>{{ coinLabel }}</span>
      </UiButton>

      <UiButton
        class="interact-btn"
        :class="{ 'is-active': isTripled }"
        :loading="pendingAction === 'triple'"
        :disabled="disabled || (!!pendingAction && pendingAction !== 'triple')"
        :aria-pressed="isTripled"
        aria-label="一键三连"
        @click="triggerTriple"
      >
        <Sparkles :fill="isTripled ? 'currentColor' : 'none'" />
        <span>{{ isTripled ? '已三连' : '三连' }}</span>
      </UiButton>

      <UiButton
        class="interact-btn"
        :class="{ 'is-active': isFavorited }"
        :disabled="disabled"
        :aria-pressed="isFavorited"
        aria-label="收藏"
        @click="emit('openFavorite')"
      >
        <Star :fill="isFavorited ? 'currentColor' : 'none'" />
        <span>{{ favoriteLabel }}</span>
      </UiButton>

      <UiButton
        class="interact-btn"
        :class="{ 'is-active': queuedFlash }"
        :disabled="disabled"
        aria-label="加入队列"
        @click="handleAddQueue"
      >
        <Check v-if="queuedFlash" />
        <ListPlus v-else />
        <span>{{ queuedFlash ? '已加队列' : '队列' }}</span>
      </UiButton>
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
  gap: .55rem;
}

.meta-strip {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .15rem .75rem;
  font-size: .76rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  line-height: 1.5;
}

.meta-stats {
  min-width: 0;
}

.bvid-copy-btn {
  display: inline-flex;
  align-items: center;
  gap: .3rem;
  min-height: 2.5rem;
  margin: -.45rem 0;
  padding: .2rem .25rem .2rem 0;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--muted);
  font-size: .76rem;
  font-variant-numeric: tabular-nums;
  transition: color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.bvid-copy-btn:hover:not(:disabled) {
  background: var(--soft);
  color: var(--ink);
}

.bvid-copy-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.bvid-copy-btn.is-copied {
  color: var(--ink);
  font-weight: 550;
}

.copy-icon {
  width: .75rem;
  height: .75rem;
  flex-shrink: 0;
}

.up-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  padding-top: .25rem;
}

.up-identity {
  display: inline-flex;
  align-items: center;
  gap: .65rem;
  min-width: 0;
  min-height: 2.5rem;
  padding: .15rem 0;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--ink);
  text-align: left;
}

.up-identity:hover:not(:disabled) {
  background: transparent;
}

.up-identity:hover:not(:disabled) .up-name {
  text-decoration: underline;
}

.up-identity:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.up-avatar {
  display: grid;
  place-items: center;
  width: 2.25rem;
  height: 2.25rem;
  border-radius: 50%;
  border: 1px solid var(--line);
  background: var(--soft);
  color: var(--muted);
  overflow: hidden;
  flex-shrink: 0;
}

.up-avatar img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.up-avatar-initial {
  font-size: .85rem;
  font-weight: 600;
}

.up-name {
  font-size: .88rem;
  font-weight: 550;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.follow-btn {
  flex-shrink: 0;
  min-height: 2.5rem;
  padding: .35rem .85rem;
  font-size: .8rem;
}

.follow-btn.is-following {
  border: 0;
  background: transparent;
  color: var(--muted);
}

.follow-btn.is-following:hover:not(:disabled) {
  background: var(--soft);
  color: var(--ink);
}

.follow-btn:active:not(:disabled) {
  opacity: .78;
}

.interact-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .25rem .75rem;
  padding: .25rem 0 .65rem;
  border-bottom: 1px solid var(--line);
}

.interact-btn {
  display: inline-flex;
  align-items: center;
  gap: .4rem;
  min-height: 2.5rem;
  padding: .35rem .55rem;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--muted);
  font-size: .82rem;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.interact-btn:first-child {
  margin-left: -.55rem;
}

.interact-btn:hover:not(:disabled) {
  background: var(--soft);
  color: var(--ink);
}

.interact-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.interact-btn.is-active {
  color: var(--ink);
  font-weight: 600;
}

.interact-btn svg {
  width: 1rem;
  height: 1rem;
}

.feedback-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  padding: .45rem 0;
  border-bottom: 1px solid var(--line);
  background: transparent;
  color: var(--muted);
  font-size: .8rem;
}

.feedback-bar.is-error {
  color: #b44137;
}

.feedback-login-btn {
  min-height: 2.5rem;
  padding: .25rem .45rem;
  color: var(--ink);
  font-weight: 550;
  font-size: .8rem;
}

.coin-dialog {
  display: grid;
  gap: 1rem;
}

.coin-hint {
  font-size: .84rem;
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
  gap: .4rem;
  min-height: 5rem;
  padding: .85rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, .25rem);
  background: var(--surface);
  color: var(--ink);
  font-size: .85rem;
}

.coin-choice.active {
  background: var(--ink);
  color: var(--surface);
  border-color: var(--ink);
}

.coin-like-option {
  display: inline-flex;
  align-items: center;
  gap: .5rem;
  font-size: .85rem;
  cursor: pointer;
}

.dialog-actions {
  display: flex;
  justify-content: flex-end;
  gap: .5rem;
}

@media (max-width: 600px) {
  .interact-actions {
    gap: .15rem .35rem;
  }

  .interact-btn,
  .follow-btn,
  .bvid-copy-btn {
    min-height: 2.75rem;
  }

  .bvid-copy-btn {
    margin: -.55rem 0;
  }
}

@media (max-width: 480px) {
  .interact-actions {
    gap: .1rem .2rem;
  }

  .interact-btn {
    padding: .35rem .36rem;
    gap: .25rem;
    font-size: .78rem;
    min-height: 2.75rem;
  }

  .interact-btn:first-child {
    margin-left: -.36rem;
  }

  .interact-btn svg {
    width: .92rem;
    height: .92rem;
  }
}
</style>
