import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import LoginPageView from '@/pages/login/components/LoginPageView.vue'

describe('terminal page states', () => {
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
