<script setup lang="ts">
import { onBeforeUnmount } from 'vue'
import { useRouter } from 'vue-router'
import LoginPageView from '@/pages/login/components/LoginPageView.vue'
import { useLoginPage } from '@/pages/login/hooks/useLoginPage'
import { useServices } from '@/services/context'
const router = useRouter()
const { vm, actions } = useLoginPage(useServices(), (path) => { void router.replace(path) })
onBeforeUnmount(actions.stop)
</script>
<template><LoginPageView :status="vm.status" :qr-image-url="vm.qrImageUrl" :error-message="vm.errorMessage" @start="actions.start" @poll="actions.poll" /></template>
