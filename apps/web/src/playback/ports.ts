import type { MediaResourceSnapshot, TrackSnapshot } from '@contracts/generated/miaobb/v2/playback'

/** Consumer-only capabilities: no preparation, inference or task commands. */
export interface MediaBytesPort {
  read(url: string, sha256: string, signal: AbortSignal): Promise<ArrayBuffer>
  release(): Promise<void>
}
export interface PlaybackResourcePort extends MediaBytesPort { get(): Promise<MediaResourceSnapshot> }
export interface AudioResourcePort extends MediaBytesPort { get(): Promise<TrackSnapshot> }
