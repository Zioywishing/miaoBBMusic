<script setup lang="ts">
import PageFrame from '@/components/app-shell/PageFrame.vue'
import { onBeforeUnmount, onMounted } from 'vue'
import { useRouter } from 'vue-router'
import LoginPageView from '@/pages/login/components/LoginPageView.vue'
import { useLoginPage } from '@/pages/login/hooks/useLoginPage'
import { useServices } from '@/services/context'
const router = useRouter()
const { vm, actions } = useLoginPage(useServices(), (path) => { void router.replace(path) })
onMounted(() => { if (vm.value.status !== 'authenticated') void actions.start() })
onBeforeUnmount(actions.stop)
</script>
<template><PageFrame :ready="!!vm.qrImageUrl || !!vm.errorMessage || vm.status === 'authenticated'"><LoginPageView :status="vm.status" :requesting="vm.requesting" :refreshing="vm.refreshing" :qr-image-url="vm.qrImageUrl" :error-message="vm.errorMessage" @start="actions.start" @poll="actions.poll" /></PageFrame></template>
