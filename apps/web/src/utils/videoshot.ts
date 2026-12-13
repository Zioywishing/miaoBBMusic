import type { VideoShotData } from '@/types/app'

export interface VideoshotSpriteTile {
  sheetUrl: string
  tileIndex: number
  col: number
  row: number
  imgXLen: number
  imgYLen: number
  imgXSize: number
  imgYSize: number
}

/**
 * Pure sprite-tile resolver for official Bilibili videoshot sheets.
 * Binary-searches `shot.index` (seconds) for the largest timestamp `<= floor(positionMs / 1000)`,
 * falling back to proportional indexing when `shot.index` is empty.
 */
export function resolveVideoshotTile(
  shot: VideoShotData | null | undefined,
  positionMs: number,
  durationMs: number,
): VideoshotSpriteTile | null {
  if (!shot || !shot.available || !Array.isArray(shot.images) || shot.images.length === 0) {
    return null
  }
  const imgXLen = Math.floor(shot.imgXLen)
  const imgYLen = Math.floor(shot.imgYLen)
  if (!Number.isFinite(imgXLen) || !Number.isFinite(imgYLen) || imgXLen <= 0 || imgYLen <= 0) {
    return null
  }
  const perSheet = imgXLen * imgYLen
  const maxTiles = shot.images.length * perSheet
  if (maxTiles <= 0) return null

  const safePosMs = Number.isFinite(positionMs) && positionMs > 0 ? positionMs : 0
  let rawTileIndex = 0

  if (Array.isArray(shot.index) && shot.index.length > 0) {
    const sec = Math.floor(safePosMs / 1000)
    let lo = 0
    let hi = shot.index.length - 1
    let found = 0
    while (lo <= hi) {
      const mid = (lo + hi) >>> 1
      const val = shot.index[mid]!
      if (val <= sec) {
        found = mid
        lo = mid + 1
      } else {
        hi = mid - 1
      }
    }
    rawTileIndex = found
  } else if (Number.isFinite(durationMs) && durationMs > 0) {
    const ratio = Math.min(1, Math.max(0, safePosMs / durationMs))
    rawTileIndex = Math.floor(ratio * maxTiles)
  } else {
    rawTileIndex = 0
  }

  const tileIndex = Math.min(maxTiles - 1, Math.max(0, rawTileIndex))
  const sheetIdx = Math.floor(tileIndex / perSheet)
  const sheetUrl = shot.images[sheetIdx]
  if (!sheetUrl) return null

  const inSheet = tileIndex % perSheet
  const col = inSheet % imgXLen
  const row = Math.floor(inSheet / imgXLen)

  return {
    sheetUrl,
    tileIndex,
    col,
    row,
    imgXLen,
    imgYLen,
    imgXSize: shot.imgXSize > 0 ? shot.imgXSize : 160,
    imgYSize: shot.imgYSize > 0 ? shot.imgYSize : 90,
  }
}
