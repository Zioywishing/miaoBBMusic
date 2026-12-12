import type { AudioEffectsConfig } from '@contracts/player'
import type { NativeTransport } from '@/hybrid/NativeTransport'
import { DEFAULT_AUDIO_EFFECTS, normalizeAudioEffects } from '@/playback/AudioEffectsChain'
import type { WebPipeline } from '@/playback/WebPipeline'

export function mockWebPipeline(transport: NativeTransport): WebPipeline {
  const transportRequest = transport.request.bind(transport) as (method: string, payload?: unknown) => Promise<unknown>
  let audioEffects: AudioEffectsConfig = normalizeAudioEffects(DEFAULT_AUDIO_EFFECTS)
  const request = (method: string, payload?: unknown): Promise<unknown> => {
    if (method === 'player.audioEffects') {
      audioEffects = normalizeAudioEffects((payload ?? {}) as Partial<AudioEffectsConfig>, audioEffects)
      return Promise.resolve(normalizeAudioEffects({}, audioEffects))
    }
    if (method === 'player.fullscreen') {
      const p = (payload ?? {}) as { fullscreen?: boolean }
      return Promise.resolve({ fullscreen: p.fullscreen === true })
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
  } as unknown as WebPipeline
}
