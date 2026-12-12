import type { PlayerSession } from '@/types/app'

export type MobileMediaCommand = 'play' | 'pause' | 'stop' | 'seek'
declare global {
  interface Window {
    MiaoHost?: { postMessage(message: string): void }
    __miaoMobileBack?: () => boolean
    __miaoMobileMediaCommand?: (command: MobileMediaCommand, positionMs?: number) => void
  }
}

export function publishMobilePlayback(session: PlayerSession | null, attached: boolean, playing: boolean): void {
  window.MiaoHost?.postMessage(JSON.stringify({ version: 1, type: 'playback', attached,
    playing: attached && playing, buffering: attached && playing && !session?.playing,
    title: session?.title ?? '', artist: session?.authorName ?? '',
    positionMs: session?.positionMs ?? 0, durationMs: session?.durationMs ?? 0 }))
}

export function publishMobileAppearance(appearance: { dark: boolean; background: string }): boolean {
  if (!window.MiaoHost) return false
  window.MiaoHost.postMessage(JSON.stringify({ version: 1, type: 'appearance', ...appearance }))
  return true
}
