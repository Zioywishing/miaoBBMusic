import type { PlayerSession } from '@/types/app'

export type MobileMediaCommand =
  | 'play'
  | 'pause'
  | 'pauseNoisy'
  | 'stop'
  | 'seek'
  | 'next'
  | 'prev'

export interface MobilePlaybackExtras {
  playbackRate?: number
  canNext?: boolean
  canPrev?: boolean
  coverUrl?: string
}

export interface MobilePlaybackPayload {
  attached: boolean
  playing: boolean
  buffering: boolean
  title: string
  artist: string
  positionMs: number
  durationMs: number
  playbackRate: number
  canNext: boolean
  canPrev: boolean
  coverUrl: string
}

declare global {
  interface Window {
    MiaoHost?: { postMessage(message: string): void }
    __miaoMobileBack?: () => boolean
    __miaoMobileMediaCommand?: (command: MobileMediaCommand, positionMs?: number) => void
  }
}

function clampPlaybackRate(rate: unknown): number {
  const value = Number(rate)
  if (!Number.isFinite(value)) return 1
  return Math.min(4, Math.max(0.25, value))
}

export function publishMobilePlayback(
  session: PlayerSession | null,
  attached: boolean,
  playing: boolean,
  extras: MobilePlaybackExtras = {},
): void {
  const sessionRate = (session as (PlayerSession & { rate?: number }) | null)?.rate
  const payload: MobilePlaybackPayload = {
    attached,
    playing: attached && playing,
    buffering: attached && playing && !session?.playing,
    title: session?.title ?? '',
    artist: session?.authorName ?? '',
    positionMs: session?.positionMs ?? 0,
    durationMs: session?.durationMs ?? 0,
    playbackRate: clampPlaybackRate(extras.playbackRate ?? sessionRate ?? 1),
    canNext: attached && Boolean(extras.canNext),
    canPrev: attached && Boolean(extras.canPrev),
    coverUrl: attached && typeof extras.coverUrl === 'string' ? extras.coverUrl : '',
  }
  window.MiaoHost?.postMessage(JSON.stringify({ version: 1, type: 'playback', ...payload }))
}

export function publishMobileAppearance(appearance: { dark: boolean; background: string }): boolean {
  if (!window.MiaoHost) return false
  window.MiaoHost.postMessage(JSON.stringify({ version: 1, type: 'appearance', ...appearance }))
  return true
}
