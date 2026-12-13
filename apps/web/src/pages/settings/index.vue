<script setup lang="ts">
import PageFrame from '@/components/app-shell/PageFrame.vue'
import { nextTick, onActivated, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import SettingsPageView from '@/pages/settings/components/SettingsPageView.vue'
import { useSettingsPage } from '@/pages/settings/hooks/useSettingsPage'
import { useServices } from '@/services/context'

defineOptions({ name: 'SettingsPage' })
const route = useRoute()
const router = useRouter()
const viewRef = ref<InstanceType<typeof SettingsPageView> | null>(null)
const { vm, actions } = useSettingsPage(useServices(), (path) => { void router.replace(path) })

function handleSectionQuery(section: unknown) {
  if (route.path !== '/settings') return
  if (section === 'diagnostics' || section === 'about') {
    actions.openDiagnostics()
    void nextTick(() => {
      viewRef.value?.scrollToDiagnostics?.()
    })
    void router.replace('/settings')
  }
}

watch(
  () => route.query.section,
  (section) => handleSectionQuery(section),
  { immediate: true },
)

onMounted(actions.load)
let firstActivation = true
onActivated(() => {
  if (firstActivation) { firstActivation = false; return }
  void actions.load()
  handleSectionQuery(route.query.section)
})
</script>
<template>
  <PageFrame :ready="vm.loaded || !!vm.message">
    <SettingsPageView
      ref="viewRef"
      :follow-system="vm.followSystem"
      :theme-mode="vm.themeMode"
      :auto-next="vm.autoNext"
      :auto-play-next="vm.autoPlayNext"
      :resume-playback="vm.resumePlayback"
      :show-home-categories="vm.showHomeCategories"
      :show-search-discovery="vm.showSearchDiscovery"
      :show-danmaku="vm.showDanmaku"
      :show-subtitles="vm.showSubtitles"
      :enable-mini-player="vm.enableMiniPlayer"
    :enable-player-gestures="vm.enablePlayerGestures"
      :show-comments="vm.showComments"
      :show-related="vm.showRelated"
      :show-comment-badges="vm.showCommentBadges"
      :show-following-nav="vm.showFollowingNav"
      :show-ranking-nav="vm.showRankingNav"
      :show-messages-nav="vm.showMessagesNav"
      :show-live-nav="vm.showLiveNav"
      :show-downloads-nav="vm.showDownloadsNav"
      :sync-cloud-history="vm.syncCloudHistory"
      :mobile-nav-position="vm.mobileNavPosition"
      :preferred-video-quality="vm.preferredVideoQuality"
      :preferred-audio-quality="vm.preferredAudioQuality"
      :restore-queue-on-launch="vm.restoreQueueOnLaunch"
      :show-video-chapters="vm.showVideoChapters"
      :diagnostics-open="vm.diagnosticsOpen"
      :diagnostics-loading="vm.diagnosticsLoading"
      :diagnostics-summary="vm.diagnosticsSummary"
      :diagnostics-error="vm.diagnosticsError"
      :diagnostics-copy-state="vm.diagnosticsCopyState"
      :pending-keys="vm.pendingKeys"
      :loading="vm.loading"
      :appearance-pending="vm.appearancePending"
      :mobile-nav-pending="vm.mobileNavPending"
      :quality-pref-pending="vm.qualityPrefPending"
      :auto-next-pending="vm.autoNextPending"
      :resume-pending="vm.resumePending"
      :logout-pending="vm.logoutPending"
      :busy="vm.busy"
      :backup-busy="vm.backupBusy"
      :backup-message="vm.backupMessage"
      :backup-error="vm.backupError"
      :storage-loaded="vm.loaded"
      :user-name="vm.userName"
      :logged-in="vm.loggedIn"
      :message="vm.message"
      :media-storage="vm.mediaStorage"
      :total-storage-label="vm.totalStorageLabel"
      @theme-mode="actions.setThemeMode"
      @mobile-nav-position="actions.setMobileNavPosition"
      @preferred-video-quality="actions.setPreferredVideoQuality"
      @preferred-audio-quality="actions.setPreferredAudioQuality"
      @feature-switch="(key, value) => actions.setFeatureSwitch(key, value)"
      @auto-next="actions.setAutoNext"
      @resume-playback="actions.setResumePlayback"
      @toggle-diagnostics="actions.toggleDiagnostics"
      @copy-diagnostics="actions.copyDiagnostics"
      @retry-diagnostics="actions.loadDiagnostics(true)"
      @reload="actions.load"
      @clear="actions.clearCache"
      @export-backup="actions.exportBackup"
      @import-backup="actions.importBackup"
      @logout="actions.logout"
      @login="actions.login"
    />
  </PageFrame>
</template>
