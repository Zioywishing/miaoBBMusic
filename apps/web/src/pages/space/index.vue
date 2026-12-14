<script setup lang="ts">
import { onMounted, toRef, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { navigateBack } from '@/app/navigation/back'
import PageFrame from '@/components/app-shell/PageFrame.vue'
import FollowGroupDialog from '@/pages/space/components/FollowGroupDialog.vue'
import SpacePageView from '@/pages/space/components/SpacePageView.vue'
import SpaceRelationsDrawer from '@/pages/space/components/SpaceRelationsDrawer.vue'
import { parseSpaceTab, useSpacePage } from '@/pages/space/hooks/useSpacePage'
import { useSpaceRelations } from '@/pages/space/hooks/useSpaceRelations'
import { useServices } from '@/services/context'

defineOptions({ name: 'SpacePage' })

const props = defineProps<{ mid: string }>()
const route = useRoute()
const router = useRouter()
const services = useServices()
const midRef = toRef(props, 'mid')
const { vm, actions } = useSpacePage(services, midRef, (to) => { void router.push(to) })
const relations = useSpaceRelations({
  services,
  mid: () => vm.value.profile?.mid || midRef.value,
  ownerName: () => vm.value.profile?.name || '',
  followingCountLabel: () => vm.value.profile?.followingCountLabel || '',
  fansCountLabel: () => vm.value.profile?.fansLabel || '',
  onSelfFollowingDelta: (delta) => actions.adjustFollowingCount(delta),
  onGroupFeedback: (msg) => actions.setFollowMessage(msg),
})

function handleOpenProfileFollowGroup() {
  const profile = vm.value.profile
  if (!profile || vm.value.isSelf || !profile.following) return
  void relations.actions.openAssignDialog({ mid: profile.mid, name: profile.name })
}

function applyRouteTab(raw: unknown) {
  const parsed = parseSpaceTab(raw)
  if (parsed) {
    actions.setTab(parsed)
  }
}

watch(
  () => route.query.tab,
  (tab) => {
    applyRouteTab(tab)
  },
)

watch(midRef, () => {
  applyRouteTab(route.query.tab)
})

onMounted(() => {
  applyRouteTab(route.query.tab)
  void actions.load()
})
</script>
<template>
  <PageFrame wide :ready="vm.profileStatus !== 'loading'">
    <SpacePageView
      :model="vm"
      :load-more-trigger="actions.setLoadMoreTrigger"
      :refresh-dynamics-handler="actions.refreshDynamics"
      @back="navigateBack(router)"
      @tab-change="actions.setTab"
      @retry-profile="actions.retryProfile"
      @retry-videos="actions.retryVideos"
      @toggle-follow="actions.toggleFollow"
      @open-follow-group="handleOpenProfileFollowGroup"
      @open-relations="relations.actions.open"
      @unblock-up="actions.unblockUp"
      @order-change="actions.setOrder"
      @keyword-change="actions.setKeyword"
      @search-videos="actions.searchVideos"
      @clear-keyword="actions.clearKeyword"
      @load-more="actions.loadMore"
      @open-video="actions.openVideo"
      @open-dynamic-video="actions.openDynamicVideo"
      @open-dynamic-comments="actions.openDynamicComments"
      @open-user="actions.openUser"
      @retry-collections="actions.retryCollections"
      @load-more-collections="actions.loadMoreCollections"
      @open-collection="actions.openCollection"
      @close-collection="actions.closeCollection"
      @retry-collection-archives="actions.retryCollectionArchives"
      @load-more-collection-archives="actions.loadMoreCollectionArchives"
      @play-all-collection="actions.playAllCollection"
      @enqueue-collection="actions.enqueueCollection"
      @retry-favorites="actions.retryFavorites"
      @load-more-favorites="actions.loadMoreFavorites"
      @open-favorite="actions.openFavorite"
      @close-favorite="actions.closeFavorite"
      @retry-favorite-resources="actions.retryFavoriteResources"
      @load-more-favorite-resources="actions.loadMoreFavoriteResources"
      @play-all-favorite="actions.playAllFavorite"
      @enqueue-favorite="actions.enqueueFavorite"
      @toggle-favorite-subscribe="actions.toggleFavoriteSubscribe"
      @refresh-dynamics="actions.refreshDynamics"
      @retry-dynamics="actions.retryDynamics"
      @load-more-dynamics="actions.loadMoreDynamics"
      @like-dynamic="actions.toggleDynamicLike"
      @retry-coins="actions.retryCoins"
      @retry-likes="actions.retryLikes"
      @go-login="actions.goLogin"
    />

    <SpaceRelationsDrawer
      :model="relations.vm.value"
      @close="relations.actions.close"
      @tab-change="relations.actions.selectTab"
      @select-tag="relations.actions.selectTag"
      @open-manage-groups="relations.actions.openManageDialog"
      @open-assign-group="relations.actions.openAssignDialog"
      @search-input="relations.actions.setSearchKeyword"
      @submit-search="relations.actions.submitSearch"
      @clear-search="relations.actions.clearSearch"
      @load-more="relations.actions.loadMore"
      @retry="relations.actions.retry"
      @toggle-follow="relations.actions.toggleUserFollow"
      @open-user="actions.openUser"
      @go-login="actions.goLogin"
    />

    <FollowGroupDialog
      :dialog="relations.groupDialog.value"
      :tags="relations.vm.value.tags ?? []"
      :create-handler="relations.actions.createTagInline"
      :rename-handler="relations.actions.renameCustomTag"
      @close="relations.actions.closeFollowGroupDialog"
      @toggle-tag="relations.actions.toggleDialogTag"
      @save="relations.actions.saveAssignedTags"
      @request-delete="relations.actions.openDeleteTagConfirm"
      @cancel-delete="relations.actions.closeDeleteTagConfirm"
      @confirm-delete="relations.actions.confirmDeleteTag"
    />
  </PageFrame>
</template>
