<script setup lang="ts">
import { computed, ref } from 'vue'
import { ChevronRight } from '@lucide/vue'
import { RouterLink } from 'vue-router'
import BlocklistSettingsSection from '@/pages/settings/components/BlocklistSettingsSection.vue'
import { useBlocklistStore } from '@/stores/blocklist'
import { UiAccordion, UiButton, UiSelect, UiSkeleton, UiSwitch } from '@/components/ui'
import { SHORTCUT_GROUPS } from '@/pages/player/hooks/usePlayerShortcuts'
import type { StorageRowView } from '@/pages/settings/types'
import type { DiagnosticsSummary, FeatureSwitchKey, MobileNavPosition, PreferredAudioQuality, PreferredVideoQuality, ThemeMode } from '@/types/app'
import { formatAppDisplayName, formatInstalledPluginsLine, formatLocalDataOverview, formatPlatformLabel } from '@/utils/diagnostics'
import { scrollElementIntoClosestSurface } from '@/utils/scrollSurface'

const THEME_OPTIONS: ReadonlyArray<{ value: ThemeMode; label: string }> = [
  { value: 'system', label: '跟随系统' },
  { value: 'light', label: '浅色' },
  { value: 'dark', label: '深色' },
]

const MOBILE_NAV_OPTIONS: ReadonlyArray<{ value: MobileNavPosition; label: string }> = [
  { value: 'auto', label: '自动' },
  { value: 'bottom', label: '底部' },
  { value: 'top', label: '顶部' },
]

const VIDEO_QUALITY_OPTIONS: Array<{ value: PreferredVideoQuality; label: string }> = [
  { value: 'auto', label: '自动' },
  { value: '2160p', label: '4K' },
  { value: '1080p60', label: '1080P60' },
  { value: '1080p', label: '1080P' },
  { value: '720p', label: '720P' },
  { value: '480p', label: '480P' },
]

const AUDIO_QUALITY_OPTIONS: Array<{ value: PreferredAudioQuality; label: string }> = [
  { value: 'auto', label: '自动最高' },
  { value: 'flac', label: 'Hi-Res 无损' },
  { value: 'high', label: '高品质' },
  { value: 'standard', label: '标准' },
]

const props = withDefaults(defineProps<{
  storageLoaded?: boolean
  loading?: boolean
  appearancePending?: boolean
  mobileNavPending?: boolean
  qualityPrefPending?: boolean
  autoNextPending?: boolean
  resumePending?: boolean
  logoutPending?: boolean
  pendingKeys?: Record<string, boolean>
  userName: string
  loggedIn: boolean
  message: string
  mediaStorage: StorageRowView
  totalStorageLabel: string
  followSystem?: boolean
  themeMode?: ThemeMode
  autoNext?: boolean
  autoPlayNext?: boolean
  resumePlayback?: boolean
  showHomeCategories?: boolean
  showSearchDiscovery?: boolean
  showDanmaku?: boolean
  showSubtitles?: boolean
  enableMiniPlayer?: boolean
  enablePlayerGestures?: boolean
  showComments?: boolean
  showRelated?: boolean
  showCommentBadges?: boolean
  showFollowingNav?: boolean
  showRankingNav?: boolean
  showMessagesNav?: boolean
  showLiveNav?: boolean
  showDownloadsNav?: boolean
  syncCloudHistory?: boolean
  mobileNavPosition?: MobileNavPosition
  preferredVideoQuality?: PreferredVideoQuality
  preferredAudioQuality?: PreferredAudioQuality
  restoreQueueOnLaunch?: boolean
  showVideoChapters?: boolean
  diagnosticsOpen?: boolean
  diagnosticsLoading?: boolean
  diagnosticsSummary?: DiagnosticsSummary | null
  diagnosticsError?: string
  diagnosticsCopyState?: 'idle' | 'copied' | 'error'
  busy?: boolean
  backupBusy?: 'export' | 'import' | ''
  backupMessage?: string
  backupError?: boolean
}>(), {
  pendingKeys: () => ({}),
  autoNext: false,
  autoPlayNext: false,
  resumePlayback: true,
  showHomeCategories: false,
  showSearchDiscovery: false,
  showDanmaku: false,
  showSubtitles: false,
  enableMiniPlayer: true,
  enablePlayerGestures: true,
  showComments: true,
  showRelated: true,
  showCommentBadges: false,
  showFollowingNav: false,
  showRankingNav: false,
  showMessagesNav: false,
  showLiveNav: false,
  showDownloadsNav: false,
  syncCloudHistory: true,
  mobileNavPosition: 'auto',
  preferredVideoQuality: 'auto',
  preferredAudioQuality: 'auto',
  restoreQueueOnLaunch: false,
  showVideoChapters: false,
  diagnosticsOpen: false,
  diagnosticsLoading: false,
  diagnosticsSummary: null,
  diagnosticsError: '',
  diagnosticsCopyState: 'idle',
  backupBusy: '',
  backupMessage: '',
  backupError: false,
})

const emit = defineEmits<{
  clear: []
  exportBackup: []
  importBackup: []
  logout: []
  login: []
  appearance: [followSystem: boolean]
  themeMode: [themeMode: ThemeMode]
  mobileNavPosition: [position: MobileNavPosition]
  preferredVideoQuality: [quality: PreferredVideoQuality]
  preferredAudioQuality: [quality: PreferredAudioQuality]
  featureSwitch: [key: FeatureSwitchKey, value: boolean]
  autoNext: [autoNext: boolean]
  resumePlayback: [resumePlayback: boolean]
  reload: []
  toggleDiagnostics: [open: boolean]
  copyDiagnostics: []
  retryDiagnostics: []
}>()

const activeThemeMode = computed<ThemeMode>(() => props.themeMode ?? (props.followSystem ? 'system' : 'light'))
const blocklistStore = useBlocklistStore()
const blocklistOpen = ref(false)
const blocklistAccordionLabel = computed(() => `屏蔽管理 · 共 ${blocklistStore.totalRules} 条规则`)
const resolvedAutoPlayNext = computed(() => props.autoPlayNext ?? props.autoNext)

function onThemeSelect(mode: ThemeMode) {
  if (props.appearancePending || mode === activeThemeMode.value) return
  emit('themeMode', mode)
  emit('appearance', mode === 'system')
}

function onMobileNavSelect(position: MobileNavPosition) {
  if (props.mobileNavPending || position === props.mobileNavPosition) return
  emit('mobileNavPosition', position)
}

function toggleSwitch(key: FeatureSwitchKey, value: boolean) {
  emit('featureSwitch', key, value)
  if (key === 'autoPlayNext') emit('autoNext', value)
}

function isSwitchPending(key: FeatureSwitchKey): boolean {
  if (key === 'autoPlayNext') return Boolean(props.autoNextPending || props.pendingKeys[key])
  return Boolean(props.pendingKeys[key])
}

const diagnosticsRowRef = ref<HTMLElement>()
const platformLabel = computed(() =>
  props.diagnosticsSummary ? formatPlatformLabel(props.diagnosticsSummary.platform) : '',
)
const pluginsLabel = computed(() =>
  props.diagnosticsSummary ? formatInstalledPluginsLine(props.diagnosticsSummary.plugins) : '',
)
const localDataLabel = computed(() =>
  props.diagnosticsSummary ? formatLocalDataOverview(props.diagnosticsSummary) : '',
)

function scrollToDiagnostics() {
  const el = diagnosticsRowRef.value
  if (!el) return
  const reduced =
    typeof window !== 'undefined'
    && typeof window.matchMedia === 'function'
    && window.matchMedia('(prefers-reduced-motion: reduce)').matches
  scrollElementIntoClosestSurface(el, { block: 'center', behavior: reduced ? 'auto' : 'smooth' })
}

defineExpose({ scrollToDiagnostics })
</script>
<template>
  <section class="settings-page" aria-label="设置">
    <!-- 1. 账号与外观 -->
    <section class="settings-group" aria-label="账号与外观">
      <h2 class="settings-group-title">账号与外观</h2>
      <div class="settings-card">
        <div class="setting-row">
          <span class="setting-title">账号</span>
          <div class="row-control">
            <span class="value">{{ loggedIn ? userName : '未登录' }}</span>
            <UiButton
              class="action-pill"
              :class="{ primary: !loggedIn }"
              :loading="logoutPending"
              @click="loggedIn ? emit('logout') : emit('login')"
            >
              {{ loggedIn ? '退出' : '登录' }}
            </UiButton>
          </div>
        </div>

        <div class="setting-row setting-row-appearance">
          <span class="setting-title">外观</span>
          <div class="appearance-options" role="radiogroup" aria-label="外观模式">
            <button
              v-for="item in THEME_OPTIONS"
              :key="item.value"
              type="button"
              role="radio"
              class="appearance-option"
              :class="{ 'is-active': activeThemeMode === item.value }"
              :aria-checked="activeThemeMode === item.value"
              :disabled="appearancePending"
              @click="onThemeSelect(item.value)"
            >
              {{ item.label }}
            </button>
          </div>
        </div>

        <div class="setting-accordion-row">
          <UiAccordion label="快捷键说明">
            <div class="shortcut-sections">
              <div v-for="group in SHORTCUT_GROUPS" :key="group.title" class="shortcut-section">
                <p class="shortcut-group-heading">{{ group.title }}</p>
                <dl class="shortcut-list">
                  <div v-for="item in group.items" :key="item.label" class="shortcut-item">
                    <dt><kbd class="shortcut-key">{{ item.keys.join(' / ') }}</kbd></dt>
                    <dd>{{ item.label }}</dd>
                  </div>
                </dl>
              </div>
            </div>
          </UiAccordion>
        </div>
      </div>
    </section>

    <!-- 2. 界面精简 -->
    <section class="settings-group" aria-label="界面精简">
      <h2 class="settings-group-title">界面精简</h2>
      <div class="settings-card">
        <div class="setting-row setting-row-appearance">
          <span class="setting-label">
            <span class="setting-title">手机端导航位置</span>
            <small class="setting-hint">自动在手机屏幕启用底部单手导航，或固定在顶部</small>
          </span>
          <div class="appearance-options" role="radiogroup" aria-label="手机端导航位置">
            <button
              v-for="item in MOBILE_NAV_OPTIONS"
              :key="item.value"
              type="button"
              role="radio"
              class="appearance-option"
              :class="{ 'is-active': mobileNavPosition === item.value }"
              :aria-checked="mobileNavPosition === item.value"
              :disabled="mobileNavPending"
              @click="onMobileNavSelect(item.value)"
            >
              {{ item.label }}
            </button>
          </div>
        </div>

        <div class="setting-accordion-row" data-testid="settings-nav-accordion">
          <UiAccordion label="导航栏入口定制">
            <div class="nav-accordion-rows">
              <label class="setting-row is-toggle is-nested">
                <span class="setting-label">
                  <span class="setting-title">顶栏显示「动态」</span>
                  <small class="setting-hint">在导航栏显示关注 UP 主动态入口</small>
                </span>
                <UiSwitch
                  aria-label="顶栏显示「动态」"
                  :model-value="showFollowingNav"
                  :disabled="isSwitchPending('showFollowingNav')"
                  :aria-busy="isSwitchPending('showFollowingNav')"
                  @change="value => toggleSwitch('showFollowingNav', value)"
                />
              </label>

              <label class="setting-row is-toggle is-nested">
                <span class="setting-label">
                  <span class="setting-title">显示排行榜入口</span>
                  <small class="setting-hint">在导航栏显示全站与分区 14 榜入口</small>
                </span>
                <UiSwitch
                  aria-label="显示排行榜入口"
                  :model-value="showRankingNav"
                  :disabled="isSwitchPending('showRankingNav')"
                  :aria-busy="isSwitchPending('showRankingNav')"
                  @change="value => toggleSwitch('showRankingNav', value)"
                />
              </label>

              <label class="setting-row is-toggle is-nested">
                <span class="setting-label">
                  <span class="setting-title">显示直播入口</span>
                  <small class="setting-hint">在导航栏显示直播广场与关注主播开播入口</small>
                </span>
                <UiSwitch
                  aria-label="显示直播入口"
                  :model-value="showLiveNav"
                  :disabled="isSwitchPending('showLiveNav')"
                  :aria-busy="isSwitchPending('showLiveNav')"
                  @change="value => toggleSwitch('showLiveNav', value)"
                />
              </label>

              <label class="setting-row is-toggle is-nested">
                <span class="setting-label">
                  <span class="setting-title">显示消息中心入口</span>
                  <small class="setting-hint">在顶部导航栏显示未读消息与回复通知入口</small>
                </span>
                <UiSwitch
                  aria-label="显示消息中心入口"
                  :model-value="showMessagesNav"
                  :disabled="isSwitchPending('showMessagesNav')"
                  :aria-busy="isSwitchPending('showMessagesNav')"
                  @change="value => toggleSwitch('showMessagesNav', value)"
                />
              </label>

              <label class="setting-row is-toggle is-nested">
                <span class="setting-label">
                  <span class="setting-title">显示离线缓存入口</span>
                  <small class="setting-hint">在导航栏显示本地离线视频与音频缓存入口</small>
                </span>
                <UiSwitch
                  aria-label="显示离线缓存入口"
                  :model-value="showDownloadsNav"
                  :disabled="isSwitchPending('showDownloadsNav')"
                  :aria-busy="isSwitchPending('showDownloadsNav')"
                  @change="value => toggleSwitch('showDownloadsNav', value)"
                />
              </label>
            </div>
          </UiAccordion>
        </div>

        <label class="setting-row is-toggle">
          <span class="setting-label">
            <span class="setting-title">首页分类栏</span>
            <small class="setting-hint">在首页顶部显示分区切换</small>
          </span>
          <UiSwitch
            aria-label="首页分类栏"
            :model-value="showHomeCategories"
            :disabled="isSwitchPending('showHomeCategories')"
            :aria-busy="isSwitchPending('showHomeCategories')"
            @change="value => toggleSwitch('showHomeCategories', value)"
          />
        </label>

        <label class="setting-row is-toggle">
          <span class="setting-label">
            <span class="setting-title">搜索热榜与历史</span>
            <small class="setting-hint">搜索页空白时展示搜索历史与热门词</small>
          </span>
          <UiSwitch
            aria-label="搜索热榜与历史"
            :model-value="showSearchDiscovery"
            :disabled="isSwitchPending('showSearchDiscovery')"
            :aria-busy="isSwitchPending('showSearchDiscovery')"
            @change="value => toggleSwitch('showSearchDiscovery', value)"
          />
        </label>

        <label class="setting-row is-toggle">
          <span class="setting-label">
            <span class="setting-title">显示评论区</span>
            <small class="setting-hint">在播放页下方展示评论与回复</small>
          </span>
          <UiSwitch
            aria-label="显示评论区"
            :model-value="showComments"
            :disabled="isSwitchPending('showComments')"
            :aria-busy="isSwitchPending('showComments')"
            @change="value => toggleSwitch('showComments', value)"
          />
        </label>

        <label
          class="setting-row is-toggle"
          :class="{ 'is-disabled': !showComments }"
          data-testid="setting-comment-badges-row"
        >
          <span class="setting-label">
            <span class="setting-title">评论等级与属地</span>
            <small class="setting-hint">在评论中显示用户等级与 IP 属地</small>
          </span>
          <UiSwitch
            aria-label="评论等级与属地"
            :model-value="showCommentBadges"
            :disabled="!showComments || isSwitchPending('showCommentBadges')"
            :aria-busy="isSwitchPending('showCommentBadges')"
            @change="value => showComments && toggleSwitch('showCommentBadges', value)"
          />
        </label>

        <label class="setting-row is-toggle">
          <span class="setting-label">
            <span class="setting-title">显示相关推荐</span>
            <small class="setting-hint">在播放页展示相关视频推荐</small>
          </span>
          <UiSwitch
            aria-label="显示相关推荐"
            :model-value="showRelated"
            :disabled="isSwitchPending('showRelated')"
            :aria-busy="isSwitchPending('showRelated')"
            @change="value => toggleSwitch('showRelated', value)"
          />
        </label>

        <label class="setting-row is-toggle">
          <span class="setting-label">
            <span class="setting-title">视频章节分段</span>
            <small class="setting-hint">在带章节的长视频上显示进度条刻度与章节目录</small>
          </span>
          <UiSwitch
            aria-label="视频章节分段"
            :model-value="showVideoChapters"
            :disabled="isSwitchPending('showVideoChapters')"
            :aria-busy="isSwitchPending('showVideoChapters')"
            @change="value => toggleSwitch('showVideoChapters', value)"
          />
        </label>

        <div class="setting-accordion-row" data-testid="settings-blocklist-section">
          <UiAccordion
            :label="blocklistAccordionLabel"
            :open="blocklistOpen"
            @toggle="open => { blocklistOpen = Boolean(open) }"
          >
            <div class="blocklist-accordion-slot">
              <BlocklistSettingsSection v-if="blocklistOpen" />
            </div>
          </UiAccordion>
        </div>
      </div>
    </section>

    <!-- 3. 播放体验 -->
    <section class="settings-group" aria-label="播放体验">
      <h2 class="settings-group-title">播放体验</h2>
      <div class="settings-card">
        <div class="setting-row">
          <span class="setting-label">
            <span class="setting-title">首选画质</span>
            <small class="setting-hint">新视频自动匹配不高于此档位的清晰度</small>
          </span>
          <UiSelect
            class="pref-select"
            aria-label="首选画质"
            data-testid="settings-video-quality"
            :model-value="preferredVideoQuality"
            :items="VIDEO_QUALITY_OPTIONS"
            :disabled="qualityPrefPending"
            @change="value => emit('preferredVideoQuality', String(value) as PreferredVideoQuality)"
          />
        </div>

        <div class="setting-row">
          <span class="setting-label">
            <span class="setting-title">首选音质</span>
            <small class="setting-hint">支持设备将优先匹配 Hi-Res 无损 FLAC 音轨</small>
          </span>
          <UiSelect
            class="pref-select"
            aria-label="首选音质"
            data-testid="settings-audio-quality"
            :model-value="preferredAudioQuality"
            :items="AUDIO_QUALITY_OPTIONS"
            :disabled="qualityPrefPending"
            @change="value => emit('preferredAudioQuality', String(value) as PreferredAudioQuality)"
          />
        </div>

        <label class="setting-row is-toggle">
          <span class="setting-label">
            <span class="setting-title">启动时恢复上次播放队列</span>
            <small class="setting-hint">仅恢复列表与位置，不会自动播放声音；关闭后立即清除本地记录</small>
          </span>
          <UiSwitch
            aria-label="启动时恢复上次播放队列"
            :model-value="restoreQueueOnLaunch"
            :disabled="isSwitchPending('restoreQueueOnLaunch')"
            :aria-busy="isSwitchPending('restoreQueueOnLaunch')"
            @change="value => toggleSwitch('restoreQueueOnLaunch', value)"
          />
        </label>

        <label class="setting-row is-toggle">
          <span class="setting-label">
            <span class="setting-title">弹幕显示</span>
            <small class="setting-hint">在视频画面上显示弹幕及快捷开关</small>
          </span>
          <UiSwitch
            aria-label="弹幕显示"
            :model-value="showDanmaku"
            :disabled="isSwitchPending('showDanmaku')"
            :aria-busy="isSwitchPending('showDanmaku')"
            @change="value => toggleSwitch('showDanmaku', value)"
          />
        </label>

        <label class="setting-row is-toggle">
          <span class="setting-label">
            <span class="setting-title">视频字幕</span>
            <small class="setting-hint">在视频画面上显示字幕浮层与字幕列表</small>
          </span>
          <UiSwitch
            aria-label="视频字幕"
            :model-value="showSubtitles"
            :disabled="isSwitchPending('showSubtitles')"
            :aria-busy="isSwitchPending('showSubtitles')"
            @change="value => toggleSwitch('showSubtitles', value)"
          />
        </label>

        <label class="setting-row is-toggle">
          <span class="setting-label">
            <span class="setting-title">自动连播</span>
            <small class="setting-hint">当前视频结束后自动播放下一个</small>
          </span>
          <UiSwitch
            aria-label="自动连播"
            :model-value="resolvedAutoPlayNext"
            :disabled="isSwitchPending('autoPlayNext')"
            :aria-busy="isSwitchPending('autoPlayNext')"
            @change="value => toggleSwitch('autoPlayNext', value)"
          />
        </label>

        <label class="setting-row is-toggle">
          <span class="setting-label">
            <span class="setting-title">后台迷你播放条</span>
            <small class="setting-hint">离开播放页时在底部保持迷你播放条</small>
          </span>
          <UiSwitch
            aria-label="后台迷你播放条"
            :model-value="enableMiniPlayer"
            :disabled="isSwitchPending('enableMiniPlayer')"
            :aria-busy="isSwitchPending('enableMiniPlayer')"
            @change="value => toggleSwitch('enableMiniPlayer', value)"
          />
        </label>

        <label class="setting-row is-toggle">
          <span class="setting-label">
            <span class="setting-title">播放器触控手势</span>
            <small class="setting-hint">触屏观影时支持横滑调进度，全屏支持左滑亮度与右滑音量，不影响桌面鼠标与边缘返回</small>
          </span>
          <UiSwitch
            aria-label="播放器触控手势"
            data-testid="settings-player-gestures"
            :model-value="enablePlayerGestures"
            :disabled="isSwitchPending('enablePlayerGestures')"
            :aria-busy="isSwitchPending('enablePlayerGestures')"
            @change="value => toggleSwitch('enablePlayerGestures', value)"
          />
        </label>

        <label class="setting-row is-toggle">
          <span class="setting-label">
            <span class="setting-title">断点续播</span>
            <small class="setting-hint">打开已看视频时自动从上次播放位置继续</small>
          </span>
          <UiSwitch
            aria-label="断点续播"
            :model-value="resumePlayback"
            :disabled="resumePending"
            :aria-busy="resumePending"
            @change="value => emit('resumePlayback', value)"
          />
        </label>

        <label class="setting-row is-toggle">
          <span class="setting-label">
            <span class="setting-title">同步 B 站云端播放进度</span>
            <small class="setting-hint">已登录时定时向 B 站云端历史同步播放位置</small>
          </span>
          <UiSwitch
            aria-label="同步 B 站云端播放进度"
            :model-value="syncCloudHistory"
            :disabled="isSwitchPending('syncCloudHistory')"
            :aria-busy="isSwitchPending('syncCloudHistory')"
            @change="value => toggleSwitch('syncCloudHistory', value)"
          />
        </label>
      </div>
    </section>

    <!-- 4. 插件与存储 -->
    <section class="settings-group" aria-label="插件与存储">
      <h2 class="settings-group-title">插件与存储</h2>
      <div class="settings-card">
        <div class="setting-row">
          <span class="setting-title">扩展插件</span>
          <RouterLink to="/plugins" class="row-link">
            <span>管理插件与插件数据</span>
            <ChevronRight class="link-chevron" aria-hidden="true" />
          </RouterLink>
        </div>

        <div class="setting-row">
          <span class="setting-title">离线缓存</span>
          <RouterLink to="/downloads" class="row-link">
            <span>管理已缓存视频与音频</span>
            <ChevronRight class="link-chevron" aria-hidden="true" />
          </RouterLink>
        </div>

        <div class="setting-row setting-row-backup">
          <span class="setting-label">
            <span class="setting-title">备份与迁移</span>
            <small class="setting-hint">备份或合并导入本地收藏夹与片段书签 (.miaobili.json / .miaomusic.json)</small>
          </span>
          <div class="row-control">
            <UiButton
              class="action-pill backup-import-btn"
              :loading="backupBusy === 'import'"
              :disabled="!!backupBusy"
              data-testid="settings-import-backup"
              @click="emit('importBackup')"
            >
              {{ backupBusy === 'import' ? '导入中…' : '导入备份' }}
            </UiButton>
            <UiButton
              class="action-pill backup-export-btn"
              :loading="backupBusy === 'export'"
              :disabled="!!backupBusy"
              data-testid="settings-export-backup"
              @click="emit('exportBackup')"
            >
              {{ backupBusy === 'export' ? '导出中…' : '导出备份' }}
            </UiButton>
          </div>
        </div>

        <p
          v-if="backupMessage"
          class="backup-status"
          :class="{ 'is-error': backupError }"
          role="status"
          data-testid="backup-status"
        >
          {{ backupMessage }}
        </p>

        <div class="setting-row">
          <span class="setting-title">本地缓存</span>
          <div class="row-control">
            <UiSkeleton v-if="loading" width="4.5rem" height=".85rem" label="正在读取存储用量" />
            <span v-else-if="storageLoaded" class="value">{{ mediaStorage.sizeLabel }}</span>
            <UiButton v-else class="action-pill" @click="emit('reload')">重新读取</UiButton>
            <UiButton class="action-pill" :loading="busy" :disabled="!storageLoaded" @click="emit('clear')">
              {{ busy ? '清理中…' : '清理缓存' }}
            </UiButton>
          </div>
        </div>

        <div ref="diagnosticsRowRef" class="setting-accordion-row diagnostics-row" data-testid="settings-diagnostics-section">
          <UiAccordion
            label="关于与诊断"
            :open="diagnosticsOpen"
            @toggle="open => emit('toggleDiagnostics', Boolean(open))"
          >
            <div class="diag-body">
              <UiSkeleton v-if="diagnosticsLoading && !diagnosticsSummary" :lines="4" />
              <div v-else-if="diagnosticsError && !diagnosticsSummary" class="diag-error" role="alert">
                <span>{{ diagnosticsError }}</span>
                <UiButton class="action-pill" @click="emit('retryDiagnostics')">重试</UiButton>
              </div>
              <template v-else-if="diagnosticsSummary">
                <dl class="diag-list">
                  <div class="diag-item">
                    <dt>应用版本</dt>
                    <dd>{{ formatAppDisplayName(diagnosticsSummary.appName) }} v{{ diagnosticsSummary.appVersion }}</dd>
                  </div>
                  <div class="diag-item">
                    <dt>运行平台</dt>
                    <dd>{{ platformLabel }}</dd>
                  </div>
                  <div class="diag-item">
                    <dt>已安装插件{{ diagnosticsSummary.plugins.length ? `（${diagnosticsSummary.plugins.length}）` : '' }}</dt>
                    <dd>{{ pluginsLabel }}</dd>
                  </div>
                  <div class="diag-item">
                    <dt>本地数据概览</dt>
                    <dd>{{ localDataLabel }}</dd>
                  </div>
                </dl>
                <div class="diag-footer">
                  <UiButton
                    class="action-pill diag-copy-btn"
                    :class="{ 'is-error': diagnosticsCopyState === 'error' }"
                    data-testid="copy-diagnostics-btn"
                    @click="emit('copyDiagnostics')"
                  >
                    {{ diagnosticsCopyState === 'copied' ? '已复制脱敏摘要' : diagnosticsCopyState === 'error' ? '复制失败' : '复制诊断摘要' }}
                  </UiButton>
                  <p class="diag-privacy-note">仅包含版本与本地统计，不含账号、Cookie 或私密路径</p>
                </div>
              </template>
            </div>
          </UiAccordion>
        </div>
      </div>
    </section>

    <p v-if="message" class="message" role="status">{{ message }}</p>
  </section>
</template>
<style scoped>
.settings-page {
  width: min(100%, 40rem);
  margin: 0.75rem auto 1.5rem;
  display: grid;
  gap: 1.5rem;
}

.settings-group {
  display: grid;
  gap: 0.5rem;
  min-width: 0;
}

.settings-group-title {
  margin: 0;
  padding: 0 0.35rem;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: var(--muted);
  letter-spacing: 0.02em;
}

.settings-card {
  display: grid;
  min-width: 0;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  overflow: clip;
}

.settings-card > * + * {
  position: relative;
}

.settings-card > * + *::before {
  content: '';
  position: absolute;
  top: 0;
  left: 1rem;
  right: 0;
  height: 1px;
  background: var(--border-subtle);
  pointer-events: none;
}

.setting-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 1rem;
  min-height: 3.5rem;
  padding: 0.75rem 1rem;
  font-size: var(--text-body, 0.875rem);
  color: var(--ink);
  min-width: 0;
}

.setting-row.is-toggle {
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.setting-row.is-toggle:hover:not(.is-disabled) {
  background: var(--surface-hover);
}

.setting-row.is-toggle:active:not(.is-disabled) {
  opacity: 0.82;
}

.setting-row.is-disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.setting-row.is-nested {
  padding: 0.65rem 0.25rem;
  min-height: 3.25rem;
  border-radius: var(--radius-sm, 10px);
}

.setting-row.is-nested + .setting-row.is-nested {
  border-top: 1px solid var(--border-subtle);
  border-radius: 0;
}

.setting-title {
  color: var(--ink);
  font-weight: 450;
}

.nav-accordion-rows {
  display: grid;
  padding: 0.25rem 0 0.25rem;
}

.row-control {
  display: flex;
  gap: 0.5rem;
  align-items: center;
  flex-shrink: 0;
  flex-wrap: wrap;
}

.setting-label {
  display: grid;
  gap: 0.15rem;
  min-width: 0;
}

.setting-hint {
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  font-weight: 400;
  line-height: 1.45;
}

.value {
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  font-variant-numeric: tabular-nums;
}

/* Segmented Pill Radiogroup (Apple/Linear v3) */
.appearance-options {
  display: inline-flex;
  align-items: center;
  gap: 0.2rem;
  padding: 0.2rem;
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  flex-shrink: 0;
}

.appearance-option {
  min-height: 2.25rem;
  padding: 0.35rem 0.65rem;
  border: 1px solid transparent;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.appearance-option:hover:not(:disabled) {
  color: var(--ink);
}

.appearance-option:active:not(:disabled) {
  opacity: 0.78;
}

.appearance-option.is-active {
  background: var(--surface-1);
  color: var(--ink);
  font-weight: 600;
  border-color: var(--border-subtle);
  box-shadow: var(--shadow-sm);
}

:root[data-appearance="dark"] .appearance-option.is-active {
  background: var(--surface-3);
  border-color: var(--border-strong);
}

@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .appearance-option.is-active {
    background: var(--surface-3);
    border-color: var(--border-strong);
  }
}

.setting-accordion-row {
  padding: 0 1rem;
  font-size: var(--text-body, 0.875rem);
  min-width: 0;
}

.setting-accordion-row :deep(.ui-accordion-trigger) {
  color: var(--ink);
  font-size: var(--text-body, 0.875rem);
  font-weight: 450;
  min-height: 3.35rem;
  padding: 0.65rem 0;
}

.setting-accordion-row :deep(.ui-accordion-inner) {
  padding: 0.25rem 0 1rem;
}

.blocklist-accordion-slot {
  padding-top: 0.25rem;
}

.shortcut-sections {
  display: grid;
  gap: 1rem;
  padding-top: 0.25rem;
}

.shortcut-section {
  display: grid;
  gap: 0.35rem;
}

.shortcut-group-heading {
  margin: 0;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: var(--muted);
}

.shortcut-list {
  display: grid;
  margin: 0;
  padding: 0.25rem 0.75rem;
  background: var(--surface-2);
  border-radius: var(--radius-md, 12px);
}

.shortcut-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 1rem;
  min-height: 2.35rem;
  padding: 0.35rem 0;
  border-top: 1px solid var(--border-subtle);
  font-size: var(--text-meta, 0.8125rem);
}

.shortcut-item:first-child {
  border-top: 0;
}

.shortcut-item dt {
  flex-shrink: 0;
}

.shortcut-item dd {
  margin: 0;
  color: var(--muted);
  text-align: right;
}

.shortcut-key {
  display: inline-block;
  padding: 0.15rem 0.45rem;
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  font-family: var(--font-mono);
  font-size: 0.72rem;
  color: var(--ink);
  font-variant-numeric: tabular-nums;
}

.row-link {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  min-height: 2.25rem;
  padding: 0.25rem 0.65rem;
  margin-right: -0.45rem;
  border-radius: var(--radius-pill, 999px);
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  text-decoration: none;
  white-space: nowrap;
  transition: color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing);
}

.row-link:hover {
  color: var(--ink);
  background: var(--surface-2);
}

.row-link:active {
  opacity: 0.78;
}

.link-chevron {
  width: 0.95rem;
  height: 0.95rem;
  flex-shrink: 0;
}

.pref-select {
  flex-shrink: 0;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink);
  min-height: 2.25rem;
}

.action-pill {
  font-size: var(--text-meta, 0.8125rem);
  min-height: 2.25rem;
  padding: 0.35rem 0.9rem;
}

.backup-status {
  margin: 0;
  padding: 0.65rem 1rem;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  background: var(--surface-2);
  line-height: 1.5;
}

.backup-status.is-error {
  color: var(--danger);
  background: var(--danger-soft);
}

.diag-body {
  display: grid;
  gap: 0.85rem;
  padding: 0.25rem 0 0.25rem;
  min-width: 0;
}

.diag-list {
  display: grid;
  margin: 0;
  padding: 0.25rem 0.85rem;
  background: var(--surface-2);
  border-radius: var(--radius-md, 12px);
  min-width: 0;
}

.diag-item {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 0.5rem 1.25rem;
  min-height: 2.35rem;
  padding: 0.45rem 0;
  border-top: 1px solid var(--border-subtle);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.5;
  min-width: 0;
}

.diag-item:first-child {
  border-top: 0;
}

.diag-item dt {
  color: var(--muted);
  flex-shrink: 0;
  white-space: nowrap;
}

.diag-item dd {
  margin: 0;
  color: var(--ink);
  text-align: right;
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
  min-width: 0;
}

.diag-footer {
  display: grid;
  justify-items: start;
  gap: 0.45rem;
}

.diag-copy-btn.is-error {
  color: var(--danger);
}

.diag-privacy-note {
  margin: 0;
  font-size: 0.72rem;
  color: var(--muted);
  line-height: 1.5;
}

.diag-error {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--danger);
}

.message {
  margin: 0;
  padding: 0.65rem 1rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

@media (max-width: 480px) {
  .diag-item {
    flex-direction: column;
    align-items: flex-start;
    gap: 0.2rem;
  }
  .diag-item dd {
    text-align: left;
  }
}

@media (max-width: 600px) {
  .settings-page {
    margin-top: 0.25rem;
    gap: 1.25rem;
  }
  .setting-row {
    min-height: 3.75rem;
    padding: 0.75rem 0.9rem;
  }
  .setting-accordion-row {
    padding: 0 0.9rem;
  }
  .setting-row-appearance,
  .setting-row-backup {
    flex-wrap: wrap;
    gap: 0.6rem 0.85rem;
  }
  .appearance-option {
    min-height: 2.25rem;
    padding: 0.35rem 0.65rem;
  }
  .row-link,
  .action-pill,
  .pref-select {
    min-height: 2.5rem;
  }
}
</style>
