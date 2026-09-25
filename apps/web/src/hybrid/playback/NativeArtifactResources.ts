import type { AudioResourcePort } from '@/playback/ports'
import type { TrackSnapshot } from '@contracts/generated/miaobb/v2/playback'
import type { NativeTransport } from '@/hybrid/NativeTransport'
import { readNativeMedia } from '@/hybrid/playback/NativePlaybackResources'

/** Artifact consumption has no task mutation or scheduling methods. */

export class NativeArtifactResources implements AudioResourcePort {
  private released = false
  private constructor(private readonly transport: NativeTransport, readonly leaseId: string) {}
  static async acquire(transport: NativeTransport, artifactKey: string): Promise<NativeArtifactResources> {
    if (!transport.requestPlayback) throw new Error('PLAYBACK_V2_UNAVAILABLE')
    const snapshot = await transport.requestPlayback('artifact.acquire', { artifactKey })
    if (!snapshot.leaseId) throw new Error('INVALID_ARTIFACT_LEASE')
    return new NativeArtifactResources(transport, snapshot.leaseId)
  }
  async get(): Promise<TrackSnapshot> {
    if (this.released) throw new Error('ARTIFACT_RELEASED')
    return this.transport.requestPlayback!('artifact.get', { leaseId: this.leaseId })
  }
  async read(url: string, sha256: string, signal: AbortSignal): Promise<ArrayBuffer> {
    if (this.released) throw new Error('ARTIFACT_RELEASED')
    return readNativeMedia(url, sha256, signal)
  }
  async release(): Promise<void> {
    if (this.released) return
    this.released = true
    await this.transport.requestPlayback!('artifact.release', { leaseId: this.leaseId })
  }
}
