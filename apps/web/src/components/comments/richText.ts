export interface CommentEmoteInfo {
  text: string
  url: string
  size?: 1 | 2
}

export type CommentSegment =
  | { type: 'text'; text: string }
  | { type: 'emote'; text: string; url: string; size?: 1 | 2 }
  | { type: 'mention'; text: string; name: string }
  | { type: 'timestamp'; text: string; ms: number }
  | { type: 'videoRef'; text: string; videoId: string }
  | { type: 'link'; text: string; href: string }

export interface ParseRichTextOptions {
  emotes?: Record<string, CommentEmoteInfo>
  allowLinks?: boolean
  allowVideoRefs?: boolean
}

const URL_PREFIX = /^https?:\/\/[^\s\u3000-\u303F\u4E00-\u9FFF\uFF00-\uFFEF<>"'“”‘’]+/i
const TRAILING_PUNCT_RE = /[.,;:!?\]】》」』，。；：！？]+$/
const BILI_HOST_RE = /^(?:www\.|m\.)?bilibili\.com$/i
const BILI_VIDEO_PATH_RE = /^\/video\/(BV1[0-9A-Za-z]{9}|av[1-9]\d{3,11})(?:\/|$)/i
const BILI_BANGUMI_PATH_RE = /^\/bangumi\/play\/(ep[1-9]\d*|ss[1-9]\d*)(?:\/|$)/i
const STANDALONE_BV_RE = /^(BV1[0-9A-Za-z]{9})(?![0-9A-Za-z_])/
const STANDALONE_AV_RE = /^(av[1-9]\d{3,11})(?![0-9A-Za-z_])/i
const THREE_PART_TIMESTAMP = /^(\d{1,2})[:：](\d{2})[:：](\d{2})/
const TWO_PART_TIMESTAMP = /^(\d{1,3})[:：](\d{2})/
const MENTION_BODY = /^[^\s\u3000@:：,，.。!！?？;；()（）\[\]【】<>"']+/
const ASCII_WORD_CHAR = /[A-Za-z0-9_]/
const TIMESTAMP_BLOCKED_BEFORE = /[A-Za-z0-9_.\/]/
const TIMESTAMP_BLOCKED_AFTER = /[A-Za-z0-9_.]/
const COLON_CHAR = /[:：]/
const DIGIT_CHAR = /\d/

function pushText(segments: CommentSegment[], text: string) {
  if (!text) return
  const last = segments[segments.length - 1]
  if (last && last.type === 'text') {
    last.text += text
  } else {
    segments.push({ type: 'text', text })
  }
}

function isParseOptions(
  input?: Record<string, CommentEmoteInfo> | ParseRichTextOptions,
): input is ParseRichTextOptions {
  if (!input || typeof input !== 'object') return false
  return 'allowLinks' in input || 'allowVideoRefs' in input || 'emotes' in input
}

function trimUrlCandidate(raw: string): string {
  let candidate = raw
  while (candidate.length > 0) {
    const trimmed = candidate.replace(TRAILING_PUNCT_RE, '')
    if (trimmed !== candidate) {
      candidate = trimmed
      continue
    }
    if (candidate.endsWith(')')) {
      const opens = (candidate.match(/\(/g) ?? []).length
      const closes = (candidate.match(/\)/g) ?? []).length
      if (closes > opens) {
        candidate = candidate.slice(0, -1)
        continue
      }
    }
    break
  }
  return candidate
}

function normalizeBilibiliId(raw: string): string {
  if (/^bv/i.test(raw)) {
    return `BV${raw.slice(2)}`
  }
  return raw.toLowerCase()
}

function matchUrl(
  content: string,
  pos: number,
  allowLinks: boolean,
  allowVideoRefs: boolean,
): { rawLength: number; segment: CommentSegment } | null {
  if (pos > 0 && ASCII_WORD_CHAR.test(content[pos - 1]!)) return null
  const match = URL_PREFIX.exec(content.slice(pos))
  if (!match) return null
  const candidate = trimUrlCandidate(match[0])
  if (!candidate) return null

  let parsed: URL
  try {
    parsed = new URL(candidate)
  } catch {
    return { rawLength: candidate.length, segment: { type: 'text', text: candidate } }
  }

  if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') {
    return { rawLength: candidate.length, segment: { type: 'text', text: candidate } }
  }

  if (allowVideoRefs && BILI_HOST_RE.test(parsed.hostname)) {
    const videoMatch = BILI_VIDEO_PATH_RE.exec(parsed.pathname)
    if (videoMatch && videoMatch[1]) {
      const videoId = normalizeBilibiliId(videoMatch[1])
      return {
        rawLength: candidate.length,
        segment: { type: 'videoRef', text: videoId, videoId },
      }
    }
    const bangumiMatch = BILI_BANGUMI_PATH_RE.exec(parsed.pathname)
    if (bangumiMatch && bangumiMatch[1]) {
      const videoId = normalizeBilibiliId(bangumiMatch[1])
      return {
        rawLength: candidate.length,
        segment: { type: 'videoRef', text: videoId, videoId },
      }
    }
  }

  if (allowLinks) {
    return {
      rawLength: candidate.length,
      segment: { type: 'link', text: candidate, href: parsed.href },
    }
  }

  return { rawLength: candidate.length, segment: { type: 'text', text: candidate } }
}

function matchVideoRef(content: string, pos: number): { text: string; videoId: string } | null {
  if (pos > 0 && ASCII_WORD_CHAR.test(content[pos - 1]!)) return null
  const slice = content.slice(pos)
  const bv = STANDALONE_BV_RE.exec(slice)
  if (bv && bv[1]) {
    return { text: bv[1], videoId: bv[1] }
  }
  const av = STANDALONE_AV_RE.exec(slice)
  if (av && av[1]) {
    return { text: av[1], videoId: av[1].toLowerCase() }
  }
  return null
}

function isValidTimestampStart(content: string, pos: number): boolean {
  if (pos <= 0) return true
  const prev = content[pos - 1]!
  if (TIMESTAMP_BLOCKED_BEFORE.test(prev)) return false
  if (COLON_CHAR.test(prev) && pos >= 2 && DIGIT_CHAR.test(content[pos - 2]!)) return false
  return true
}

function isValidTimestampEnd(content: string, end: number): boolean {
  if (end >= content.length) return true
  const next = content[end]!
  if (TIMESTAMP_BLOCKED_AFTER.test(next)) return false
  if (COLON_CHAR.test(next) && end + 1 < content.length && DIGIT_CHAR.test(content[end + 1]!)) return false
  return true
}

function matchTimestamp(content: string, pos: number): { text: string; ms: number } | null {
  if (!isValidTimestampStart(content, pos)) return null
  const slice = content.slice(pos)

  const hms = THREE_PART_TIMESTAMP.exec(slice)
  if (hms) {
    const end = pos + hms[0].length
    if (!isValidTimestampEnd(content, end)) return null
    const hours = Number(hms[1])
    const minutes = Number(hms[2])
    const seconds = Number(hms[3])
    if (minutes >= 60 || seconds >= 60) return null
    return {
      text: hms[0],
      ms: (hours * 3600 + minutes * 60 + seconds) * 1000,
    }
  }

  const msMatch = TWO_PART_TIMESTAMP.exec(slice)
  if (msMatch) {
    const end = pos + msMatch[0].length
    if (!isValidTimestampEnd(content, end)) return null
    const minutes = Number(msMatch[1])
    const seconds = Number(msMatch[2])
    if (seconds >= 60) return null
    return {
      text: msMatch[0],
      ms: (minutes * 60 + seconds) * 1000,
    }
  }

  return null
}

function matchEmote(
  content: string,
  pos: number,
  emotes?: Record<string, CommentEmoteInfo>,
): { rawLength: number; text: string; url: string; size?: 1 | 2 } | null {
  if (!emotes || content[pos] !== '[') return null
  let end = pos + 1
  while (end < content.length) {
    const ch = content[end]!
    if (ch === '[' || ch === '\n' || ch === '\r') return null
    if (ch === ']') {
      const token = content.slice(pos, end + 1)
      if (Object.prototype.hasOwnProperty.call(emotes, token)) {
        const info = emotes[token]
        if (info && typeof info.url === 'string' && info.url.length > 0) {
          const size: 1 | 2 | undefined = info.size === 2 ? 2 : info.size === 1 ? 1 : undefined
          return {
            rawLength: token.length,
            text: info.text || token,
            url: info.url,
            ...(size !== undefined ? { size } : {}),
          }
        }
      }
      return null
    }
    end += 1
  }
  return null
}

function matchMention(content: string, pos: number): { text: string; name: string } | null {
  if (content[pos] !== '@') return null
  if (pos > 0 && ASCII_WORD_CHAR.test(content[pos - 1]!)) return null
  const body = MENTION_BODY.exec(content.slice(pos + 1))
  if (!body || !body[0]) return null
  return {
    text: `@${body[0]}`,
    name: body[0],
  }
}

export function parseCommentRichText(
  content: string,
  emotesOrOptions?: Record<string, CommentEmoteInfo> | ParseRichTextOptions,
): CommentSegment[] {
  if (!content) return []

  const options = isParseOptions(emotesOrOptions)
    ? emotesOrOptions
    : { emotes: emotesOrOptions }
  const emotes = options.emotes
  const allowLinks = options.allowLinks === true
  const allowVideoRefs = options.allowVideoRefs !== false

  const segments: CommentSegment[] = []
  let pos = 0

  while (pos < content.length) {
    const ch = content[pos]!

    // 1. URL-first precedence: upgrades bilibili.com/video/BV|av to videoRef, safely links https/http when allowLinks=true
    if (ch === 'h' || ch === 'H') {
      const urlHit = matchUrl(content, pos, allowLinks, allowVideoRefs)
      if (urlHit) {
        if (urlHit.segment.type === 'text') {
          pushText(segments, urlHit.segment.text)
        } else {
          segments.push(urlHit.segment)
        }
        pos += urlHit.rawLength
        continue
      }
    }

    // 2. Emote
    if (ch === '[') {
      const emote = matchEmote(content, pos, emotes)
      if (emote) {
        segments.push({
          type: 'emote',
          text: emote.text,
          url: emote.url,
          ...(emote.size !== undefined ? { size: emote.size } : {}),
        })
        pos += emote.rawLength
        continue
      }
    }

    // 3. Standalone BV / av video reference (word-boundary guarded!)
    if (allowVideoRefs && (ch === 'B' || ch === 'a' || ch === 'A')) {
      const refHit = matchVideoRef(content, pos)
      if (refHit) {
        segments.push({ type: 'videoRef', text: refHit.text, videoId: refHit.videoId })
        pos += refHit.text.length
        continue
      }
    }

    // 4. @mention
    if (ch === '@') {
      const mention = matchMention(content, pos)
      if (mention) {
        segments.push({ type: 'mention', text: mention.text, name: mention.name })
        pos += mention.text.length
        continue
      }
    }

    // 5. Timestamp
    if (DIGIT_CHAR.test(ch)) {
      const timestamp = matchTimestamp(content, pos)
      if (timestamp) {
        segments.push({ type: 'timestamp', text: timestamp.text, ms: timestamp.ms })
        pos += timestamp.text.length
        continue
      }
    }

    pushText(segments, ch)
    pos += 1
  }

  return segments
}
