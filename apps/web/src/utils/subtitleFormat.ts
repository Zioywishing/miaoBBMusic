import type { SubtitleCue } from '@/types/subtitles'

export const MAX_SUBTITLE_FILE_BYTES = 1 * 1024 * 1024 // 1 MB
export const MAX_SUBTITLE_LINES = 5_000
export const BILINGUAL_MERGE_TOLERANCE_MS = 50
export const DEFAULT_LAST_CUE_DURATION_MS = 5_000

const MIN_CUE_DURATION_MS = 200
const LRC_OFFSET_LIMIT_MS = 30_000

export type SubtitleParseErrorCode =
  | 'SUBTITLE_TOO_LARGE'
  | 'SUBTITLE_EMPTY'
  | 'SUBTITLE_INVALID_FORMAT'

export interface ParsedExternalSubtitle {
  format: 'lrc' | 'srt'
  title?: string
  cues: SubtitleCue[]
  secondaryCues: SubtitleCue[]
}

export interface FormatLrcOptions {
  title?: string
  creator?: string
  secondaryCues?: readonly SubtitleCue[]
  offsetMs?: number
}

export class SubtitleParseError extends Error {
  readonly code: SubtitleParseErrorCode

  constructor(code: SubtitleParseErrorCode, message: string) {
    super(message)
    this.name = 'SubtitleParseError'
    this.code = code
  }
}

const LRC_TIMESTAMP_RE = /\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]/g
const LRC_HAS_TIMESTAMP_RE = /\[\d{1,3}:\d{2}(?:[.:]\d{1,3})?\]/
const LRC_META_TITLE_RE = /^\[ti:(.*)\]$/i
const LRC_META_OFFSET_RE = /^\[offset:\s*([+-]?\d+)\s*\]$/i
const LRC_INLINE_WORD_TAG_RE = /<\d{1,3}:\d{2}(?:[.:]\d{1,3})?>/g

const SRT_TIMING_RE =
  /^(\d{1,2}):(\d{2}):(\d{2})[,.](\d{3})\s*-->\s*(\d{1,2}):(\d{2}):(\d{2})[,.](\d{3})(?:\s+.*)?$/
const SRT_HAS_TIMING_RE =
  /\d{1,2}:\d{2}:\d{2}[,.]\d{3}\s*-->\s*\d{1,2}:\d{2}:\d{2}[,.]\d{3}/
const ASS_TAG_RE = /\{\\[^}]*\}/g
const HTML_TAG_RE = /<\/?[a-z][^>]*>/gi

function assertSubtitleSize(raw: string): void {
  const bytes = new TextEncoder().encode(raw).byteLength
  if (bytes > MAX_SUBTITLE_FILE_BYTES) {
    throw new SubtitleParseError('SUBTITLE_TOO_LARGE', '字幕文件不能超过 1 MB')
  }
}

function normalizeText(raw: string): string {
  const withoutBom = raw.startsWith('\uFEFF') ? raw.slice(1) : raw
  return withoutBom.replace(/\r\n?/g, '\n')
}

function decodeBasicEntities(text: string): string {
  return text
    .replace(/&nbsp;/gi, ' ')
    .replace(/&quot;/gi, '"')
    .replace(/&#39;|&apos;/gi, "'")
    .replace(/&lt;/gi, '<')
    .replace(/&gt;/gi, '>')
    .replace(/&amp;/gi, '&')
}

function sanitizeSrtText(lines: readonly string[]): string {
  const cleaned: string[] = []
  for (const line of lines) {
    const stripped = decodeBasicEntities(
      line.replace(ASS_TAG_RE, '').replace(HTML_TAG_RE, ''),
    ).trim()
    if (stripped) cleaned.push(stripped)
  }
  return cleaned.join('\n')
}

function findCueIndexAt(cues: readonly SubtitleCue[], positionMs: number): number {
  const len = cues.length
  if (len === 0 || !Number.isFinite(positionMs)) return -1
  if (positionMs < cues[0]!.fromMs) return -1

  let lo = 0
  let hi = len - 1
  let candidate = -1
  while (lo <= hi) {
    const mid = (lo + hi) >>> 1
    if (cues[mid]!.fromMs <= positionMs) {
      candidate = mid
      lo = mid + 1
    } else {
      hi = mid - 1
    }
  }
  if (candidate < 0) return -1

  for (let i = candidate; i >= 0; i--) {
    const cue = cues[i]!
    if (positionMs >= cue.fromMs && positionMs < cue.toMs) return i
    if (candidate - i > 6 && cue.toMs < positionMs) break
  }
  return -1
}

function findPairedSecondaryText(
  secondaryCues: readonly SubtitleCue[],
  primaryCue: Pick<SubtitleCue, 'fromMs' | 'toMs'>,
): string {
  if (!secondaryCues.length) return ''
  const mid = Math.floor((primaryCue.fromMs + primaryCue.toMs) / 2)
  const midIdx = findCueIndexAt(secondaryCues, mid)
  if (midIdx >= 0) return secondaryCues[midIdx]?.text ?? ''
  const startProbe =
    primaryCue.fromMs +
    Math.min(150, Math.max(0, Math.floor((primaryCue.toMs - primaryCue.fromMs) / 4)))
  const startIdx = findCueIndexAt(secondaryCues, startProbe)
  return startIdx >= 0 ? (secondaryCues[startIdx]?.text ?? '') : ''
}

function findFirstEndMarker(
  endMarkers: readonly number[],
  afterMs: number,
  beforeOrEqualMs?: number,
): number | undefined {
  let lo = 0
  let hi = endMarkers.length
  while (lo < hi) {
    const mid = (lo + hi) >>> 1
    if (endMarkers[mid]! <= afterMs) lo = mid + 1
    else hi = mid
  }
  if (lo >= endMarkers.length) return undefined
  const candidate = endMarkers[lo]!
  if (beforeOrEqualMs !== undefined && candidate > beforeOrEqualMs) return undefined
  return candidate
}

export function parseLrc(raw: string, durationMs?: number): ParsedExternalSubtitle {
  assertSubtitleSize(raw)
  const normalized = normalizeText(raw)
  if (!normalized.trim()) {
    throw new SubtitleParseError('SUBTITLE_EMPTY', '字幕文件内容为空')
  }

  let title: string | undefined
  let globalOffsetMs = 0
  let sawValidTimestamp = false

  interface RawTimedEntry {
    rawMs: number
    text: string
    sourceOrder: number
  }
  const rawEntries: RawTimedEntry[] = []
  let sourceOrder = 0

  for (const line of normalized.split('\n')) {
    const trimmed = line.trim()
    if (!trimmed) continue

    const titleMatch = LRC_META_TITLE_RE.exec(trimmed)
    if (titleMatch) {
      const value = titleMatch[1]?.trim()
      if (value) title = value
      continue
    }

    const offsetMatch = LRC_META_OFFSET_RE.exec(trimmed)
    if (offsetMatch) {
      const parsed = Number.parseInt(offsetMatch[1] ?? '0', 10)
      if (Number.isFinite(parsed)) {
        globalOffsetMs = Math.max(-LRC_OFFSET_LIMIT_MS, Math.min(LRC_OFFSET_LIMIT_MS, parsed))
      }
      continue
    }

    LRC_TIMESTAMP_RE.lastIndex = 0
    const timestamps: number[] = []
    let match: RegExpExecArray | null
    while ((match = LRC_TIMESTAMP_RE.exec(trimmed)) !== null) {
      const minutes = Number.parseInt(match[1] ?? '0', 10)
      const seconds = Number.parseInt(match[2] ?? '0', 10)
      if (!Number.isFinite(minutes) || !Number.isFinite(seconds) || seconds >= 60) continue
      const frac = match[3]
      const millis = frac ? Number.parseInt(frac.padEnd(3, '0').slice(0, 3), 10) : 0
      timestamps.push(minutes * 60_000 + seconds * 1_000 + millis)
    }

    if (timestamps.length === 0) continue
    sawValidTimestamp = true

    const body = trimmed
      .replace(LRC_TIMESTAMP_RE, '')
      .replace(LRC_INLINE_WORD_TAG_RE, '')
      .trim()

    for (const rawMs of timestamps) {
      rawEntries.push({ rawMs, text: body, sourceOrder: sourceOrder++ })
    }
  }

  if (!sawValidTimestamp) {
    throw new SubtitleParseError('SUBTITLE_INVALID_FORMAT', '未找到有效的 LRC 时间轴')
  }

  const shifted = rawEntries
    .map((entry) => ({
      fromMs: Math.max(0, entry.rawMs - globalOffsetMs),
      text: entry.text,
      sourceOrder: entry.sourceOrder,
    }))
    .sort((a, b) => a.fromMs - b.fromMs || a.sourceOrder - b.sourceOrder)

  const endMarkers: number[] = []
  const lyricEntries: Array<{ fromMs: number; text: string }> = []
  for (const entry of shifted) {
    if (!entry.text) {
      endMarkers.push(entry.fromMs)
    } else {
      lyricEntries.push({ fromMs: entry.fromMs, text: entry.text })
    }
  }

  if (lyricEntries.length === 0) {
    throw new SubtitleParseError('SUBTITLE_EMPTY', '字幕文件中没有有效歌词内容')
  }

  interface LyricCluster {
    fromMs: number
    primaryText: string
    secondaryParts: string[]
  }
  const clusters: LyricCluster[] = []
  for (const entry of lyricEntries) {
    const prev = clusters[clusters.length - 1]
    if (prev && entry.fromMs - prev.fromMs <= BILINGUAL_MERGE_TOLERANCE_MS) {
      prev.secondaryParts.push(entry.text)
    } else {
      if (clusters.length >= MAX_SUBTITLE_LINES) break
      clusters.push({
        fromMs: entry.fromMs,
        primaryText: entry.text,
        secondaryParts: [],
      })
    }
  }

  const cues: SubtitleCue[] = []
  const secondaryCues: SubtitleCue[] = []
  const validDuration =
    durationMs !== undefined && Number.isFinite(durationMs) && durationMs > 0
      ? Math.round(durationMs)
      : undefined

  for (let i = 0; i < clusters.length; i++) {
    const cluster = clusters[i]!
    const nextStart = i + 1 < clusters.length ? clusters[i + 1]!.fromMs : undefined
    const explicitEnd = findFirstEndMarker(endMarkers, cluster.fromMs, nextStart)

    let rawTo: number
    if (explicitEnd !== undefined) {
      rawTo = explicitEnd
    } else if (nextStart !== undefined) {
      rawTo = nextStart
    } else if (validDuration !== undefined && validDuration > cluster.fromMs) {
      rawTo = Math.min(validDuration, cluster.fromMs + DEFAULT_LAST_CUE_DURATION_MS)
    } else {
      rawTo = cluster.fromMs + DEFAULT_LAST_CUE_DURATION_MS
    }

    const toMs = Math.max(cluster.fromMs + MIN_CUE_DURATION_MS, rawTo)
    cues.push({
      index: cues.length,
      fromMs: cluster.fromMs,
      toMs,
      text: cluster.primaryText,
    })

    if (cluster.secondaryParts.length > 0) {
      secondaryCues.push({
        index: secondaryCues.length,
        fromMs: cluster.fromMs,
        toMs,
        text: cluster.secondaryParts.join(' / '),
      })
    }
  }

  return {
    format: 'lrc',
    ...(title ? { title } : {}),
    cues,
    secondaryCues,
  }
}

export function parseSrt(raw: string): ParsedExternalSubtitle {
  assertSubtitleSize(raw)
  const normalized = normalizeText(raw)
  if (!normalized.trim()) {
    throw new SubtitleParseError('SUBTITLE_EMPTY', '字幕文件内容为空')
  }

  const blocks = normalized.trim().split(/\n{2,}/)
  let sawTimingLine = false
  const parsedCues: Array<{ fromMs: number; toMs: number; text: string }> = []

  for (const block of blocks) {
    const lines = block.split('\n').map((line) => line.trimEnd())
    let timingLineIdx = -1
    let match: RegExpExecArray | null = null

    for (let i = 0; i < Math.min(lines.length, 3); i++) {
      const m = SRT_TIMING_RE.exec(lines[i]!.trim())
      if (m) {
        timingLineIdx = i
        match = m
        break
      }
    }

    if (!match || timingLineIdx < 0) continue
    const h1 = Number.parseInt(match[1] ?? '0', 10)
    const m1 = Number.parseInt(match[2] ?? '0', 10)
    const s1 = Number.parseInt(match[3] ?? '0', 10)
    const ms1 = Number.parseInt(match[4] ?? '0', 10)
    const h2 = Number.parseInt(match[5] ?? '0', 10)
    const m2 = Number.parseInt(match[6] ?? '0', 10)
    const s2 = Number.parseInt(match[7] ?? '0', 10)
    const ms2 = Number.parseInt(match[8] ?? '0', 10)

    if (m1 >= 60 || s1 >= 60 || m2 >= 60 || s2 >= 60) continue
    const fromMs = ((h1 * 60 + m1) * 60 + s1) * 1_000 + ms1
    const rawToMs = ((h2 * 60 + m2) * 60 + s2) * 1_000 + ms2
    if (rawToMs < fromMs) continue

    sawTimingLine = true
    const text = sanitizeSrtText(lines.slice(timingLineIdx + 1))
    if (!text) continue

    parsedCues.push({
      fromMs,
      toMs: Math.max(fromMs + MIN_CUE_DURATION_MS, rawToMs),
      text,
    })
  }

  if (!sawTimingLine) {
    throw new SubtitleParseError('SUBTITLE_INVALID_FORMAT', '未找到有效的 SRT 时间轴')
  }
  if (parsedCues.length === 0) {
    throw new SubtitleParseError('SUBTITLE_EMPTY', '字幕文件中没有有效歌词内容')
  }

  parsedCues.sort((a, b) => a.fromMs - b.fromMs || a.toMs - b.toMs)
  const limited = parsedCues.slice(0, MAX_SUBTITLE_LINES)
  const cues: SubtitleCue[] = limited.map((item, index) => ({
    index,
    fromMs: item.fromMs,
    toMs: item.toMs,
    text: item.text,
  }))

  return {
    format: 'srt',
    cues,
    secondaryCues: [],
  }
}

export function parseSubtitleFile(
  content: string,
  filename?: string,
  durationMs?: number,
): ParsedExternalSubtitle {
  assertSubtitleSize(content)
  const normalized = normalizeText(content)
  if (!normalized.trim()) {
    throw new SubtitleParseError('SUBTITLE_EMPTY', '字幕文件内容为空')
  }

  const lowerName = filename?.trim().toLowerCase() ?? ''
  if (lowerName.endsWith('.srt')) {
    return parseSrt(content)
  }
  if (lowerName.endsWith('.lrc')) {
    return parseLrc(content, durationMs)
  }

  if (SRT_HAS_TIMING_RE.test(normalized)) {
    return parseSrt(content)
  }
  if (LRC_HAS_TIMESTAMP_RE.test(normalized)) {
    return parseLrc(content, durationMs)
  }

  throw new SubtitleParseError('SUBTITLE_INVALID_FORMAT', '无法识别的字幕格式，仅支持 .lrc 与 .srt')
}

function sanitizeMetaValue(value: string | undefined): string {
  if (!value) return ''
  return value.replace(/[\r\n\]]+/g, ' ').trim()
}

function formatLrcTimestamp(ms: number): string {
  const clamped = Math.max(0, Math.round(ms))
  const totalCentis = Math.round(clamped / 10)
  const minutes = Math.floor(totalCentis / 6_000)
  const seconds = Math.floor((totalCentis % 6_000) / 100)
  const centis = totalCentis % 100
  return `[${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}.${String(centis).padStart(2, '0')}]`
}

function flattenLineText(text: string): string {
  return text.replace(/\r\n?|\n/g, ' ').trim()
}

export function formatCuesToLrc(
  cues: readonly SubtitleCue[],
  options: FormatLrcOptions = {},
): string {
  const lines: string[] = []
  const title = sanitizeMetaValue(options.title)
  const creator = sanitizeMetaValue(options.creator)
  if (title) lines.push(`[ti:${title}]`)
  if (creator) lines.push(`[ar:${creator}]`)

  const offsetMs = Number.isFinite(options.offsetMs) ? options.offsetMs! : 0
  const secondaryCues = options.secondaryCues ?? []

  for (const cue of cues) {
    const primaryText = flattenLineText(cue.text)
    if (!primaryText) continue
    const tag = formatLrcTimestamp(cue.fromMs + offsetMs)
    lines.push(`${tag}${primaryText}`)

    if (secondaryCues.length > 0) {
      const secondaryRaw = findPairedSecondaryText(secondaryCues, cue)
      const secondaryText = flattenLineText(secondaryRaw)
      if (secondaryText) {
        lines.push(`${tag}${secondaryText}`)
      }
    }
  }

  return lines.join('\n')
}
