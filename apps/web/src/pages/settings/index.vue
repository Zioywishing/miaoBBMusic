<script setup lang="ts">
import PageFrame from '@/components/app-shell/PageFrame.vue'
import { onActivated, onMounted } from 'vue'
import { useRouter } from 'vue-router'
import SettingsPageView from '@/pages/settings/components/SettingsPageView.vue'
import { useSettingsPage } from '@/pages/settings/hooks/useSettingsPage'
import { useServices } from '@/services/context'

defineOptions({ name: 'SettingsPage' })
const router = useRouter()
const { vm, actions } = useSettingsPage(useServices(), (path) => { void router.replace(path) })
onMounted(actions.load)
let firstActivation = true
onActivated(() => {
  if (firstActivation) { firstActivation = false; return }
  void actions.load()
})
</script>
<template>
  <PageFrame :ready="vm.loaded || !!vm.message">
    <SettingsPageView
      :follow-system="vm.followSystem"
      :theme-mode="vm.themeMode"
      :auto-next="vm.autoNext"
      :resume-playback="vm.resumePlayback"
      :loading="vm.loading"
      :appearance-pending="vm.appearancePending"
      :auto-next-pending="vm.autoNextPending"
      :resume-pending="vm.resumePending"
      :logout-pending="vm.logoutPending"
      :busy="vm.busy"
      :storage-loaded="vm.loaded"
      :user-name="vm.userName"
      :logged-in="vm.loggedIn"
      :message="vm.message"
      :media-storage="vm.mediaStorage"
      :total-storage-label="vm.totalStorageLabel"
      @theme-mode="actions.setThemeMode"
      @auto-next="actions.setAutoNext"
      @resume-playback="actions.setResumePlayback"
      @reload="actions.load"
      @clear="actions.clearCache"
      @logout="actions.logout"
      @login="actions.login"
    />
  </PageFrame>
</template>
