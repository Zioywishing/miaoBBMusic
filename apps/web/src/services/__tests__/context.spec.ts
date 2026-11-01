import { mockWebPipeline } from '@test/mockWebPipeline'
import { defineComponent, h } from 'vue'
import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { NativeServices } from '@/services/NativeServices'
import { SERVICES_KEY, useServices } from '@/services/context'

describe('service context', () => {
  it('returns the provided service instance', () => {
    const services = new NativeServices(new MockNativeTransport(), mockWebPipeline)
    const component = defineComponent({
      setup() {
        expect(useServices()).toBe(services)
        return () => h('div')
      },
    })

    mount(component, { global: { provide: { [SERVICES_KEY as symbol]: services } } })
  })

  it('fails fast when the application forgot to provide services', () => {
    const component = defineComponent({
      setup() {
        useServices()
        return () => h('div')
      },
    })

    expect(() => mount(component)).toThrow('SERVICES_NOT_PROVIDED')
  })
})
