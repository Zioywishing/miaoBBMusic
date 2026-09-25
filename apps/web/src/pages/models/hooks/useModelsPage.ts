import { computed, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useModelStore } from '@/stores/models'
import { useStorageStore } from '@/stores/storage'
import { useTaskStore } from '@/stores/tasks'

export function useModelsPage(services: NativeServices) {
  const store = useModelStore()
  const storageStore = useStorageStore()
  const taskStore = useTaskStore()
  const errorMessage = ref('')
  const actions = {
    async install(modelId: string) {
      try {
        errorMessage.value = ''
        store.markInstalling(modelId)
        const result = await services.models.install(modelId)
        await watchTask(result.taskId)
        return result
      } catch (error) {
        const code = error instanceof Error ? error.message : ''
        errorMessage.value = ({
          MODEL_NETWORK_TIMEOUT: '连接或读取模型服务器超时，请检查网络后重试。',
          MODEL_CONNECTION_FAILED: '无法连接模型服务器，请检查网络连接后重试。',
          MODEL_NETWORK_READ_FAILED: '模型下载连接中断，请稍后重试。',
          MODEL_SERVER_ERROR: '模型服务器暂时无法提供文件，请稍后重试。',
          MODEL_INTEGRITY_FAILED: '下载文件未通过完整性校验，请重新下载。',
          MODEL_INITIALIZATION_FAILED: '模型初始化失败，请尝试其他模型。',
          MODEL_STORAGE_FAILED: '模型无法写入本机，请检查剩余空间。',
        } as Record<string, string>)[code] ?? '模型下载失败，请检查网络和本机剩余空间后重试。'
      }
    },
    async remove(modelId: string) {
      try {
        errorMessage.value = ''
        const result = await services.models.remove(modelId)
        store.replace((await services.app.getBootstrapSnapshot()).models)
        return result
      } catch {
        errorMessage.value = '模型删除失败，请稍后重试。'
      }
    },
  }

  async function watchTask(taskId: string) {
    for (;;) {
      const snapshot = await services.app.getBootstrapSnapshot()
      store.replace(snapshot.models)
      store.replaceRuntime(snapshot.inferenceRuntime)
      taskStore.replace(snapshot.tasks)
      storageStore.replace(snapshot.storage)
      const task = snapshot.tasks.find((candidate) => candidate.taskId === taskId)
      if (!task || task.status === 'completed') return
      if (task.status === 'failed') throw new Error(task.errorCode ?? 'MODEL_DOWNLOAD_FAILED')
      if (task.status === 'cancelled') return
      await delay(200)
    }
  }
  return { vm: computed(() => ({
    models: store.models.map((model) => ({
      modelId: model.modelId,
      label: model.label,
      version: model.version,
      sizeLabel: `${Math.round(model.sizeBytes / 1_000_000)} MB`,
      status: model.status,
      progress: model.progress,
      progressLabel: `${model.progress.toFixed(0)}%`,
      progressStyle: `${model.progress}%`,
      active: model.active,
      description: modelDescription(model.modelId),
      sourceLabel: model.modelId === 'uvr-main' ? '本机配置模型 · Native 校验' : 'Hugging Face / HF-Mirror · MIT · SHA-256 校验',
      recommended: model.modelId === 'uvr-karaoke-v2',
    })),
    storageLabel: formatSize(storageStore.usage.modelBytes),
    inferenceDeviceLabel: `${store.inferenceRuntime.deviceKind === 'gpu' ? 'GPU' : 'CPU'} · ${store.inferenceRuntime.provider}`,
    inferenceFallbackReason: store.inferenceRuntime.fallbackReason ? '当前模型无法使用硬件加速，已切换至 CPU。' : '',
    errorMessage: errorMessage.value,
  })), actions }
}

function delay(milliseconds: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, milliseconds))
}

function modelDescription(modelId: string): string {
  if (modelId === 'uvr-main') return '由当前设备配置的本地模型，推理和文件管理全部在 Native 侧完成。'
  if (modelId === 'uvr-karaoke-fast') return '体积最小、处理更快，适合移动设备和快速试听。'
  if (modelId === 'uvr-inst-hq3') return '更大的高质量伴奏模型，细节保留更完整。'
  return 'KTV 场景的平衡选择，在人声抑制和伴奏完整度之间取中。'
}

function formatSize(sizeBytes: number): string {
  return sizeBytes ? `${Math.round(sizeBytes / 1_000_000)} MB` : '0 MB'
}
