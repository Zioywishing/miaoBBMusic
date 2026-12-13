import { describe, expect, it } from 'vitest'
import type { VideoShotData } from '@/types/app'
import { resolveVideoshotTile } from '@/utils/videoshot'

function makeShot(overrides: Partial<VideoShotData> = {}): VideoShotData {
  return {
    available: true,
    imgXLen: 10,
    imgYLen: 10,
    imgXSize: 160,
    imgYSize: 90,
    images: ['https://cdn.example/sheet-0.jpg'],
    index: [0, 20, 40, 60, 90, 120, 150, 180, 210, 230],
    ...overrides,
  }
}

describe('resolveVideoshotTile', () => {
  it('returns null for null/unavailable/empty-images/zero-dimension shots', () => {
    expect(resolveVideoshotTile(null, 10_000, 120_000)).toBeNull()
    expect(resolveVideoshotTile(undefined, 10_000, 120_000)).toBeNull()
    expect(resolveVideoshotTile(makeShot({ available: false }), 10_000, 120_000)).toBeNull()
    expect(resolveVideoshotTile(makeShot({ images: [] }), 10_000, 120_000)).toBeNull()
    expect(resolveVideoshotTile(makeShot({ imgXLen: 0 }), 10_000, 120_000)).toBeNull()
    expect(resolveVideoshotTile(makeShot({ imgYLen: -1 }), 10_000, 120_000)).toBeNull()
  })

  it('binary-searches shot.index accurately at 0ms, exact hits, mid-intervals, and beyond end', () => {
    const shot = makeShot()

    // 0ms & negative clamping
    expect(resolveVideoshotTile(shot, 0, 240_000)).toMatchObject({
      sheetUrl: 'https://cdn.example/sheet-0.jpg',
      tileIndex: 0,
      col: 0,
      row: 0,
    })
    expect(resolveVideoshotTile(shot, -500, 240_000)).toMatchObject({ tileIndex: 0, col: 0, row: 0 })

    // Between index[0]=0s and index[1]=20s (19.999s -> tile 0)
    expect(resolveVideoshotTile(shot, 19_999, 240_000)).toMatchObject({ tileIndex: 0, col: 0, row: 0 })

    // Exact hit at index[1]=20s -> tile 1
    expect(resolveVideoshotTile(shot, 20_000, 240_000)).toMatchObject({ tileIndex: 1, col: 1, row: 0 })

    // Between index[4]=90s and index[5]=120s (105s -> tile 4)
    expect(resolveVideoshotTile(shot, 105_000, 240_000)).toMatchObject({ tileIndex: 4, col: 4, row: 0 })

    // Beyond last timestamp (300s -> clamped to last index 9)
    expect(resolveVideoshotTile(shot, 300_000, 240_000)).toMatchObject({ tileIndex: 9, col: 9, row: 0 })
  })

  it('computes row/col rollover and multi-sheet switching cleanly', () => {
    // 2x2 sheets = 4 tiles per sheet, 2 sheets = 8 max tiles
    const shot = makeShot({
      imgXLen: 2,
      imgYLen: 2,
      images: ['https://cdn.example/s0.jpg', 'https://cdn.example/s1.jpg'],
      index: [0, 10, 20, 30, 40, 50, 60, 70, 80, 90], // 10 index entries exceeding 8 available tiles!
    })

    // Tile 2 -> sheet 0, row 1, col 0
    expect(resolveVideoshotTile(shot, 20_000, 100_000)).toMatchObject({
      sheetUrl: 'https://cdn.example/s0.jpg',
      tileIndex: 2,
      col: 0,
      row: 1,
    })

    // Tile 4 -> sheet 1, row 0, col 0
    expect(resolveVideoshotTile(shot, 40_000, 100_000)).toMatchObject({
      sheetUrl: 'https://cdn.example/s1.jpg',
      tileIndex: 4,
      col: 0,
      row: 0,
    })

    // Tile 7 -> sheet 1, row 1, col 1
    expect(resolveVideoshotTile(shot, 70_000, 100_000)).toMatchObject({
      sheetUrl: 'https://cdn.example/s1.jpg',
      tileIndex: 7,
      col: 1,
      row: 1,
    })

    // Index 9 exceeds maxTiles (8) -> safely clamped to tile 7 (last valid tile of sheet 1)
    expect(resolveVideoshotTile(shot, 95_000, 100_000)).toMatchObject({
      sheetUrl: 'https://cdn.example/s1.jpg',
      tileIndex: 7,
      col: 1,
      row: 1,
    })
  })

  it('uses proportional fallback when shot.index is empty and guards durationMs <= 0', () => {
    const shot = makeShot({
      imgXLen: 4,
      imgYLen: 2,
      images: ['https://cdn.example/prop.jpg'],
      index: [],
    })

    // 8 tiles total: 50% of 80s -> tile 4 (row 1, col 0)
    expect(resolveVideoshotTile(shot, 40_000, 80_000)).toMatchObject({
      sheetUrl: 'https://cdn.example/prop.jpg',
      tileIndex: 4,
      col: 0,
      row: 1,
    })

    // 100% -> clamped cleanly to tile 7 (row 1, col 3)
    expect(resolveVideoshotTile(shot, 80_000, 80_000)).toMatchObject({
      tileIndex: 7,
      col: 3,
      row: 1,
    })

    // durationMs <= 0 -> safely returns tile 0
    expect(resolveVideoshotTile(shot, 15_000, 0)).toMatchObject({
      tileIndex: 0,
      col: 0,
      row: 0,
    })
  })
})

import { NativeServices } from '@/services/NativeServices'
import { MockNativeTransport } from '@test/MockNativeTransport'

describe('Sprint 11 NativeServices & MockNativeTransport integration', () => {
  it('resolves videoshot (available & unavailable cid), video tags, comment upLiked/emote sizes, and numeric storage usage', async () => {
    const transport = new MockNativeTransport()
    const services = new NativeServices(transport)

    const shot = await services.catalog.videoshot({ videoId: 'BV1xx411c7mD', cid: 1000 })
    expect(shot.available).toBe(true)
    expect(shot.images).toHaveLength(1)
    expect(shot.images[0]).toMatch(/^data:image\/svg\+xml,/)
    expect(shot.index).toEqual([0, 20, 40, 60, 90, 120, 150, 180, 210, 230])
    expect(resolveVideoshotTile(shot, 65_000, 240_000)).toMatchObject({ tileIndex: 3, col: 3, row: 0 })

    const unavailable = await services.catalog.videoshot({ videoId: 'BV1xx411c7mD', cid: 999_999 })
    expect(unavailable.available).toBe(false)
    expect(resolveVideoshotTile(unavailable, 10_000, 240_000)).toBeNull()

    const tags = await services.catalog.tags({ videoId: 'BV1xx411c7mD' })
    expect(tags.map((t) => t.tagName)).toEqual(['原创音乐', '现场Live', '吉他指弹', '高清MV'])

    const comments = await services.comments.list({ videoId: 'BV1xx411c7mD', sort: 'hot' })
    expect(comments.pinned?.upLiked).toBe(true)
    expect(comments.pinned?.emotes['[doge]']?.size).toBe(1)
    expect(comments.items[0]?.upLiked).toBe(true)
    expect(comments.items[0]?.emotes['[热词系列_妙啊]']?.size).toBe(2)

    const usage = await services.storage.usage()
    expect(Number.isFinite(usage.mediaCacheBytes)).toBe(true)
    expect(Number.isFinite(usage.totalBytes)).toBe(true)
    expect(usage.totalBytes).toBeGreaterThan(0)
  })
})
