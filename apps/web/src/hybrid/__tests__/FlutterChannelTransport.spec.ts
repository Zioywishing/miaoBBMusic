import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { FlutterChannelTransport } from '@/hybrid/FlutterChannelTransport'

describe('FlutterChannelTransport', () => {
  beforeEach(() => {
    window.__miaoNativeReady = true
  })

  afterEach(() => {
    vi.useRealTimers()
    delete window.MiaoNative
    delete window.__miaoNativeReady
    delete window.__miaoNativeResolve
  })

  it('reposts a lost mutating request with the same request id', async () => {
    vi.useFakeTimers()
    const posted: string[] = []
    window.MiaoNative = { postMessage: (message) => { posted.push(message) } }
    const transport = new FlutterChannelTransport()

    const pending = transport.request('favorite.createFolder', { parentId: 'root', name: '练唱' })
    await vi.advanceTimersByTimeAsync(2_500)

    expect(posted).toHaveLength(2)
    expect(JSON.parse(posted[1]!).requestId).toBe(JSON.parse(posted[0]!).requestId)
    window.__miaoNativeResolve?.(JSON.parse(posted[0]!).requestId, { resultJson: '{}' })
    await expect(pending).resolves.toEqual({})
  })

  it('waits for the Flutter page-finished readiness event before posting', async () => {
    let posted = ''
    window.__miaoNativeReady = false
    window.MiaoNative = { postMessage: (message) => { posted = message } }
    const transport = new FlutterChannelTransport()

    const pending = transport.request('cache.clear', {})
    expect(posted).toBe('')
    window.__miaoNativeReady = true
    window.dispatchEvent(new Event('miao-native-ready'))
    await Promise.resolve()
    const request = JSON.parse(posted) as { requestId: string }
    window.__miaoNativeResolve?.(request.requestId, { resultJson: JSON.stringify({ clearedBytes: 42 }) })

    await expect(pending).resolves.toEqual({ clearedBytes: 42 })
  })

  it('rejects when the Flutter host disappears during readiness or bootstrap retry', async () => {
    vi.useFakeTimers()
    window.__miaoNativeReady = false
    window.MiaoNative = { postMessage: () => undefined }
    const transport = new FlutterChannelTransport()
    const waiting = transport.request('cache.clear', {})
    delete window.MiaoNative
    window.__miaoNativeReady = true
    window.dispatchEvent(new Event('miao-native-ready'))
    await expect(waiting).rejects.toThrow('FLUTTER_HOST_UNAVAILABLE')

    let posted = ''
    window.MiaoNative = { postMessage: (message) => { posted = message } }
    const bootstrap = transport.request('app.getBootstrapSnapshot', {})
    delete window.MiaoNative
    await vi.advanceTimersByTimeAsync(2_500)
    window.MiaoNative = { postMessage: () => undefined }
    window.__miaoNativeResolve?.(JSON.parse(posted).requestId, { resultJson: '{}' })
    await expect(bootstrap).resolves.toEqual({})

    window.MiaoNative = { postMessage: (message) => { posted = message } }
    const malformed = transport.request('app.getBootstrapSnapshot', {})
    window.__miaoNativeResolve?.(JSON.parse(posted).requestId, { resultJson: '{' })
    await expect(malformed).rejects.toBeInstanceOf(SyntaxError)
    await vi.advanceTimersByTimeAsync(2_500)
  })

  it('correlates a Dart channel response with the pending Hybrid request', async () => {
    let posted = ''
    window.MiaoNative = { postMessage: (message) => { posted = message } }
    const transport = new FlutterChannelTransport()

    const pending = transport.request('cache.clear', {})
    const request = JSON.parse(posted) as { requestId: string; method: string }
    window.__miaoNativeResolve?.(request.requestId, { resultJson: JSON.stringify({ clearedBytes: 42 }) })

    await expect(pending).resolves.toEqual({ clearedBytes: 42 })
    expect(request.method).toBe('cache.clear')
  })

  it('rejects protocol errors and missing Flutter hosts', async () => {
    let posted = ''
    window.MiaoNative = { postMessage: (message) => { posted = message } }
    const transport = new FlutterChannelTransport()
    const pending = transport.request('cache.clear', {})
    const request = JSON.parse(posted) as { requestId: string }
    window.__miaoNativeResolve?.(request.requestId, { error: { code: 'CACHE_FAILED', category: 'storage', retryable: true, traceId: 't' } })
    await expect(pending).rejects.toMatchObject({ code: 'CACHE_FAILED' })

    delete window.MiaoNative
    await expect(transport.request('cache.clear', {})).rejects.toThrow('FLUTTER_HOST_UNAVAILABLE')
    expect(() => transport.subscribe(() => undefined)()).not.toThrow()
  })

  it('fans out native events and ignores stale responses after unsubscribe', () => {
    window.MiaoNative = { postMessage: () => undefined }
    const transport = new FlutterChannelTransport()
    const listener = vi.fn()
    const stop = transport.subscribe(listener)
    const event = { eventId: 'e1', sequence: '1', topic: 'settings.changed', payloadJson: '{}' }

    window.__miaoNativeResolve?.('stale', { resultJson: '{}' })
    window.__miaoNativeEvent?.(event)
    stop()
    window.__miaoNativeEvent?.({ ...event, eventId: 'e2' })

    expect(listener).toHaveBeenCalledOnce()
    expect(listener).toHaveBeenCalledWith(event)
  })

  it('accepts an empty success envelope', async () => {
    let posted = ''
    window.MiaoNative = { postMessage: (message) => { posted = message } }
    const transport = new FlutterChannelTransport()
    const pending = transport.request('cache.clear', {})
    const request = JSON.parse(posted) as { requestId: string }
    window.__miaoNativeResolve?.(request.requestId, {})
    await expect(pending).resolves.toBeUndefined()
  })
  it('uses v2 for media requests without replay and rejects a mismatched response version', async () => {
    vi.useFakeTimers()
    const posted: string[] = []
    window.MiaoNative = { postMessage: message => { posted.push(message) } }
    const transport = new FlutterChannelTransport()
    const pending = transport.requestPlayback('media.get', { resourceId: 'resource' })
    const rejected = expect(pending).rejects.toThrow('PROTOCOL_MISMATCH')
    await vi.advanceTimersByTimeAsync(3_000)
    expect(posted).toHaveLength(1)
    const request = JSON.parse(posted[0]!)
    expect(request.protocolVersion).toBe(2)
    window.__miaoNativeResolve?.(request.requestId, { protocolVersion: 1, resultJson: '{}' })
    await rejected
    const release = transport.requestPlayback('media.release', { resourceId: 'resource' })
    const second = JSON.parse(posted[1]!)
    window.__miaoNativeResolve?.(second.requestId, { protocolVersion: 2, resultJson: '{"released":true}' })
    await expect(release).resolves.toEqual({ released: true })
  })

})
