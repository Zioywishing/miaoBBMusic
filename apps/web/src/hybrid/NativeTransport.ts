import type { PlaybackMethod, PlaybackRequest, PlaybackResponse } from '@contracts/playback-methods'
import type { HybridEventDto, NativeMethod, RequestOf, ResponseOf } from '@contracts/generated/hybrid'

export type NativeEventListener = (event: HybridEventDto) => void

export interface NativeTransport {
  request<M extends NativeMethod>(method: M, payload: RequestOf<M>): Promise<ResponseOf<M>>
  requestPlayback?<M extends PlaybackMethod>(method: M, payload: PlaybackRequest<M>): Promise<PlaybackResponse<M>>
  subscribe(listener: NativeEventListener): () => void
}
