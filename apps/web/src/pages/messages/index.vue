<script setup lang="ts">
import { onActivated, onDeactivated, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import MessagesPageView from '@/pages/messages/components/MessagesPageView.vue'
import { useMessagesPage } from '@/pages/messages/hooks/useMessagesPage'
import { useServices } from '@/services/context'
import { useAuthStore } from '@/stores/auth'

defineOptions({ name: 'MessagesPage' })

const route = useRoute()
const router = useRouter()
const authStore = useAuthStore()
const { vm, actions } = useMessagesPage(useServices(), (to) => { void router.push(to) })

onMounted(() => { void actions.onEnter() })

let firstActivation = true
onActivated(() => {
  if (firstActivation) { firstActivation = false; return }
  void actions.onEnter()
})

onDeactivated(() => {
  actions.deactivate()
})

watch(
  () => route.fullPath,
  () => {
    actions.closeDynamicDrawer()
    actions.cancelQuickReply()
  },
)

watch(() => authStore.status, () => {
  void actions.onEnter()
})
</script>

<template>
  <PageFrame :ready="vm.status !== 'loading' || vm.items.length > 0 || !vm.loggedIn">
    <MessagesPageView
      :model="vm"
      :refresh-handler="actions.refresh"
      :load-more-handler="actions.loadMore"
      @select-tab="actions.selectTab"
      @refresh="actions.refresh"
      @load-more="actions.loadMore"
      @retry="actions.retry"
      @open-message="actions.openMessage"
      @open-actor="actions.openActor"
      @go-login="actions.goLogin"
      @close-dynamic-drawer="actions.closeDynamicDrawer"
      @dismiss-notice="actions.dismissFeedbackNotice"
      @toggle-like="actions.toggleQuickLike"
      @toggle-quick-reply="actions.toggleQuickReply"
      @update-reply-draft="actions.updateReplyDraft"
      @submit-quick-reply="actions.submitQuickReply"
      @cancel-quick-reply="actions.cancelQuickReply"
    />
  </PageFrame>
</template>
