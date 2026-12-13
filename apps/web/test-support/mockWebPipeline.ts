import type { NativeTransport } from '@/hybrid/NativeTransport'
import type { WebPipeline } from '@/playback/WebPipeline'

export function mockWebPipeline(transport: NativeTransport): WebPipeline {
  const transportRequest = transport.request.bind(transport) as (method: string, payload?: unknown) => Promise<unknown>
  let visible = true
  const request = (method: string, payload?: unknown): Promise<unknown> => {
    if (method === 'player.fullscreen') {
      const p = (payload ?? {}) as { fullscreen?: boolean }
      return Promise.resolve({ fullscreen: p.fullscreen === true })
    }
    if (method === 'player.visibility') {
      const p = (payload ?? {}) as { visible?: boolean }
      visible = p.visible !== false
      return Promise.resolve({
        epoch: 0,
        state: 'idle',
        desired: 'paused',
        positionMs: 0,
        durationMs: 0,
        volume: 1,
        rate: 1,
        renderedFrames: 0,
        droppedFrames: 0,
        audioFramesSubmitted: 0,
        backend: 'mock',
        reconnectCount: 0,
        diagnostics: { visible },
      })
    }
    return transportRequest(method, payload)
  }
  return {
    activate: async () => {},
    request,
    pluginCall: (id: string, method: string, payload: unknown) => request('plugins.call', { id, method, payload }),
    mutatePlugin: request,
    attach() {},
    detach() {},
    dispose() {},
  } as unknown as WebPipeline
}
