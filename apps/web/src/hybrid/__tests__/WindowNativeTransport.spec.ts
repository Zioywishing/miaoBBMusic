import { afterEach, describe, expect, it, vi } from 'vitest'
import { reactive } from 'vue'
import { WindowNativeTransport } from '@/hybrid/WindowNativeTransport'

describe('WindowNativeTransport', () => {
  afterEach(() => {
    delete window.miaoNative
  })

  it('rejects requests when no native host exists and provides a no-op unsubscribe', async () => {
    const transport = new WindowNativeTransport()

    await expect(transport.request('app.getBootstrapSnapshot', {})).rejects.toThrow('NATIVE_HOST_UNAVAILABLE')
    expect(() => transport.subscribe(() => undefined)()).not.toThrow()
  })

  it('delegates requests and subscriptions to the injected host', async () => {
    const unsubscribe = vi.fn()
    const request = vi.fn().mockResolvedValue({ clearedBytes: 7 })
    const subscribe = vi.fn().mockReturnValue(unsubscribe)
    window.miaoNative = { request, subscribe, platform: 'desktop' }
    const transport = new WindowNativeTransport()
    const listener = vi.fn()

    await expect(transport.request('cache.clear', {})).resolves.toEqual({ clearedBytes: 7 })
    const stop = transport.subscribe(listener)
    stop()

    expect(request).toHaveBeenCalledWith('cache.clear', {})
    expect(subscribe).toHaveBeenCalledWith(listener)
    expect(unsubscribe).toHaveBeenCalledOnce()
  })
  it('passes reactive control DTOs as plain values across the Electron boundary', async () => {
    const request=vi.fn(async (_method:string,payload:unknown)=>structuredClone(payload))
    window.miaoNative={request}
    const nodes=reactive([{pluginId:'org.example.gain',nodeId:'gain',parameters:{0:.8}}])
    await new WindowNativeTransport().request('nativePlayer.setNodes',{nodes})
    expect(request.mock.calls[0]?.[1]).toEqual({nodes:[{pluginId:'org.example.gain',nodeId:'gain',parameters:{0:.8}}]})
  })

})
