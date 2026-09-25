import type { PlaybackMethod, PlaybackRequest, PlaybackResponse } from '@contracts/playback-methods'
import type { HybridErrorDto, HybridEventDto, HybridRequestEnvelope, NativeMethod, RequestOf, ResponseOf } from '@contracts/generated/hybrid'
import type { NativeEventListener, NativeTransport } from '@/hybrid/NativeTransport'

interface FlutterResponse {
  protocolVersion?: number
  resultJson?: string
  error?: HybridErrorDto
}

interface FlutterResponseEventDetail {
  requestId: string
  response: FlutterResponse
}

declare global {
  interface Window {
    MiaoNative?: { postMessage(message: string): void }
    __miaoNativeReady?: boolean
    __miaoNativeResolve?: (requestId: string, response: FlutterResponse) => void
    __miaoNativeEvent?: (event: HybridEventDto) => void
  }
}

export class FlutterChannelTransport implements NativeTransport {
  readonly #pending = new Map<string, { resolve(value: unknown): void; reject(reason: unknown): void; protocolVersion?: number }>()
  readonly #listeners = new Set<NativeEventListener>()
  #sequence = 0

  constructor() {
    window.__miaoNativeResolve = (requestId, response) => {
      window.dispatchEvent(new CustomEvent<FlutterResponseEventDetail>('miao-native-response', {
        detail: { requestId, response },
      }))
    }
    window.addEventListener('miao-native-response', (event) => {
      const { requestId, response } = (event as CustomEvent<FlutterResponseEventDetail>).detail
      const pending = this.#pending.get(requestId)
      if (!pending) return
      this.#pending.delete(requestId)
      if (pending.protocolVersion && pending.protocolVersion !== response.protocolVersion) pending.reject(new Error("PROTOCOL_MISMATCH"))
      else if (response.error) pending.reject(response.error)
      else {
        try {
          pending.resolve(response.resultJson ? JSON.parse(response.resultJson) : undefined)
        } catch (error) {
          pending.reject(error)
        }
      }
    })
    window.__miaoNativeEvent = (event) => {
      for (const listener of this.#listeners) listener(event)
    }
  }

  request<M extends NativeMethod>(method: M, payload: RequestOf<M>): Promise<ResponseOf<M>> {
    if (!window.MiaoNative) return Promise.reject(new Error('FLUTTER_HOST_UNAVAILABLE'))
    if (window.__miaoNativeReady !== true) {
      return new Promise<void>((resolve) => {
        window.addEventListener('miao-native-ready', () => resolve(), { once: true })
      }).then(() => this.#postRequest(method, payload))
    }
    return this.#postRequest(method, payload)
  }

  #postRequest<M extends NativeMethod>(method: M, payload: RequestOf<M>): Promise<ResponseOf<M>> {
    if (!window.MiaoNative) return Promise.reject(new Error('FLUTTER_HOST_UNAVAILABLE'))
    const requestId = `web-${Date.now()}-${++this.#sequence}`
    let retryTimer: ReturnType<typeof setInterval> | undefined
    const pending = new Promise<ResponseOf<M>>((resolve, reject) => {
      this.#pending.set(requestId, {
        resolve: (value) => { clearInterval(retryTimer); resolve(value as ResponseOf<M>) },
        reject: (reason) => { clearInterval(retryTimer); reject(reason) },
      })
    })
    const requestEnvelope: HybridRequestEnvelope = { protocolVersion: 1, requestId, method, payloadJson: JSON.stringify(payload) }
    const envelope = JSON.stringify(requestEnvelope)
    window.MiaoNative.postMessage(envelope)
    retryTimer = setInterval(() => {
      window.MiaoNative?.postMessage(envelope)
    }, 2_500)
    return pending
  }

  async requestPlayback<M extends PlaybackMethod>(method: M, payload: PlaybackRequest<M>): Promise<PlaybackResponse<M>> {
    if (!window.MiaoNative) throw new Error('FLUTTER_HOST_UNAVAILABLE')
    if (window.__miaoNativeReady !== true) throw new Error('FLUTTER_HOST_NOT_READY')
    const requestId = `playback-${Date.now()}-${++this.#sequence}`
    return new Promise<PlaybackResponse<M>>((resolve, reject) => {
      const timer = setTimeout(() => { this.#pending.delete(requestId); reject(new Error('PLAYBACK_REQUEST_TIMEOUT')) }, 60_000)
      this.#pending.set(requestId, {
        protocolVersion: 2,
        resolve: value => { clearTimeout(timer); resolve(value as PlaybackResponse<M>) },
        reject: reason => { clearTimeout(timer); reject(reason) },
      })
      // Creation is not replayed automatically: a lost response must not start a duplicate producer.
      try { window.MiaoNative!.postMessage(JSON.stringify({ protocolVersion: 2, requestId, method, payloadJson: JSON.stringify(payload) })) }
      catch (error) { clearTimeout(timer); this.#pending.delete(requestId); reject(error) }
    })
  }

  subscribe(listener: NativeEventListener): () => void {
    this.#listeners.add(listener)
    return () => this.#listeners.delete(listener)
  }
}
