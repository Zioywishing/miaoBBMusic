import type { TrackSnapshot } from '@contracts/generated/miaobb/v2/playback'

export function coverageEnd(track: TrackSnapshot, position: number): number {
  if (!track.timelineReady || !Number.isFinite(position) || !Number.isSafeInteger(track.timescale) || track.timescale <= 0) return position
  const range = track.coverage.find(range => range.startTicks / track.timescale <= position + 0.0001 && range.endTicks / track.timescale > position)
  return range ? range.endTicks / track.timescale : position
}

export function commonCoverage(video: TrackSnapshot, audio: TrackSnapshot, position: number): number {
  return Math.max(0, Math.min(coverageEnd(video, position), coverageEnd(audio, position)) - position)
}

export function readyToStart(video: TrackSnapshot, audio: TrackSnapshot, position: number, duration: number, recovering = false): boolean {
  const covered = commonCoverage(video, audio, position)
  const remaining = duration - position
  return covered >= (recovering ? 4 : 6) || (video.finalized && audio.finalized && remaining > 0 && covered >= remaining - 0.001)
}
