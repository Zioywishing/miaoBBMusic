<script lang="ts">
export type { DanmakuOverlayItem, DanmakuSettings } from '@/types/danmaku'
</script>

<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { DanmakuOverlayItem, DanmakuSettings } from '@/types/danmaku'

const props = withDefaults(
  defineProps<{
    items: DanmakuOverlayItem[]
    positionMs: number
    playing: boolean
    rate?: number
    settings: DanmakuSettings
    backgroundHidden?: boolean
    latestSent?: DanmakuOverlayItem | null
  }>(),
  { rate: 1, backgroundHidden: false, latestSent: null },
)

interface ActiveScrollBullet {
  id: string
  text: string
  color: string
  fontPx: number
  width: number
  lane: number
  x: number
  y: number
  speedPxPerSec: number
  isSelf: boolean
}

interface ActiveFixedBullet {
  id: string
  text: string
  color: string
  fontPx: number
  width: number
  lane: number
  position: 'top' | 'bottom'
  y: number
  expiresAtMs: number
  isSelf: boolean
}

const FONT_FAMILY = '"PingFang SC", "HarmonyOS Sans SC", "Hiragino Sans GB", "Microsoft YaHei", "Noto Sans CJK SC", system-ui, -apple-system, sans-serif'
const SEEK_BACKWARD_THRESHOLD_MS = 300
const SEEK_FORWARD_THRESHOLD_MS = 1200
const SPAWN_WINDOW_BACK_MS = 250
const HORIZONTAL_GAP_PX = 24
const BASE_SCROLL_DURATION_S = 7.5
const BASE_FIXED_DURATION_MS = 4000
const MAX_ACTIVE_SCROLL = 120

const canvasRef = ref<HTMLCanvasElement>()

let ctx: CanvasRenderingContext2D | null = null
let resizeObserver: ResizeObserver | null = null
let motionQuery: MediaQueryList | null = null
let reducedMotion = false

let cssWidth = 0
let cssHeight = 0
let dpr = 1

let sortedItems: DanmakuOverlayItem[] = []
let nextIndex = 0
let simTimeMs = 0
let lastPositionPropMs = 0
let rafId = 0
let lastFrameTime = 0

const activeScroll: ActiveScrollBullet[] = []
const activeFixed: ActiveFixedBullet[] = []
const spawnedIds = new Set<string>()

function clamp(value: number, min: number, max: number): number {
  return Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : min
}

function normalizeColor(raw: string): string {
  const trimmed = raw?.trim() ?? ''
  if (/^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(trimmed)) return trimmed
  if (/^rgb\(\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3}\s*\)$/.test(trimmed)) return trimmed
  return '#ffffff'
}

function effectiveSpeed(): number {
  const base = clamp(props.settings.speed, 0.6, 1.6)
  const rate = clamp(props.rate, 0.5, 2)
  return base * rate * (reducedMotion ? 0.65 : 1)
}

function baseFontSize(): number {
  return clamp(props.settings.fontSize, 14, 28)
}

function lineHeight(): number {
  return Math.round(baseFontSize() * 1.38)
}

function maxLanes(): number {
  const area = clamp(props.settings.area, 0.25, 1)
  return Math.max(1, Math.floor((cssHeight * area) / lineHeight()))
}

function computeItemFontPx(item: DanmakuOverlayItem): number {
  const base = baseFontSize()
  const scale = item.fontSize > 0 ? clamp(item.fontSize / 25, 0.75, 1.35) : 1
  return Math.max(12, Math.min(36, Math.round(base * scale)))
}

function binarySearchIndex(timeMs: number): number {
  let lo = 0
  let hi = sortedItems.length
  while (lo < hi) {
    const mid = (lo + hi) >>> 1
    if (sortedItems[mid]!.timeMs < timeMs) lo = mid + 1
    else hi = mid
  }
  return lo
}

function clearCanvas() {
  if (!ctx || !canvasRef.value) return
  ctx.save()
  ctx.setTransform(1, 0, 0, 1, 0, 0)
  ctx.clearRect(0, 0, canvasRef.value.width, canvasRef.value.height)
  ctx.restore()
}

function resetBulletsForPosition(targetMs: number) {
  activeScroll.length = 0
  activeFixed.length = 0
  spawnedIds.clear()
  simTimeMs = Math.max(0, targetMs)
  lastPositionPropMs = simTimeMs
  nextIndex = binarySearchIndex(Math.max(0, simTimeMs - SPAWN_WINDOW_BACK_MS))
  clearCanvas()
}

function stopLoop() {
  if (rafId) {
    cancelAnimationFrame(rafId)
    rafId = 0
  }
  lastFrameTime = 0
}

function measureTextWidth(text: string, fontPx: number): number {
  if (!ctx) return text.length * fontPx
  ctx.font = `600 ${fontPx}px ${FONT_FAMILY}`
  return Math.ceil(ctx.measureText(text).width)
}

function pickScrollLane(itemWidth: number, speedPxPerSec: number, force = false): number {
  const lanes = maxLanes()
  let bestLane = -1
  let bestClearance = -Infinity

  for (let lane = 0; lane < lanes; lane++) {
    let rightmost: ActiveScrollBullet | undefined
    for (const bullet of activeScroll) {
      if (bullet.lane === lane && (!rightmost || bullet.x + bullet.width > rightmost.x + rightmost.width)) {
        rightmost = bullet
      }
    }
    if (!rightmost) return lane

    const tailRight = rightmost.x + rightmost.width
    const clearance = cssWidth - tailRight
    if (clearance < HORIZONTAL_GAP_PX) {
      if (clearance > bestClearance) {
        bestClearance = clearance
        bestLane = lane
      }
      continue
    }

    // Ensure a faster incoming bullet never catches up to the previous bullet before it exits
    const timeToExitPrev = Math.max(0, tailRight / Math.max(1, rightmost.speedPxPerSec))
    const travelIncoming = speedPxPerSec * timeToExitPrev
    if (travelIncoming <= cssWidth - HORIZONTAL_GAP_PX) {
      return lane
    }

    if (clearance > bestClearance) {
      bestClearance = clearance
      bestLane = lane
    }
  }

  const preventOverlap = props.settings.preventOverlap ?? true
  if (preventOverlap) {
    return force ? Math.max(0, bestLane) : -1
  }
  return bestLane >= 0 ? bestLane : 0
}

function pickFixedLane(position: 'top' | 'bottom', force = false): number {
  const lanes = maxLanes()
  const occupied = new Set<number>()
  const laneEarliestExpiry = new Map<number, number>()
  for (const bullet of activeFixed) {
    if (bullet.position !== position) continue
    occupied.add(bullet.lane)
    const prev = laneEarliestExpiry.get(bullet.lane)
    if (prev === undefined || bullet.expiresAtMs < prev) {
      laneEarliestExpiry.set(bullet.lane, bullet.expiresAtMs)
    }
  }
  for (let lane = 0; lane < lanes; lane++) {
    if (!occupied.has(lane)) return lane
  }
  const preventOverlap = props.settings.preventOverlap ?? true
  if (preventOverlap) {
    return force ? 0 : -1
  }
  let bestLane = 0
  let earliest = Infinity
  for (let lane = 0; lane < lanes; lane++) {
    const exp = laneEarliestExpiry.get(lane) ?? 0
    if (exp < earliest) {
      earliest = exp
      bestLane = lane
    }
  }
  return bestLane
}

function spawnItem(item: DanmakuOverlayItem, forceImmediate = false) {
  if (!cssWidth || !cssHeight) return
  if (spawnedIds.has(item.id)) return

  const text = item.text.trim()
  if (!text) return

  const mode = item.mode
  const isScroll = mode === 1 || mode === 2 || mode === 3
  const isBottom = mode === 4
  const isTop = mode === 5

  if (!forceImmediate) {
    if (isScroll && props.settings.blockScroll) return
    if (isTop && props.settings.blockTop) return
    if (isBottom && props.settings.blockBottom) return
  }
  if (!isScroll && !isTop && !isBottom) return

  const fontPx = computeItemFontPx(item)
  const width = measureTextWidth(text, fontPx)
  const color = normalizeColor(item.color)
  const rowHeight = lineHeight()
  const isSelf = item.isSelf === true

  if (isScroll) {
    if (!forceImmediate && activeScroll.length >= MAX_ACTIVE_SCROLL) return
    const speedPxPerSec = ((cssWidth + width) / BASE_SCROLL_DURATION_S) * effectiveSpeed()
    const lane = pickScrollLane(width, speedPxPerSec, forceImmediate)
    if (lane < 0) return

    const elapsedSec = forceImmediate ? 0 : Math.max(0, (simTimeMs - item.timeMs) / 1000)
    const x = cssWidth - elapsedSec * speedPxPerSec
    if (x + width <= 0) return

    spawnedIds.add(item.id)
    activeScroll.push({
      id: item.id,
      text,
      color,
      fontPx,
      width,
      lane,
      x,
      y: lane * rowHeight + 4,
      speedPxPerSec,
      isSelf,
    })
    return
  }

  const position: 'top' | 'bottom' = isTop ? 'top' : 'bottom'
  const lane = pickFixedLane(position, forceImmediate)
  if (lane < 0) return

  const durationMs = BASE_FIXED_DURATION_MS / clamp(props.settings.speed, 0.6, 1.6)
  const baseTime = forceImmediate ? Math.max(simTimeMs, item.timeMs) : item.timeMs
  const expiresAtMs = baseTime + durationMs
  if (expiresAtMs <= simTimeMs) return

  const y = position === 'top'
    ? lane * rowHeight + 4
    : Math.max(4, cssHeight - (lane + 1) * rowHeight - 4)

  spawnedIds.add(item.id)
  activeFixed.push({
    id: item.id,
    text,
    color,
    fontPx,
    width,
    lane,
    position,
    y,
    expiresAtMs,
    isSelf,
  })
}

function injectBullet(item: DanmakuOverlayItem) {
  const selfItem: DanmakuOverlayItem = { ...item, isSelf: true }
  if (!sortedItems.some((existing) => existing.id === selfItem.id)) {
    const insertAt = binarySearchIndex(selfItem.timeMs)
    sortedItems.splice(insertAt, 0, selfItem)
    if (insertAt <= nextIndex) nextIndex += 1
  }
  if (!props.backgroundHidden && props.settings.enabled) {
    spawnItem(selfItem, true)
    drawFrame()
    startLoopIfNeeded()
  }
}

function advanceState(dtSec: number) {
  // Spawn items up to current simTimeMs
  while (nextIndex < sortedItems.length && sortedItems[nextIndex]!.timeMs <= simTimeMs) {
    const item = sortedItems[nextIndex]!
    nextIndex += 1
    if (simTimeMs - item.timeMs <= 1500) {
      spawnItem(item)
    }
  }

  // Advance scroll bullets
  for (let i = activeScroll.length - 1; i >= 0; i--) {
    const bullet = activeScroll[i]!
    bullet.x -= bullet.speedPxPerSec * dtSec
    if (bullet.x + bullet.width < -16) {
      spawnedIds.delete(bullet.id)
      activeScroll.splice(i, 1)
    }
  }

  // Expire fixed bullets
  for (let i = activeFixed.length - 1; i >= 0; i--) {
    const bullet = activeFixed[i]!
    if (simTimeMs >= bullet.expiresAtMs) {
      spawnedIds.delete(bullet.id)
      activeFixed.splice(i, 1)
    }
  }
}

function drawSelfBorder(x: number, y: number, width: number, fontPx: number) {
  if (!ctx) return
  ctx.save()
  ctx.lineWidth = 1.25
  ctx.strokeStyle = 'rgba(242, 243, 245, 0.88)'
  const bx = x - 8
  const by = y - 3
  const bw = width + 16
  const bh = fontPx + 6
  if (typeof ctx.roundRect === 'function') {
    ctx.beginPath()
    ctx.roundRect(bx, by, bw, bh, bh / 2)
    ctx.stroke()
  } else {
    ctx.strokeRect(bx, by, bw, bh)
  }
  ctx.restore()
}

function drawFrame() {
  if (!ctx || !canvasRef.value) return
  clearCanvas()
  if (props.backgroundHidden || !props.settings.enabled || (!activeScroll.length && !activeFixed.length)) return

  ctx.save()
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
  ctx.globalAlpha = clamp(props.settings.opacity, 0.2, 1)
  ctx.textBaseline = 'top'
  ctx.lineJoin = 'round'

  const rowHeight = lineHeight()
  const maxVisibleBottom = cssHeight * clamp(props.settings.area, 0.25, 1)

  for (const bullet of activeScroll) {
    if (props.settings.blockScroll && !bullet.isSelf) continue
    if (bullet.y + rowHeight * 0.5 > maxVisibleBottom && !bullet.isSelf) continue
    ctx.font = `600 ${bullet.fontPx}px ${FONT_FAMILY}`
    ctx.lineWidth = Math.max(2, Math.round(bullet.fontPx * 0.11))
    ctx.strokeStyle = 'rgba(0, 0, 0, 0.85)'
    ctx.fillStyle = bullet.color
    ctx.strokeText(bullet.text, bullet.x, bullet.y)
    ctx.fillText(bullet.text, bullet.x, bullet.y)
    if (bullet.isSelf) drawSelfBorder(bullet.x, bullet.y, bullet.width, bullet.fontPx)
  }

  for (const bullet of activeFixed) {
    if (bullet.position === 'top' && props.settings.blockTop && !bullet.isSelf) continue
    if (bullet.position === 'bottom' && props.settings.blockBottom && !bullet.isSelf) continue
    const x = Math.max(8, (cssWidth - bullet.width) / 2)
    ctx.font = `600 ${bullet.fontPx}px ${FONT_FAMILY}`
    ctx.lineWidth = Math.max(2, Math.round(bullet.fontPx * 0.11))
    ctx.strokeStyle = 'rgba(0, 0, 0, 0.85)'
    ctx.fillStyle = bullet.color
    ctx.strokeText(bullet.text, x, bullet.y)
    ctx.fillText(bullet.text, x, bullet.y)
    if (bullet.isSelf) drawSelfBorder(x, bullet.y, bullet.width, bullet.fontPx)
  }

  ctx.restore()
}

function tick(timestamp: number) {
  if (props.backgroundHidden || !props.settings.enabled || !props.playing) {
    rafId = 0
    return
  }

  const rawDtMs = lastFrameTime ? timestamp - lastFrameTime : 16.67
  lastFrameTime = timestamp
  const clampedDtMs = Math.max(0, Math.min(rawDtMs, 100))
  const rate = clamp(props.rate, 0.5, 2)
  simTimeMs += clampedDtMs * rate

  advanceState(clampedDtMs / 1000)
  drawFrame()

  rafId = requestAnimationFrame(tick)
}

function startLoopIfNeeded() {
  if (props.backgroundHidden || !props.settings.enabled) {
    stopLoop()
    resetBulletsForPosition(props.positionMs)
    return
  }
  if (!props.playing) {
    stopLoop()
    drawFrame()
    return
  }
  if (!rafId) {
    lastFrameTime = 0
    rafId = requestAnimationFrame(tick)
  }
}

function resizeCanvas() {
  const canvas = canvasRef.value
  if (!canvas) return
  const rect = canvas.getBoundingClientRect()
  cssWidth = Math.max(0, Math.floor(rect.width))
  cssHeight = Math.max(0, Math.floor(rect.height))
  dpr = Math.max(1, Math.min(3, window.devicePixelRatio || 1))
  canvas.width = Math.max(1, Math.round(cssWidth * dpr))
  canvas.height = Math.max(1, Math.round(cssHeight * dpr))
  drawFrame()
}

function handleMotionChange(event: MediaQueryListEvent) {
  reducedMotion = event.matches
}

watch(
  () => props.items,
  (items) => {
    sortedItems = [...items].sort((a, b) => a.timeMs - b.timeMs)
    resetBulletsForPosition(props.positionMs)
    startLoopIfNeeded()
  },
  { immediate: true },
)

watch(
  () => props.latestSent,
  (item) => {
    if (item) injectBullet(item)
  },
)

watch(
  () => props.backgroundHidden,
  (hidden) => {
    if (hidden) {
      stopLoop()
      resetBulletsForPosition(props.positionMs)
    } else {
      resizeCanvas()
      resetBulletsForPosition(props.positionMs)
      startLoopIfNeeded()
    }
  },
)

watch(
  () => props.positionMs,
  (nextPos) => {
    if (props.backgroundHidden) return
    const pos = Number.isFinite(nextPos) ? Math.max(0, nextPos) : 0
    const backwardJump = pos < lastPositionPropMs - SEEK_BACKWARD_THRESHOLD_MS
    const forwardJump = Math.abs(pos - simTimeMs) > SEEK_FORWARD_THRESHOLD_MS
    lastPositionPropMs = pos

    if (backwardJump || forwardJump) {
      resetBulletsForPosition(pos)
      if (!props.playing) drawFrame()
    } else if (!props.playing) {
      simTimeMs = pos
    } else {
      // Gentle drift sync with presentation clock
      simTimeMs = simTimeMs * 0.65 + pos * 0.35
    }
  },
)

watch(
  () => props.playing,
  () => {
    startLoopIfNeeded()
  },
)

watch(
  () => [
    props.settings.enabled,
    props.settings.opacity,
    props.settings.area,
    props.settings.fontSize,
    props.settings.speed,
    props.settings.blockTop,
    props.settings.blockBottom,
    props.settings.blockScroll,
  ],
  () => {
    if (!props.settings.enabled) {
      stopLoop()
      resetBulletsForPosition(props.positionMs)
      return
    }
    drawFrame()
    startLoopIfNeeded()
  },
)

onMounted(() => {
  const canvas = canvasRef.value
  if (!canvas) return
  ctx = canvas.getContext('2d')

  if (typeof window.matchMedia === 'function') {
    motionQuery = window.matchMedia('(prefers-reduced-motion: reduce)')
    reducedMotion = motionQuery.matches
    motionQuery.addEventListener?.('change', handleMotionChange)
  }

  resizeCanvas()
  if (typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver(() => resizeCanvas())
    resizeObserver.observe(canvas)
  }

  resetBulletsForPosition(props.positionMs)
  startLoopIfNeeded()
})

onBeforeUnmount(() => {
  stopLoop()
  resizeObserver?.disconnect()
  resizeObserver = null
  motionQuery?.removeEventListener?.('change', handleMotionChange)
  motionQuery = null
  ctx = null
})

defineExpose({ injectBullet })
</script>

<template>
  <canvas ref="canvasRef" class="danmaku-canvas" aria-hidden="true" />
</template>

<style scoped>
.danmaku-canvas {
  position: absolute;
  inset: 0;
  z-index: 1;
  width: 100%;
  height: 100%;
  pointer-events: none;
}
</style>
