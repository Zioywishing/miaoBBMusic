import { computed, getCurrentInstance, onBeforeUnmount, ref } from 'vue'
import { openTextFile, saveTextFile } from '@/hybrid/FileTransfer'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useStorageStore } from '@/stores/storage'
import { useSubtitlesStore } from '@/stores/subtitles'
import { AppError, type DiagnosticsSummary, type FeatureSwitchKey, type MobileNavPosition, type PreferredAudioQuality, type PreferredVideoQuality, type ThemeMode } from '@/types/app'
import { copyTextToClipboard } from '@/utils/clipboard'
import { formatDiagnosticSummary } from '@/utils/diagnostics'

export function useSettingsPage(services: NativeServices, navigate: (path: string) => void = () => undefined) {
  const settingsStore = useSettingsStore()
  const queueStore = useQueueStore()
  const subtitlesStore = useSubtitlesStore()
  const busy = ref(false)
  const authStore = useAuthStore()
  const blocklistStore = useBlocklistStore()
  const storageStore = useStorageStore()
  const message = ref('')
  const loaded = ref(false)
  const loading = ref(false)
  const appearancePending = ref(false)
  const mobileNavPending = ref(false)
  const qualityPrefPending = ref(false)
  const autoNextPending = ref(false)
  const resumePending = ref(false)
  const logoutPending = ref(false)
  const pendingKeys = ref<Record<string, boolean>>({})
  const backupBusy = ref<'export' | 'import' | ''>('')
  const backupMessage = ref('')
  const backupError = ref(false)
  const diagnosticsOpen = ref(false)
  const diagnosticsLoading = ref(false)
  const diagnosticsSummary = ref<DiagnosticsSummary | null>(null)
  const diagnosticsError = ref('')
  const diagnosticsCopyState = ref<'idle' | 'copied' | 'error'>('idle')
  let copyTimer: ReturnType<typeof setTimeout> | undefined

  function clearCopyTimer() {
    if (copyTimer !== undefined) {
      clearTimeout(copyTimer)
      copyTimer = undefined
    }
  }

  if (getCurrentInstance()) {
    onBeforeUnmount(clearCopyTimer)
  }

  function setPending(key: string, value: boolean) {
    if (value) {
      pendingKeys.value = { ...pendingKeys.value, [key]: true }
    } else {
      const next = { ...pendingKeys.value }
      delete next[key]
      pendingKeys.value = next
    }
  }

  async function setThemeMode(themeMode: ThemeMode) {
    if (appearancePending.value) return
    const previous = { ...settingsStore.settings }
    appearancePending.value = true
    message.value = ''
    settingsStore.patch({ themeMode, followSystem: themeMode === 'system' })
    try {
      settingsStore.replace(await services.settings.update({ themeMode }))
    } catch {
      settingsStore.replace(previous)
      message.value = '外观设置保存失败，请重试。'
    } finally {
      appearancePending.value = false
    }
  }

  async function setMobileNavPosition(mobileNavPosition: MobileNavPosition) {
    if (mobileNavPending.value) return
    const previous = { ...settingsStore.settings }
    mobileNavPending.value = true
    message.value = ''
    settingsStore.patch({ mobileNavPosition })
    try {
      settingsStore.replace(await services.settings.update({ mobileNavPosition }))
    } catch {
      settingsStore.replace(previous)
      message.value = '导航位置设置保存失败，请重试。'
    } finally {
      mobileNavPending.value = false
    }
  }

  async function setPreferredVideoQuality(preferredVideoQuality: PreferredVideoQuality) {
    if (qualityPrefPending.value) return
    const previous = { ...settingsStore.settings }
    qualityPrefPending.value = true
    message.value = ''
    settingsStore.patch({ preferredVideoQuality })
    try {
      settingsStore.replace(await services.settings.update({ preferredVideoQuality }))
    } catch {
      settingsStore.replace(previous)
      message.value = '默认画质设置保存失败，请重试。'
    } finally {
      qualityPrefPending.value = false
    }
  }

  async function setPreferredAudioQuality(preferredAudioQuality: PreferredAudioQuality) {
    if (qualityPrefPending.value) return
    const previous = { ...settingsStore.settings }
    qualityPrefPending.value = true
    message.value = ''
    settingsStore.patch({ preferredAudioQuality })
    try {
      settingsStore.replace(await services.settings.update({ preferredAudioQuality }))
    } catch {
      settingsStore.replace(previous)
      message.value = '默认音质设置保存失败，请重试。'
    } finally {
      qualityPrefPending.value = false
    }
  }

  async function setFeatureSwitch(key: FeatureSwitchKey, value: boolean) {
    if (pendingKeys.value[key]) return
    const previous = { ...settingsStore.settings }
    setPending(key, true)
    if (key === 'autoPlayNext') autoNextPending.value = true
    message.value = ''

    settingsStore.setSwitch(key, value)
    if (key === 'autoPlayNext') queueStore.setAutoNext(value)
    if (key === 'showSubtitles') subtitlesStore.setPreference(value, settingsStore.settings.subtitlePreferredLan)

    try {
      const updated = await services.settings.update({ [key]: value })
      settingsStore.replace(updated)
      queueStore.setAutoNext(updated.autoPlayNext)
      subtitlesStore.setPreference(updated.showSubtitles, updated.subtitlePreferredLan)
    } catch {
      settingsStore.replace(previous)
      queueStore.setAutoNext(previous.autoPlayNext)
      subtitlesStore.setPreference(previous.showSubtitles, previous.subtitlePreferredLan)
      message.value = '设置保存失败，请重试。'
    } finally {
      setPending(key, false)
      if (key === 'autoPlayNext') autoNextPending.value = false
    }
  }

  const actions = {
    async load() {
      if (loading.value) return
      loading.value = true
      try { storageStore.replace(await services.storage.usage()); loaded.value = true }
      catch { message.value = '无法读取存储信息，请重试。' }
      finally { loading.value = false }
    },
    setThemeMode,
    setMobileNavPosition,
    setPreferredVideoQuality,
    setPreferredAudioQuality,
    setAppearance(value: boolean | ThemeMode) {
      const themeMode: ThemeMode = typeof value === 'boolean' ? (value ? 'system' : 'light') : value
      return setThemeMode(themeMode)
    },
    setFeatureSwitch,
    async setAutoNext(autoNext: boolean) {
      if (autoNextPending.value || pendingKeys.value.autoPlayNext) return
      const previous = { ...settingsStore.settings }
      autoNextPending.value = true
      setPending('autoPlayNext', true)
      message.value = ''
      settingsStore.patch({ autoNext, autoPlayNext: autoNext })
      queueStore.setAutoNext(autoNext)
      try {
        const updated = await services.settings.update({ autoNext, autoPlayNext: autoNext })
        settingsStore.replace(updated)
        queueStore.setAutoNext(updated.autoPlayNext)
      } catch {
        settingsStore.replace(previous)
        queueStore.setAutoNext(previous.autoPlayNext)
        message.value = '播放设置保存失败，请重试。'
      } finally {
        autoNextPending.value = false
        setPending('autoPlayNext', false)
      }
    },
    async setResumePlayback(resumePlayback: boolean) {
      if (resumePending.value) return
      const previous = { ...settingsStore.settings }
      resumePending.value = true
      message.value = ''
      settingsStore.patch({ resumePlayback })
      try {
        settingsStore.replace(await services.settings.update({ resumePlayback }))
      } catch {
        settingsStore.replace(previous)
        message.value = '播放设置保存失败，请重试。'
      } finally {
        resumePending.value = false
      }
    },
    async clearCache() {
      if (busy.value) return 0
      busy.value = true
      try {
        const result = await services.cache.clear()
        storageStore.replace(await services.storage.usage())
      if (!blocklistStore.loaded && typeof services.blocklist?.get === 'function') {
        void services.blocklist.get().then((data) => blocklistStore.hydrate(data)).catch(() => undefined)
      }
        loaded.value = true
        message.value = `已清理 ${Math.round(result.clearedBytes / 1_000_000)} MB 缓存`
        return result.clearedBytes
      } catch { message.value = '缓存清理失败，请重试。'; return 0 }
      finally { busy.value = false }
    },
    async logout() {
      if (logoutPending.value) return
      logoutPending.value = true
      try { await services.auth.logout(); navigate('/login') }
      catch { message.value = '退出登录失败，请重试。' }
      finally { logoutPending.value = false }
    },
    async exportBackup() {
      if (backupBusy.value) return
      backupBusy.value = 'export'
      backupMessage.value = ''
      backupError.value = false
      try {
        const result = await services.library.exportJson()
        const saved = await saveTextFile(services, {
          suggestedName: result.filename,
          content: result.content,
          mimeType: result.mimeType,
          filters: [{ name: 'MiaoBili 备份', extensions: ['json'] }],
        })
        if (saved.saved) {
          backupMessage.value = `已导出备份（${result.stats.folders} 个收藏夹、${result.stats.videos} 个视频、${result.stats.bookmarks} 条书签）`
        }
      } catch (error) {
        backupError.value = true
        backupMessage.value = error instanceof AppError && error.message !== error.code
          ? error.message
          : '导出备份失败，请重试。'
      } finally {
        backupBusy.value = ''
      }
    },
    async importBackup() {
      if (backupBusy.value) return
      backupBusy.value = 'import'
      backupMessage.value = ''
      backupError.value = false
      try {
        const file = await openTextFile(services, {
          accept: '.json,.miaobili.json,.miaomusic.json,application/json',
          filters: [{ name: 'MiaoBili 备份', extensions: ['json'] }],
        })
        if (file.canceled || file.content === undefined) return
        const result = await services.library.importJson({ content: file.content, mode: 'merge' })
        const dupPart = result.skippedDuplicates > 0 ? `（跳过 ${result.skippedDuplicates} 条重复）` : ''
        backupMessage.value = `已导入 ${result.importedFolders} 个收藏夹、${result.importedVideos} 个视频、${result.importedBookmarks} 条片段书签${dupPart}`
      } catch (error) {
        backupError.value = true
        if (error instanceof AppError && error.code === 'INVALID_BACKUP_FORMAT') {
          backupMessage.value = '备份文件格式无效，请选择 MiaoBili 导出的 JSON 文件。'
        } else if (error instanceof AppError && error.code === 'BACKUP_TOO_LARGE') {
          backupMessage.value = '备份文件超过 5 MB 上限，无法导入。'
        } else {
          backupMessage.value = '导入备份失败，请重试。'
        }
      } finally {
        backupBusy.value = ''
      }
    },
    login() {
      navigate('/login')
    },
    async loadDiagnostics(force = false) {
      if (diagnosticsLoading.value) return
      if (!force && diagnosticsSummary.value) return
      diagnosticsLoading.value = true
      diagnosticsError.value = ''
      try {
        diagnosticsSummary.value = await services.diagnostics.summary()
      } catch {
        diagnosticsError.value = '暂时无法读取诊断信息，请重试。'
      } finally {
        diagnosticsLoading.value = false
      }
    },
    toggleDiagnostics(open: boolean) {
      diagnosticsOpen.value = open
      if (open && !diagnosticsSummary.value) {
        void actions.loadDiagnostics()
      }
    },
    openDiagnostics() {
      diagnosticsOpen.value = true
      void actions.loadDiagnostics()
    },
    async copyDiagnostics() {
      if (!diagnosticsSummary.value) {
        await actions.loadDiagnostics()
      }
      if (!diagnosticsSummary.value) return
      clearCopyTimer()
      const viewport = typeof window !== 'undefined' ? `${window.innerWidth}×${window.innerHeight}` : undefined
      const payload = formatDiagnosticSummary(diagnosticsSummary.value, {
        theme: settingsStore.settings.themeMode,
        viewport,
      })
      const ok = await copyTextToClipboard(payload)
      diagnosticsCopyState.value = ok ? 'copied' : 'error'
      copyTimer = setTimeout(() => {
        diagnosticsCopyState.value = 'idle'
        copyTimer = undefined
      }, 1_800)
    },
  }

  return {
    vm: computed(() => {
      const usage = storageStore.usage
      const mediaBytes = usage.mediaCacheBytes
      const s = settingsStore.settings
      return {
        userName: authStore.user?.displayName ?? '未登录',
        loggedIn: authStore.status === 'authenticated',
        message: message.value,
        mediaStorage: {
          label: '播放缓存',
          sizeLabel: formatSize(mediaBytes),
          widthStyle: ratio(mediaBytes, usage.totalBytes),
        },
        totalStorageLabel: loaded.value ? formatSize(usage.totalBytes) : '未读取',
        loaded: loaded.value,
        loading: loading.value,
        appearancePending: appearancePending.value,
        mobileNavPending: mobileNavPending.value,
        qualityPrefPending: qualityPrefPending.value,
        autoNextPending: autoNextPending.value,
        resumePending: resumePending.value,
        logoutPending: logoutPending.value,
        pendingKeys: pendingKeys.value,
        followSystem: s.followSystem,
        themeMode: s.themeMode,
        autoNext: s.autoPlayNext,
        autoPlayNext: s.autoPlayNext,
        resumePlayback: s.resumePlayback,
        showHomeCategories: s.showHomeCategories,
        showSearchDiscovery: s.showSearchDiscovery,
        showDanmaku: s.showDanmaku,
        showSubtitles: s.showSubtitles,
        enableMiniPlayer: s.enableMiniPlayer,
        showComments: s.showComments,
        showRelated: s.showRelated,
        showCommentBadges: s.showCommentBadges,
        showResumePrompt: s.showResumePrompt,
        showFollowingNav: s.showFollowingNav,
        showRankingNav: s.showRankingNav,
        showMessagesNav: s.showMessagesNav,
        showLiveNav: s.showLiveNav,
        showDownloadsNav: s.showDownloadsNav,
        syncCloudHistory: s.syncCloudHistory,
        enablePlayerGestures: s.enablePlayerGestures ?? true,
        mobileNavPosition: s.mobileNavPosition,
        preferredVideoQuality: s.preferredVideoQuality,
        preferredAudioQuality: s.preferredAudioQuality,
        restoreQueueOnLaunch: s.restoreQueueOnLaunch,
        showVideoChapters: s.showVideoChapters,
        diagnosticsOpen: diagnosticsOpen.value,
        diagnosticsLoading: diagnosticsLoading.value,
        diagnosticsSummary: diagnosticsSummary.value,
        diagnosticsError: diagnosticsError.value,
        diagnosticsCopyState: diagnosticsCopyState.value,
        busy: busy.value,
        backupBusy: backupBusy.value,
        backupMessage: backupMessage.value,
        backupError: backupError.value,
      }
    }),
    actions,
  }
}

function formatSize(bytes: number): string {
  if (bytes < 1_000_000) return `${Math.round(bytes / 1_000)} KB`
  if (bytes < 1_000_000_000) return `${(bytes / 1_000_000).toFixed(1)} MB`
  return `${(bytes / 1_000_000_000).toFixed(2)} GB`
}

function ratio(value: number, total: number): string {
  return `${total ? Math.max(2, value / total * 100) : 0}%`
}
