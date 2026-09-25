<script setup lang="ts">
import { useRouter } from 'vue-router'
import SettingsPageView from '@/pages/settings/components/SettingsPageView.vue'
import { useSettingsPage } from '@/pages/settings/hooks/useSettingsPage'
import { useServices } from '@/services/context'

const router = useRouter()
const { vm, actions } = useSettingsPage(useServices(), (path) => { void router.replace(path) })
</script>
<template><SettingsPageView :user-name="vm.userName" :logged-in="vm.loggedIn" :message="vm.message" :media-storage="vm.mediaStorage" :model-storage="vm.modelStorage" :total-storage-label="vm.totalStorageLabel" @clear="actions.clearCache" @logout="actions.logout" @login="actions.login" /></template>
