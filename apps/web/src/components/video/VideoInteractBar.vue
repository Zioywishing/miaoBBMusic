<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import {
  Check,
  Coins,
  Copy,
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
  openSpace: [mid: string]
  relationChange: [relation: VideoRelationModel, stats: VideoStatsModel | null]
}>()

const services = useServices()
const router = useRouter()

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
let copiedTimer: ReturnType<typeof setTimeout> | null = null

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

const likeLabel = computed(() =>
  likeCount.value > 0 ? formatCompactCount(likeCount.value) : '点赞',
)
const coinLabel = computed(() =>
  coinCount.value > 0 ? formatCompactCount(coinCount.value) : '投币',
)
const favoriteLabel = computed(() =>
  favoriteCount.value > 0
    ? `${isFavorited.value ? '已收藏' : '收藏'} ${formatCompactCount(favoriteCount.value)}`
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
    }, 2000)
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
})
</script>

<template>
  <div class="interact-bar">
    <div class="meta-strip">
      <span v-if="viewCount > 0">{{ formatCompactCount(viewCount) }}播放</span>
      <span v-if="danmakuTotal !== null">{{ formatCompactCount(danmakuTotal) }}弹幕</span>
      <span v-if="pubdateLabel">{{ pubdateLabel }}</span>
      <span v-if="displayBvid" class="bvid-tag">{{ displayBvid }}</span>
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
        :class="{ primary: !following }"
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
        :class="{ primary: liked }"
        :loading="pendingAction === 'like'"
        :disabled="disabled || (!!pendingAction && pendingAction !== 'like')"
        :aria-pressed="liked"
        aria-label="点赞"
        @click="toggleLike"
      >
        <ThumbsUp />
        <span>{{ likeLabel }}</span>
      </UiButton>

      <UiButton
        class="interact-btn"
        :class="{ primary: coined > 0 }"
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
        :class="{ primary: isTripled }"
        :loading="pendingAction === 'triple'"
        :disabled="disabled || (!!pendingAction && pendingAction !== 'triple')"
        :aria-pressed="isTripled"
        aria-label="一键三连"
        @click="triggerTriple"
      >
        <Sparkles />
        <span>{{ isTripled ? '已三连' : '一键三连' }}</span>
      </UiButton>

      <UiButton
        class="interact-btn"
        :class="{ primary: isFavorited }"
        :disabled="disabled"
        :aria-pressed="isFavorited"
        aria-label="收藏"
        @click="emit('openFavorite')"
      >
        <Check v-if="isFavorited" />
        <Star v-else />
        <span>{{ favoriteLabel }}</span>
      </UiButton>

      <UiButton
        class="interact-btn copy-btn"
        :disabled="disabled"
        aria-label="复制 BV 号"
        @click="copyBvid"
      >
        <Check v-if="copied" />
        <Copy v-else />
        <span>{{ copied ? '已复制' : '复制 BV 号' }}</span>
      </UiButton>
    </div>

    <div
      v-if="feedback"
      class="feedback-bar"
      :class="{ 'is-error': feedbackError }"
      :role="feedbackError ? 'alert' : 'status'"
    >
      <span>{{ feedback }}</span>
      <UiButton v-if="feedbackNeedsLogin" class="feedback-login-btn" @click="goToLogin">去登录</UiButton>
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
  gap: .85rem;
  padding-bottom: 1rem;
  border-bottom: 1px solid var(--line);
}

.meta-strip {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .35rem .85rem;
  font-size: .78rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.bvid-tag {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: .74rem;
  padding: .05rem .35rem;
  border-radius: .2rem;
  background: var(--soft);
  border: 1px solid var(--line);
}

.up-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
}

.up-identity {
  display: inline-flex;
  align-items: center;
  gap: .65rem;
  min-width: 0;
  min-height: 2.5rem;
  padding: 0;
  border: 0;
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
  font-size: .82rem;
}

.interact-actions {
  display: flex;
  flex-wrap: wrap;
  gap: .5rem;
}

.interact-btn {
  font-size: .82rem;
  font-variant-numeric: tabular-nums;
  padding: .35rem .75rem;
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
  padding: .55rem .75rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, .25rem);
  background: var(--soft);
  color: var(--ink);
  font-size: .8rem;
}

.feedback-bar.is-error {
  color: #b44137;
}

.feedback-login-btn {
  min-height: 2rem;
  padding: .2rem .65rem;
  font-size: .78rem;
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
</style>
