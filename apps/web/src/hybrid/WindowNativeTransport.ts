import type { PlaybackMethod, PlaybackRequest, PlaybackResponse } from '@contracts/playback-methods'
import type { HybridEventDto, NativeMethod, RequestOf, ResponseOf } from '@contracts/generated/hybrid'
import type { NativeEventListener, NativeTransport } from '@/hybrid/NativeTransport'

declare global {
  interface Window {
    miaoNative?: {
      requestPlayback?(method: string, payload: unknown): Promise<unknown>
      request(method: string, payload: unknown): Promise<unknown>
      subscribe?(listener: (event: HybridEventDto) => void): () => void
      platform?: 'desktop' | 'mobile'
    }
  }
}

export class WindowNativeTransport implements NativeTransport {
  async request<M extends NativeMethod>(method: M, payload: RequestOf<M>): Promise<ResponseOf<M>> {
    if (!window.miaoNative) throw new Error('NATIVE_HOST_UNAVAILABLE')
    return await window.miaoNative.request(method, payload) as ResponseOf<M>
  }

  async requestPlayback<M extends PlaybackMethod>(method: M, payload: PlaybackRequest<M>): Promise<PlaybackResponse<M>> {
    if (!window.miaoNative?.requestPlayback) throw new Error('PLAYBACK_V2_UNAVAILABLE')
    return await window.miaoNative.requestPlayback(method, payload) as PlaybackResponse<M>
  }

  subscribe(listener: NativeEventListener): () => void {
    return window.miaoNative?.subscribe?.(listener) ?? (() => undefined)
  }
}
