import type { HybridEventDto } from '@contracts/generated/hybrid'
import type { NativeMethod, RequestOf, ResponseOf } from '@contracts/app-methods'

export type NativeEventListener = (event: HybridEventDto) => void

export interface NativeTransport {
  request<M extends NativeMethod>(method: M, payload: RequestOf<M>): Promise<ResponseOf<M>>
  subscribe(listener: NativeEventListener): () => void
}
