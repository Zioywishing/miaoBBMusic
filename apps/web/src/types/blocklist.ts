export const MAX_BLOCKED_KEYWORDS = 200
export const MAX_BLOCKED_UPS = 200
export const MAX_BLOCKLIST_PATTERN_LEN = 80

export interface BlockedKeywordRule {
  id: string
  pattern: string
  isRegex: boolean
  createdAt: number
}

export interface BlockedUpRule {
  mid: string
  name: string
  createdAt: number
}

export interface ContentBlocklist {
  keywords: BlockedKeywordRule[]
  ups: BlockedUpRule[]
}

export interface CompiledBlocklist {
  upMidSet: ReadonlySet<string>
  substrings: readonly string[]
  regexes: readonly RegExp[]
}

export type BlocklistValidationResult =
  | { ok: true }
  | { ok: false; reason: string }
