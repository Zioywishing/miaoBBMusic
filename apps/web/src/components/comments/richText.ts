export interface CommentEmoteInfo {
  text: string
  url: string
}

export type CommentSegment =
  | { type: 'text'; text: string }
  | { type: 'emote'; text: string; url: string }
  | { type: 'mention'; text: string; name: string }
  | { type: 'timestamp'; text: string; ms: number }

const URL_PREFIX = /^https?:\/\/[^\s\u3000]+/i
const THREE_PART_TIMESTAMP = /^(\d{1,2})[:：](\d{2})[:：](\d{2})/
const TWO_PART_TIMESTAMP = /^(\d{1,3})[:：](\d{2})/
const MENTION_BODY = /^[^\s\u3000:：,，.。!！?？;；()（）[\]【】<>《》"'“”‘’/\\|@#$%^&*+=~`]+/
const ASCII_WORD_CHAR = /[A-Za-z0-9_]/
const TIMESTAMP_BLOCKED_BEFORE = /[0-9A-Za-z./]/
const TIMESTAMP_BLOCKED_AFTER = /[0-9A-Za-z.]/
const COLON_CHAR = /[:：]/
const DIGIT_CHAR = /[0-9]/

function pushText(segments: CommentSegment[], text: string): void {
  if (!text) return
  const last = segments[segments.length - 1]
  if (last && last.type === 'text') {
    last.text += text
  } else {
    segments.push({ type: 'text', text })
  }
}

function isValidTimestampStart(content: string, pos: number): boolean {
  if (pos === 0) return true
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
): { rawLength: number; text: string; url: string } | null {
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
          return {
            rawLength: token.length,
            text: info.text || token,
            url: info.url,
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
  emotes?: Record<string, CommentEmoteInfo>,
): CommentSegment[] {
  if (!content) return []

  const segments: CommentSegment[] = []
  let pos = 0

  while (pos < content.length) {
    const ch = content[pos]!

    // Preserve URLs verbatim so ports, path numbers, and @handles inside URLs are never misparsed
    if (ch === 'h' || ch === 'H') {
      const urlMatch = URL_PREFIX.exec(content.slice(pos))
      if (urlMatch) {
        pushText(segments, urlMatch[0])
        pos += urlMatch[0].length
        continue
      }
    }

    if (ch === '[') {
      const emote = matchEmote(content, pos, emotes)
      if (emote) {
        segments.push({ type: 'emote', text: emote.text, url: emote.url })
        pos += emote.rawLength
        continue
      }
    }

    if (ch === '@') {
      const mention = matchMention(content, pos)
      if (mention) {
        segments.push({ type: 'mention', text: mention.text, name: mention.name })
        pos += mention.text.length
        continue
      }
    }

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
