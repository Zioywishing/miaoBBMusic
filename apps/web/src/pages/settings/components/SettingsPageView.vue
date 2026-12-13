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

function openShortcutHelpDialog() {
  window.dispatchEvent(new CustomEvent('miaomusic:open-shortcuts'))
}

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
  showComments?: boolean
  showRelated?: boolean
  showCommentBadges?: boolean
  showResumePrompt?: boolean
  showFollowingNav?: boolean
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
  showComments: true,
  showRelated: true,
  showCommentBadges: false,
  showResumePrompt: false,
  showFollowingNav: false,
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
  if (!el || typeof el.scrollIntoView !== 'function') return
  const reduced =
    typeof window !== 'undefined'
    && typeof window.matchMedia === 'function'
    && window.matchMedia('(prefers-reduced-motion: reduce)').matches
  el.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'center' })
}

defineExpose({ scrollToDiagnostics })
</script>
<template>
  <section class="settings-page" aria-label="设置">
    <!-- 1. 账号与外观 -->
    <section class="settings-group" aria-label="账号与外观">
      <h2 class="settings-group-title">账号与外观</h2>

      <div class="setting-row">
        <span>账号</span>
        <div class="row-control">
          <span class="value">{{ loggedIn ? userName : '未登录' }}</span>
          <UiButton class="text-button" :loading="logoutPending" @click="loggedIn ? emit('logout') : emit('login')">
            {{ loggedIn ? '退出' : '登录' }}
          </UiButton>
        </div>
      </div>

      <div class="setting-row setting-row-appearance">
        <span>外观</span>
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
            <button type="button" class="shortcut-dialog-trigger" @click="openShortcutHelpDialog">
              在弹窗中查看快捷键一览
            </button>
          </div>
        </UiAccordion>
      </div>
    </section>

    <!-- 2. 界面精简 -->
    <section class="settings-group" aria-label="界面精简">
      <h2 class="settings-group-title">界面精简</h2>

      <div class="setting-row setting-row-appearance">
        <span class="setting-label">
          <span>手机端导航位置</span>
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

      <label class="setting-row is-toggle">
        <span class="setting-label">
          <span>顶栏显示「动态」</span>
          <small class="setting-hint">在顶部导航栏显示关注 UP 主动态入口</small>
        </span>
        <UiSwitch
          aria-label="顶栏显示「动态」"
          :model-value="showFollowingNav"
          :disabled="isSwitchPending('showFollowingNav')"
          :aria-busy="isSwitchPending('showFollowingNav')"
          @change="value => toggleSwitch('showFollowingNav', value)"
        />
      </label>

      <label class="setting-row is-toggle">
        <span class="setting-label">
          <span>显示消息中心入口</span>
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

      <label class="setting-row is-toggle">
        <span class="setting-label">
          <span>显示直播入口</span>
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

      <label class="setting-row is-toggle">
        <span class="setting-label">
          <span>显示离线缓存入口</span>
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

      <label class="setting-row is-toggle">
        <span class="setting-label">
          <span>首页分类栏</span>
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
          <span>搜索热榜与历史</span>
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
          <span>显示评论区</span>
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

      <label class="setting-row is-toggle">
        <span class="setting-label">
          <span>评论等级与属地</span>
          <small class="setting-hint">在评论中显示用户等级与 IP 属地</small>
        </span>
        <UiSwitch
          aria-label="评论等级与属地"
          :model-value="showCommentBadges"
          :disabled="isSwitchPending('showCommentBadges')"
          :aria-busy="isSwitchPending('showCommentBadges')"
          @change="value => toggleSwitch('showCommentBadges', value)"
        />
      </label>

      <label class="setting-row is-toggle">
        <span class="setting-label">
          <span>显示相关推荐</span>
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
          <span>观看进度继续提示</span>
          <small class="setting-hint">打开已看视频时提示从上次位置继续</small>
        </span>
        <UiSwitch
          aria-label="观看进度继续提示"
          :model-value="showResumePrompt"
          :disabled="isSwitchPending('showResumePrompt')"
          :aria-busy="isSwitchPending('showResumePrompt')"
          @change="value => toggleSwitch('showResumePrompt', value)"
        />
      </label>

      <label class="setting-row is-toggle">
        <span class="setting-label">
          <span>视频章节分段</span>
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
    </section>

    <!-- 3. 播放体验 -->
    <section class="settings-group" aria-label="播放体验">
      <h2 class="settings-group-title">播放体验</h2>

      <div class="setting-row">
        <span class="setting-label">
          <span>首选画质</span>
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
          <span>首选音质</span>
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
          <span>启动时恢复上次播放队列</span>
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
          <span>弹幕显示</span>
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
          <span>字幕与互动歌词</span>
          <small class="setting-hint">显示视频字幕浮层与互动歌词面板</small>
        </span>
        <UiSwitch
          aria-label="字幕与互动歌词"
          :model-value="showSubtitles"
          :disabled="isSwitchPending('showSubtitles')"
          :aria-busy="isSwitchPending('showSubtitles')"
          @change="value => toggleSwitch('showSubtitles', value)"
        />
      </label>

      <label class="setting-row is-toggle">
        <span class="setting-label">
          <span>自动连播下一首</span>
          <small class="setting-hint">当前视频结束后自动播放下一首</small>
        </span>
        <UiSwitch
          aria-label="自动连播下一首"
          :model-value="resolvedAutoPlayNext"
          :disabled="isSwitchPending('autoPlayNext')"
          :aria-busy="isSwitchPending('autoPlayNext')"
          @change="value => toggleSwitch('autoPlayNext', value)"
        />
      </label>

      <label class="setting-row is-toggle">
        <span class="setting-label">
          <span>后台迷你播放条</span>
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
          <span>断点续播</span>
          <small class="setting-hint">自动记录并从上次播放位置继续</small>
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
          <span>同步 B 站云端播放进度</span>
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

    </section>

    <!-- 4. 插件与存储 -->
    <section class="settings-group" aria-label="插件与存储">
      <h2 class="settings-group-title">插件与存储</h2>

      <div class="setting-row">
        <span>扩展插件</span>
        <RouterLink to="/plugins" class="row-link">
          <span>管理插件与插件数据</span>
          <ChevronRight class="link-chevron" aria-hidden="true" />
        </RouterLink>
      </div>

      <div class="setting-row">
        <span>离线缓存</span>
        <RouterLink to="/downloads" class="row-link">
          <span>管理已缓存视频与音频</span>
          <ChevronRight class="link-chevron" aria-hidden="true" />
        </RouterLink>
      </div>

      <div class="setting-row setting-row-backup">
        <span class="setting-label">
          <span>备份与迁移</span>
          <small class="setting-hint">备份或合并导入本地收藏夹与片段书签 (.miaobili.json / .miaomusic.json)</small>
        </span>
        <div class="row-control">
          <UiButton
            class="text-button backup-import-btn"
            :loading="backupBusy === 'import'"
            :disabled="!!backupBusy"
            data-testid="settings-import-backup"
            @click="emit('importBackup')"
          >
            {{ backupBusy === 'import' ? '导入中…' : '导入备份' }}
          </UiButton>
          <UiButton
            class="cache-btn backup-export-btn"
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
        <span>本地缓存</span>
        <div class="row-control">
          <UiSkeleton v-if="loading" width="4.5rem" height=".85rem" label="正在读取存储用量" />
          <span v-else-if="storageLoaded" class="value">{{ mediaStorage.sizeLabel }}</span>
          <UiButton v-else class="text-button" @click="emit('reload')">重新读取</UiButton>
          <UiButton class="cache-btn" :loading="busy" :disabled="!storageLoaded" @click="emit('clear')">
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
              <UiButton class="text-button" @click="emit('retryDiagnostics')">重试</UiButton>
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
                  class="cache-btn diag-copy-btn"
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
    </section>

    <p v-if="message" class="message" role="status">{{ message }}</p>
  </section>
</template>
<style scoped>
.settings-page { width: min(100%, 34rem); margin: clamp(1rem, 5vh, 3.5rem) auto 0; display: grid; gap: 2.25rem; }
.settings-group { display: grid; min-width: 0; }
.settings-group-title { font-size: .74rem; font-weight: 550; color: var(--muted); letter-spacing: .04em; padding-bottom: .5rem; border-bottom: 1px solid var(--line); }
.setting-row { display: flex; align-items: center; justify-content: space-between; gap: 1rem; min-height: 4.25rem; padding: .7rem 0; border-bottom: 1px solid var(--line); font-size: .88rem; }
.setting-row.is-toggle { cursor: pointer; transition: opacity var(--motion-duration) var(--motion-easing); }
.setting-row.is-toggle:active { opacity: .78; }
.row-control { display: flex; gap: .85rem; align-items: center; flex-shrink: 0; }
.setting-label { display: grid; gap: .15rem; min-width: 0; }
.setting-hint { color: var(--muted); font-size: .74rem; font-weight: 400; line-height: 1.45; }
.value, .text-button { color: var(--muted); font-size: .84rem; font-variant-numeric: tabular-nums; }
.appearance-options { display: inline-flex; align-items: center; gap: 1.15rem; flex-shrink: 0; }
.appearance-option { position: relative; min-height: 2.5rem; padding: .35rem .15rem; border: 0; border-radius: 0; background: transparent; color: var(--muted); font-size: .84rem; font-weight: 450; white-space: nowrap; transition: color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing); }
.appearance-option::after { content: ''; position: absolute; left: 0; right: 0; bottom: .25rem; height: 1.5px; background: var(--ink); transform: scaleX(0); transition: transform var(--motion-duration) var(--motion-easing); }
.appearance-option:hover:not(:disabled) { background: transparent; color: var(--ink); }
.appearance-option:active:not(:disabled) { background: var(--soft); opacity: .78; }
.appearance-option.is-active { color: var(--ink); font-weight: 600; }
.appearance-option.is-active::after { transform: scaleX(1); }
.setting-accordion-row { border-bottom: 1px solid var(--line); padding: .35rem 0; font-size: .88rem; }
.setting-accordion-row :deep(.ui-accordion-trigger) { color: var(--ink); font-size: .88rem; min-height: 3.25rem; }
.shortcut-sections { display: grid; gap: 1rem; padding-top: .35rem; }
.shortcut-section { display: grid; gap: .25rem; }
.shortcut-group-heading { margin: 0; font-size: .72rem; font-weight: 500; color: var(--muted); letter-spacing: .04em; }
.shortcut-list { display: grid; gap: .1rem; margin: 0; }
.shortcut-item { display: flex; align-items: center; justify-content: space-between; gap: 1rem; min-height: 2.35rem; padding: .3rem 0; border-top: 1px solid var(--line); font-size: .8rem; }
.shortcut-item:first-child { border-top: 0; }
.shortcut-item dt { flex-shrink: 0; }
.shortcut-item dd { margin: 0; color: var(--muted); text-align: right; }
.shortcut-key { font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace; font-size: .74rem; color: var(--ink); font-variant-numeric: tabular-nums; }
.shortcut-dialog-trigger { justify-self: start; min-height: 2.5rem; padding: .25rem 0; border: 0; background: transparent; color: var(--ink); font: inherit; font-size: .8rem; text-decoration: underline; text-underline-offset: .25rem; cursor: pointer; }
.shortcut-dialog-trigger:hover { opacity: .75; }
.shortcut-dialog-trigger:active { opacity: .6; }
.shortcut-dialog-trigger:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
.row-link { display: inline-flex; align-items: center; gap: .25rem; min-height: 2.5rem; color: var(--muted); font-size: .84rem; text-decoration: none; white-space: nowrap; }
.row-link:hover { color: var(--ink); text-decoration: underline; }
.row-link:active { opacity: .78; }
.link-chevron { width: .95rem; height: .95rem; flex-shrink: 0; }
.pref-select { flex-shrink: 0; font-size: .84rem; color: var(--ink); min-height: 2.5rem; }
.cache-btn { font-size: .8rem; min-height: 2.5rem; padding: .35rem .75rem; }
.backup-status { margin: 0; padding: .55rem 0; border-bottom: 1px solid var(--line); font-size: .78rem; color: var(--muted); line-height: 1.5; }
.backup-status.is-error { color: var(--error, #b44137); }
.diag-body { display: grid; gap: .85rem; padding: .25rem 0 .65rem; min-width: 0; }
.diag-list { display: grid; margin: 0; min-width: 0; }
.diag-item { display: flex; align-items: baseline; justify-content: space-between; gap: .5rem 1.25rem; min-height: 2.4rem; padding: .45rem 0; border-top: 1px solid var(--line); font-size: .8rem; line-height: 1.5; min-width: 0; }
.diag-item:first-child { border-top: 0; }
.diag-item dt { color: var(--muted); flex-shrink: 0; white-space: nowrap; }
.diag-item dd { margin: 0; color: var(--ink); text-align: right; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; min-width: 0; }
.diag-footer { display: grid; justify-items: start; gap: .45rem; padding-top: .25rem; }
.diag-copy-btn.is-error { color: var(--error, #b44137); }
.diag-privacy-note { margin: 0; font-size: .72rem; color: var(--muted); line-height: 1.5; }
.diag-error { display: flex; align-items: center; justify-content: space-between; gap: .75rem; font-size: .8rem; color: var(--error, #b44137); }
@media (max-width: 480px) {
  .diag-item { flex-direction: column; align-items: flex-start; gap: .2rem; }
  .diag-item dd { text-align: left; }
}
@media (max-width: 600px) {
  .settings-page { margin-top: 1rem; gap: 2rem; }
  .setting-row { min-height: 4.5rem; font-size: .86rem; }
  .setting-row-appearance, .setting-row-backup { flex-wrap: wrap; gap: .5rem 1rem; }
  .appearance-options { gap: 1rem; }
  .appearance-option, .row-link, .cache-btn, .pref-select, .shortcut-dialog-trigger { min-height: 2.75rem; }
  .text-button { min-height: 2.75rem; }
}
</style>
