import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import LoginPageView from '@/pages/login/components/LoginPageView.vue'
import ModelsPageView from '@/pages/models/components/ModelsPageView.vue'
import type { ModelItemView } from '@/pages/models/types'

function model(status: ModelItemView['status']): ModelItemView {
  return {
    modelId: `model-${status}`,
    label: `Model ${status}`,
    version: 'pinned',
    sizeLabel: '30 MB',
    status,
    progress: status === 'verifying' ? 95 : 0,
    progressLabel: status === 'verifying' ? '95%' : '0%',
    progressStyle: status === 'verifying' ? '95%' : '0%',
    active: false,
    description: 'Native model state',
    sourceLabel: 'Hugging Face · MIT · 校验下载',
    recommended: false,
  }
}

describe('terminal page states', () => {
  it('renders model verification and integrity failure with a retry action', async () => {
    const wrapper = mount(ModelsPageView, {
      props: {
        models: [model('verifying'), model('failed')],
        storageLabel: '30 MB',
        inferenceDeviceLabel: 'GPU · WebGPU (Vulkan)',
        inferenceFallbackReason: '',
        errorMessage: '',
      },
    })

    expect(wrapper.text()).toContain('正在校验模型与许可')
    expect(wrapper.text()).toContain('模型安装未完成')
    expect(wrapper.text()).toContain('GPU · WebGPU (Vulkan)')
    await wrapper.get('[aria-label="重试 Model failed"]').trigger('click')
    expect(wrapper.emitted('install')).toEqual([['model-failed']])
  })

  it('renders an expired QR without retaining the old image', async () => {
    const wrapper = mount(LoginPageView, {
      props: {
        status: 'expired',
        qrImageUrl: '',
        errorMessage: '登录二维码已过期，请重新获取。',
      },
    })

    expect(wrapper.find('.qr img').exists()).toBe(false)
    expect(wrapper.text()).toContain('登录二维码已过期')
    await wrapper.get('button').trigger('click')
    expect(wrapper.emitted('start')).toHaveLength(1)
  })
})
