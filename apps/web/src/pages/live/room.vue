<script setup lang="ts">
import { onMounted, toRef } from 'vue'
import { useRouter } from 'vue-router'
import { navigateBack } from '@/app/navigation/back'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import LiveRoomView from '@/pages/live/components/LiveRoomView.vue'
import { useLiveRoomPage } from '@/pages/live/hooks/useLiveRoomPage'
import { useServices } from '@/services/context'

defineOptions({ name: 'LiveRoomPage' })

const props = defineProps<{ roomId: string }>()
const router = useRouter()
const { vm, actions } = useLiveRoomPage(
  useServices(),
  toRef(props, 'roomId'),
  (path) => { void router.push(path) },
  {
    replaceNavigate: (path) => { void router.replace(path) },
  },
)

onMounted(() => { void actions.load() })
</script>

<template>
  <PageFrame wide watch-page :immersive="vm.fullscreen" :ready="vm.status !== 'loading'">
    <LiveRoomView
      :model="vm"
      :attach-video="actions.attachVideo"
      @back="navigateBack(router)"
      @retry="actions.load"
      @toggle-pause="actions.togglePause"
      @reload-stream="actions.reloadStream"
      @switch-line="actions.switchLine"
      @select-quality="actions.selectQuality"
      @set-volume="actions.setVolume"
      @toggle-mute="actions.toggleMute"
      @toggle-danmaku="actions.toggleDanmaku"
      @toggle-fullscreen="actions.toggleFullscreen"
      @update-chat-draft="actions.setChatDraft"
      @send-chat="actions.sendChat"
      @toggle-follow="actions.toggleFollow"
      @open-anchor-space="actions.openAnchorSpace"
      @open-followed-drawer="actions.openFollowedDrawer"
      @close-followed-drawer="actions.closeFollowedDrawer"
      @refresh-followed-drawer="actions.refreshFollowedDrawer"
      @load-more-followed-rooms="actions.loadMoreFollowedRooms"
      @switch-followed-room="actions.switchFollowedRoom"
      @go-login="actions.goLogin"
    />
  </PageFrame>
</template>
