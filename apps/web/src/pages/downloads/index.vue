<script setup lang="ts">
import { onMounted } from 'vue'
import { useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import DownloadsPageView from '@/pages/downloads/components/DownloadsPageView.vue'
import { useDownloadsPage } from '@/pages/downloads/hooks/useDownloadsPage'
import { useServices } from '@/services/context'

defineOptions({ name: 'DownloadsPage' })

const router = useRouter()
const { vm, actions } = useDownloadsPage(useServices(), (to) => { void router.push(to) })

onMounted(() => { void actions.start() })
</script>

<template>
  <PageFrame :ready="!vm.loading">
    <DownloadsPageView
      :model="vm"
      @select-tab="actions.selectTab"
      @refresh="actions.refresh"
      @pause="actions.pause"
      @resume="actions.resume"
      @cancel="actions.cancel"
      @remove="actions.remove"
      @clear-all="actions.clearAll"
      @set-quota="actions.setQuota"
      @play-offline="actions.playOffline"
      @play-all-completed="actions.playAllCompleted"
    />
  </PageFrame>
</template>
