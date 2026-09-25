<script setup lang="ts">
import ModelsPageView from '@/pages/models/components/ModelsPageView.vue'
import { useModelsPage } from '@/pages/models/hooks/useModelsPage'
import { useServices } from '@/services/context'
const { vm, actions } = useModelsPage(useServices())
</script>
<template><ModelsPageView :models="vm.models" :storage-label="vm.storageLabel" :inference-device-label="vm.inferenceDeviceLabel" :inference-fallback-reason="vm.inferenceFallbackReason" :error-message="vm.errorMessage" @install="actions.install" @remove="actions.remove" /></template>
