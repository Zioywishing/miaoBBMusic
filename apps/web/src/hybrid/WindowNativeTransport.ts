import type { HybridEventDto } from '@contracts/generated/hybrid'
import type { NativeMethod, RequestOf, ResponseOf } from '@contracts/app-methods'
import type { NativeEventListener, NativeTransport } from '@/hybrid/NativeTransport'

declare global {
  interface Window {
    miaoNative?: {
      request(method: string, payload: unknown): Promise<unknown>
      subscribe?(listener: (event: HybridEventDto) => void): () => void
      subscribeVideo?(listener: (texture: { getVideoFrame(): VideoFrame }, metadata: { generation: number; epoch: string; color?: number[] }) => Promise<void>): () => void
      platform?: 'desktop' | 'mobile'
    }
  }
}

export class WindowNativeTransport implements NativeTransport {
  async request<M extends NativeMethod>(method: M, payload: RequestOf<M>): Promise<ResponseOf<M>> {
    if (!window.miaoNative) throw new Error('NATIVE_HOST_UNAVAILABLE')
    // Control DTOs can contain Vue reactive wrappers; the Electron bridge only
    // accepts plain JSON values. Media handles never pass through this adapter.
    return await window.miaoNative.request(method, JSON.parse(JSON.stringify(payload))) as ResponseOf<M>
  }

  subscribe(listener: NativeEventListener): () => void {
    return window.miaoNative?.subscribe?.(listener) ?? (() => undefined)
  }
}
