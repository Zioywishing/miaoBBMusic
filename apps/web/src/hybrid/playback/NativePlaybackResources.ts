import type { PlaybackResourcePort } from '@/playback/ports'
import type { MediaResolveRequest, MediaResourceSnapshot } from '@contracts/generated/miaobb/v2/playback'
import type { NativeTransport } from '@/hybrid/NativeTransport'

/** Resource operations only. This port never starts or cancels separation jobs. */


export class NativePlaybackResources implements PlaybackResourcePort {
  private released = false
  private constructor(private readonly transport: NativeTransport, readonly resourceId: string) {}

  static async resolve(transport: NativeTransport, request: MediaResolveRequest): Promise<NativePlaybackResources> {
    if (!transport.requestPlayback) throw new Error('PLAYBACK_V2_UNAVAILABLE')
    const handshake = await transport.requestPlayback('system.handshake', {})
    if (handshake.selectedProtocolVersion !== 2 || !handshake.capabilities.includes('segmented-original-v1')) throw new Error('SEGMENTED_PLAYBACK_UNAVAILABLE')
    const result = await transport.requestPlayback('media.resolve', request)
    if (!result.resourceId) throw new Error('INVALID_MEDIA_RESOURCE')
    return new NativePlaybackResources(transport, result.resourceId)
  }

  async get(): Promise<MediaResourceSnapshot> {
    if (this.released) throw new Error('MEDIA_RESOURCE_RELEASED')
    return this.transport.requestPlayback!('media.get', { resourceId: this.resourceId })
  }

  async release(): Promise<void> {
    if (this.released) return
    this.released = true
    await this.transport.requestPlayback!('media.release', { resourceId: this.resourceId })
  }

  async read(url: string, sha256: string, signal: AbortSignal): Promise<ArrayBuffer> {
    if (this.released) throw new Error('MEDIA_RESOURCE_RELEASED')
    return readNativeMedia(url, sha256, signal)
  }
}

export async function readNativeMedia(url: string, sha256: string, signal: AbortSignal): Promise<ArrayBuffer> {
    const parsed = new URL(url)
    if (parsed.protocol !== 'http:' || parsed.hostname !== '127.0.0.1' || !parsed.port || parsed.username || parsed.password || parsed.search || parsed.hash || !/^\/media\/[a-f0-9]{32}$/.test(parsed.pathname)) throw new Error('INVALID_MEDIA_URL')
    if (!/^[a-f0-9]{64}$/.test(sha256)) throw new Error('INVALID_MEDIA_DIGEST')
    const response = await fetch(url, { signal })
    if (!response.ok) throw new Error(`MEDIA_HTTP_${response.status}`)
    const reader = response.body?.getReader()
    if (!reader) throw new Error('EMPTY_MEDIA_RESPONSE')
    const chunks: Uint8Array[] = []
    let size = 0
    try {
      while (true) {
        const { value, done } = await reader.read()
        if (done) break
        size += value.byteLength
        if (size > 64 * 1024 * 1024) throw new Error('MEDIA_FRAGMENT_TOO_LARGE')
        chunks.push(value)
      }
    } catch (error) { await reader.cancel().catch(() => undefined); throw error }
    finally { reader.releaseLock() }
    const bytes = new Uint8Array(size)
    let offset = 0
    for (const chunk of chunks) { bytes.set(chunk, offset); offset += chunk.byteLength }
    const digest = [...new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))].map(value => value.toString(16).padStart(2, '0')).join('')
    if (digest !== sha256) throw new Error('MEDIA_DIGEST_MISMATCH')
    if (signal.aborted) throw new DOMException('Playback replaced', 'AbortError')
    return bytes.buffer
}
