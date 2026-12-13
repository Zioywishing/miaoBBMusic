import type { ResolvedShortLink } from '@/types/app'

export interface ParsedBilibiliVideoInput {
  videoId: string
  idKind: 'bvid' | 'aid' | 'ep' | 'ss'
  partNumber: number | null
  startSeconds: number | null
  label: string
  isUrl: boolean
}

const BARE_BV_RE = /^BV1[0-9A-Za-z]{9,11}$/
const BARE_AV_RE = /^av([1-9]\d*)$/i
const BARE_EP_RE = /^ep([1-9]\d*)$/i
const BARE_SS_RE = /^ss([1-9]\d*)$/i
const URL_IN_TEXT_RE = /https?:\/\/(?:(?:www|m)\.)?bilibili\.com\/video\/(BV1[0-9A-Za-z]{9,11}|av[1-9]\d*)(?:\/)?(?:\?[^\s#]*)?(?:#[^\s#]*)?/i
const SCHEMELESS_URL_RE = /^(?:(?:www|m)\.)?bilibili\.com\/video\/(BV1[0-9A-Za-z]{9,11}|av[1-9]\d*)(?:\/)?(?:\?[^\s#]*)?(?:#[^\s#]*)?$/i
const BANGUMI_URL_IN_TEXT_RE = /https?:\/\/(?:(?:www|m)\.)?bilibili\.com\/bangumi\/play\/(ep[1-9]\d*|ss[1-9]\d*)(?:\/)?(?:\?[^\s#]*)?(?:#[^\s#]*)?/i
const BANGUMI_SCHEMELESS_URL_RE = /^(?:(?:www|m)\.)?bilibili\.com\/bangumi\/play\/(ep[1-9]\d*|ss[1-9]\d*)(?:\/)?(?:\?[^\s#]*)?(?:#[^\s#]*)?$/i
const HMS_RE = /^(?:(\d+)h)?(?:(\d+)m)?(?:(\d+(?:\.\d+)?)s?)?$/i
const CLOCK_RE = /^(\d+):(\d{1,2})(?::(\d{1,2}))?$/

export function parsePgcEpId(raw: string | null | undefined): number | null {
  if (!raw) return null
  const match = BARE_EP_RE.exec(raw.trim())
  if (!match) return null
  const epId = Number.parseInt(match[1]!, 10)
  return Number.isSafeInteger(epId) && epId > 0 ? epId : null
}

export function formatTimestampClock(totalSeconds: number): string {
  const clamped = Math.max(0, Math.floor(Number.isFinite(totalSeconds) ? totalSeconds : 0))
  const hours = Math.floor(clamped / 3_600)
  const minutes = Math.floor((clamped % 3_600) / 60)
  const seconds = clamped % 60
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
  }
  return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
}

export function parseTimestampSeconds(raw: string | null | undefined): number | null {
  if (!raw) return null
  const text = raw.trim()
  if (!text) return null

  if (/^\d+(?:\.\d+)?$/.test(text)) {
    const val = Math.floor(Number(text))
    return Number.isFinite(val) && val >= 0 ? val : null
  }

  const clock = CLOCK_RE.exec(text)
  if (clock) {
    if (clock[3] !== undefined) {
      const h = Number(clock[1])
      const m = Number(clock[2])
      const s = Number(clock[3])
      return h * 3_600 + m * 60 + s
    }
    const m = Number(clock[1])
    const s = Number(clock[2])
    return m * 60 + s
  }

  const hms = HMS_RE.exec(text)
  if (hms && (hms[1] !== undefined || hms[2] !== undefined || hms[3] !== undefined)) {
    const hours = hms[1] ? Number(hms[1]) : 0
    const mins = hms[2] ? Number(hms[2]) : 0
    const secs = hms[3] ? Number(hms[3]) : 0
    const total = Math.floor(hours * 3_600 + mins * 60 + secs)
    return Number.isFinite(total) && total >= 0 ? total : null
  }

  return null
}

function normalizeId(rawId: string): { videoId: string; idKind: 'bvid' | 'aid' | 'ep' | 'ss' } {
  const lower = rawId.toLowerCase()
  if (lower.startsWith('av')) {
    return { videoId: `av${rawId.slice(2)}`, idKind: 'aid' }
  }
  if (lower.startsWith('ep')) {
    return { videoId: `ep${rawId.slice(2)}`, idKind: 'ep' }
  }
  if (lower.startsWith('ss')) {
    return { videoId: `ss${rawId.slice(2)}`, idKind: 'ss' }
  }
  return { videoId: rawId, idKind: 'bvid' }
}

function buildQuickJumpLabel(
  videoId: string,
  idKind: 'bvid' | 'aid' | 'ep' | 'ss',
  partNumber: number | null,
  startSeconds: number | null,
): string {
  const details: string[] = []
  if (partNumber !== null && partNumber > 1) {
    details.push(`P${partNumber}`)
  }
  if (startSeconds !== null && startSeconds > 0) {
    details.push(`跳至 ${formatTimestampClock(startSeconds)}`)
  }
  const verb = idKind === 'ep' || idKind === 'ss' ? '打开剧集' : '打开视频'
  if (!details.length) return `${verb} ${videoId}`
  return `${verb} ${videoId}（${details.join(' · ')}）`
}

export function parseBilibiliVideoInput(raw: string): ParsedBilibiliVideoInput | null {
  const trimmed = raw.trim()
  if (!trimmed) return null

  if (BARE_BV_RE.test(trimmed)) {
    return {
      videoId: trimmed,
      idKind: 'bvid',
      partNumber: null,
      startSeconds: null,
      label: buildQuickJumpLabel(trimmed, 'bvid', null, null),
      isUrl: false,
    }
  }

  const bareAv = BARE_AV_RE.exec(trimmed)
  if (bareAv) {
    const videoId = `av${bareAv[1]!}`
    return {
      videoId,
      idKind: 'aid',
      partNumber: null,
      startSeconds: null,
      label: buildQuickJumpLabel(videoId, 'aid', null, null),
      isUrl: false,
    }
  }

  const bareEp = BARE_EP_RE.exec(trimmed)
  if (bareEp) {
    const videoId = `ep${bareEp[1]!}`
    return {
      videoId,
      idKind: 'ep',
      partNumber: null,
      startSeconds: null,
      label: buildQuickJumpLabel(videoId, 'ep', null, null),
      isUrl: false,
    }
  }

  const bareSs = BARE_SS_RE.exec(trimmed)
  if (bareSs) {
    const videoId = `ss${bareSs[1]!}`
    return {
      videoId,
      idKind: 'ss',
      partNumber: null,
      startSeconds: null,
      label: buildQuickJumpLabel(videoId, 'ss', null, null),
      isUrl: false,
    }
  }

  let matchedUrl: string | null = null
  const inText = URL_IN_TEXT_RE.exec(trimmed) ?? BANGUMI_URL_IN_TEXT_RE.exec(trimmed)
  if (inText) {
    matchedUrl = inText[0]
  } else if (SCHEMELESS_URL_RE.test(trimmed) || BANGUMI_SCHEMELESS_URL_RE.test(trimmed)) {
    matchedUrl = `https://${trimmed}`
  }

  if (!matchedUrl) return null

  try {
    const parsed = new URL(matchedUrl)
    const host = parsed.hostname.toLowerCase()
    if (host !== 'bilibili.com' && host !== 'www.bilibili.com' && host !== 'm.bilibili.com') {
      return null
    }
    const videoMatch = /^\/video\/(BV1[0-9A-Za-z]{9,11}|av[1-9]\d*)(?:\/)?$/i.exec(parsed.pathname)
    const bangumiMatch = videoMatch
      ? null
      : /^\/bangumi\/play\/(ep[1-9]\d*|ss[1-9]\d*)(?:\/)?$/i.exec(parsed.pathname)
    const matchedId = videoMatch?.[1] ?? bangumiMatch?.[1] ?? null
    if (!matchedId) return null
    const { videoId, idKind } = normalizeId(matchedId)

    let partNumber: number | null = null
    if (idKind === 'bvid' || idKind === 'aid') {
      const rawP = parsed.searchParams.get('p')
      if (rawP !== null && /^[1-9]\d*$/.test(rawP.trim())) {
        partNumber = Number(rawP.trim())
      }
    }

    const rawT = parsed.searchParams.get('t')
    const startSeconds = parseTimestampSeconds(rawT)

    return {
      videoId,
      idKind,
      partNumber,
      startSeconds,
      label: buildQuickJumpLabel(videoId, idKind, partNumber, startSeconds),
      isUrl: true,
    }
  } catch {
    return null
  }
}

export function buildBilibiliShareUrl(
  videoId: string,
  partNumber?: number | null,
  seconds?: number | null,
  pgcEpId?: number | null,
): string {
  const id = videoId.trim()
  const epMatch = BARE_EP_RE.exec(id)
  const ssMatch = BARE_SS_RE.exec(id)
  const validPgcEpId =
    typeof pgcEpId === 'number' && Number.isFinite(pgcEpId) && Math.floor(pgcEpId) > 0
      ? Math.floor(pgcEpId)
      : null

  let base: string
  let isPgc = false
  if (validPgcEpId !== null) {
    base = `https://www.bilibili.com/bangumi/play/ep${validPgcEpId}`
    isPgc = true
  } else if (epMatch) {
    base = `https://www.bilibili.com/bangumi/play/ep${epMatch[1]!}`
    isPgc = true
  } else if (ssMatch) {
    base = `https://www.bilibili.com/bangumi/play/ss${ssMatch[1]!}`
    isPgc = true
  } else {
    base = `https://www.bilibili.com/video/${encodeURIComponent(id)}`
  }

  const params = new URLSearchParams()
  if (!isPgc && typeof partNumber === 'number' && Number.isFinite(partNumber) && Math.floor(partNumber) > 1) {
    params.set('p', String(Math.floor(partNumber)))
  }
  if (typeof seconds === 'number' && Number.isFinite(seconds) && Math.floor(seconds) > 0) {
    params.set('t', String(Math.floor(seconds)))
  }
  const query = params.toString()
  return query ? `${base}?${query}` : base
}

export function buildVideoJumpRoute(parsed: ParsedBilibiliVideoInput): {
  path: string
  query: Record<string, string>
} {
  const query: Record<string, string> = {}
  if (parsed.partNumber !== null && parsed.partNumber > 1) {
    query.p = String(parsed.partNumber)
  }
  if (parsed.startSeconds !== null && parsed.startSeconds > 0) {
    query.t = String(parsed.startSeconds)
  }
  return {
    path: `/video/${encodeURIComponent(parsed.videoId)}`,
    query,
  }
}

export interface ParsedBilibiliLiveInput {
  roomId: number
  label: string
  isUrl: boolean
}

const LIVE_URL_IN_TEXT_RE = /https?:\/\/live\.bilibili\.com\/(?:h5\/)?([1-9]\d*)(?:\/)?(?:\?[^\s#]*)?(?:#[^\s#]*)?/i
const SCHEMELESS_LIVE_URL_RE = /^live\.bilibili\.com\/(?:h5\/)?([1-9]\d*)(?:\/)?(?:\?[^\s#]*)?(?:#[^\s#]*)?$/i

export function parseBilibiliLiveInput(raw: string): ParsedBilibiliLiveInput | null {
  const trimmed = raw.trim()
  if (!trimmed) return null

  let matchedUrl: string | null = null
  const inText = LIVE_URL_IN_TEXT_RE.exec(trimmed)
  if (inText) {
    matchedUrl = inText[0]
  } else if (SCHEMELESS_LIVE_URL_RE.test(trimmed)) {
    matchedUrl = `https://${trimmed}`
  }

  if (!matchedUrl) return null

  try {
    const parsed = new URL(matchedUrl)
    if (parsed.hostname.toLowerCase() !== 'live.bilibili.com') return null
    const segMatch = /^\/(?:h5\/)?([1-9]\d*)(?:\/)?$/i.exec(parsed.pathname)
    if (!segMatch) return null
    const roomId = Number.parseInt(segMatch[1]!, 10)
    if (!Number.isSafeInteger(roomId) || roomId <= 0) return null
    return {
      roomId,
      label: `进入直播间 ${roomId}`,
      isUrl: true,
    }
  } catch {
    return null
  }
}

export function buildLiveRoomRoute(parsed: ParsedBilibiliLiveInput): { path: string } {
  return {
    path: `/live/${parsed.roomId}`,
  }
}

export interface ParsedBilibiliShortLink {
  url: string
  displayHostPath: string
  label: string
  isUrl: true
}

const ALLOWED_SHORT_LINK_HOSTS = new Set(['b23.tv', 'www.b23.tv', 'bili2233.cn'])
const HTTP_URL_CANDIDATE_RE = /https?:\/\/[^\s<>「」『』【】（）()]+/gi
const SCHEMELESS_SHORT_LINK_RE = /^(?:www\.)?(?:b23\.tv|bili2233\.cn)\/[0-9A-Za-z._~/-]+(?:\?[^\s#]*)?(?:#[^\s#]*)?$/i
const TRAILING_PROSE_PUNCT_RE = /[.,!?;:'"’”)\]】）》，。！？；]+$/

function validateShortLinkCandidate(candidate: string): ParsedBilibiliShortLink | null {
  const cleaned = candidate.replace(TRAILING_PROSE_PUNCT_RE, '')
  if (!cleaned) return null
  try {
    const parsed = new URL(cleaned)
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return null
    if (parsed.username || parsed.password) return null
    if (parsed.port && parsed.port !== '80' && parsed.port !== '443') return null
    const host = parsed.hostname.toLowerCase().replace(/\.$/, '')
    if (!ALLOWED_SHORT_LINK_HOSTS.has(host)) return null
    const cleanPath = parsed.pathname.replace(/\/+$/, '')
    if (!cleanPath || cleanPath === '/') return null
    const displayHost = host === 'www.b23.tv' ? 'b23.tv' : host
    const displayHostPath = `${displayHost}${cleanPath}`
    return {
      url: parsed.href,
      displayHostPath,
      label: `解析并打开 B 站短链 ${displayHostPath}`,
      isUrl: true,
    }
  } catch {
    return null
  }
}

export function parseBilibiliShortLinkInput(raw: string): ParsedBilibiliShortLink | null {
  const trimmed = raw.trim()
  if (!trimmed) return null

  HTTP_URL_CANDIDATE_RE.lastIndex = 0
  let match: RegExpExecArray | null
  while ((match = HTTP_URL_CANDIDATE_RE.exec(trimmed)) !== null) {
    const validated = validateShortLinkCandidate(match[0])
    if (validated) return validated
  }

  if (SCHEMELESS_SHORT_LINK_RE.test(trimmed)) {
    return validateShortLinkCandidate(`https://${trimmed}`)
  }

  return null
}

export const extractBilibiliShortLink = parseBilibiliShortLinkInput

export function buildResolvedLinkRoute(resolved: ResolvedShortLink): {
  path: string
  query?: Record<string, string>
} | null {
  const query: Record<string, string> = {}
  if (typeof resolved.startSeconds === 'number' && Number.isFinite(resolved.startSeconds) && Math.floor(resolved.startSeconds) > 0) {
    query.t = String(Math.floor(resolved.startSeconds))
  }

  if (resolved.targetKind === 'video') {
    const videoId = resolved.videoId?.trim()
    if (!videoId) return null
    if (typeof resolved.page === 'number' && Number.isFinite(resolved.page) && Math.floor(resolved.page) > 1) {
      query.p = String(Math.floor(resolved.page))
    }
    return Object.keys(query).length ? { path: `/video/${encodeURIComponent(videoId)}`, query } : { path: `/video/${encodeURIComponent(videoId)}` }
  }

  if (resolved.targetKind === 'pgc') {
    const epId = typeof resolved.epId === 'number' && Number.isSafeInteger(resolved.epId) && resolved.epId > 0 ? resolved.epId : null
    const seasonId = typeof resolved.seasonId === 'number' && Number.isSafeInteger(resolved.seasonId) && resolved.seasonId > 0 ? resolved.seasonId : null
    const pgcId = epId ? `ep${epId}` : seasonId ? `ss${seasonId}` : ''
    if (!pgcId) return null
    return Object.keys(query).length ? { path: `/video/${pgcId}`, query } : { path: `/video/${pgcId}` }
  }

  if (resolved.targetKind === 'live') {
    const roomId = typeof resolved.roomId === 'number' && Number.isSafeInteger(resolved.roomId) && resolved.roomId > 0 ? resolved.roomId : null
    if (!roomId) return null
    return { path: `/live/${roomId}` }
  }

  if (resolved.targetKind === 'space') {
    const mid = resolved.mid?.trim()
    if (!mid) return null
    return { path: `/space/${encodeURIComponent(mid)}` }
  }

  return null
}
