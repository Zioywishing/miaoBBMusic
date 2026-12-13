import {
  MAX_BLOCKLIST_PATTERN_LEN,
  type BlocklistValidationResult,
  type CompiledBlocklist,
  type ContentBlocklist,
} from '@/types/blocklist'

const MAX_QUANTIFIER_REPEAT = 100

interface GroupFrame {
  hasQuantifier: boolean
  hasAlternation: boolean
}

function isQuantifierChar(ch: string | undefined): boolean {
  return ch === '+' || ch === '*' || ch === '?' || ch === '{'
}

function readBracedQuantifier(pattern: string, start: number): { end: number; maxRepeat: number } | null {
  if (pattern[start] !== '{') return null
  let i = start + 1
  let minDigits = ''
  while (i < pattern.length && pattern[i]! >= '0' && pattern[i]! <= '9') {
    minDigits += pattern[i]!
    i += 1
  }
  if (!minDigits) return null
  let maxDigits = minDigits
  if (pattern[i] === ',') {
    i += 1
    maxDigits = ''
    while (i < pattern.length && pattern[i]! >= '0' && pattern[i]! <= '9') {
      maxDigits += pattern[i]!
      i += 1
    }
  }
  if (pattern[i] !== '}') return null
  const minVal = Number(minDigits)
  const maxVal = maxDigits ? Number(maxDigits) : minVal
  return { end: i, maxRepeat: Math.max(minVal, maxVal) }
}

/**
 * ReDoS-safe pattern validator mirroring native Rust `validate_regex_pattern`.
 * - Rejects empty patterns or patterns longer than 80 characters.
 * - For regex mode, rejects backreferences (\1-\9), lookarounds ((?=, (?!, (?<=, (?<!),
 *   adjacent/stacked quantifiers, excessive braced repeats, and nested quantifiers on
 *   groups containing quantifiers or alternations (e.g. `(a+)+`, `(a|aa)+`, `([a-z]+)*`).
 */
export function validateBlocklistPattern(pattern: string, isRegex: boolean): BlocklistValidationResult {
  const trimmed = typeof pattern === 'string' ? pattern.trim() : ''
  if (!trimmed) {
    return { ok: false, reason: '请输入屏蔽词' }
  }
  if ([...trimmed].length > MAX_BLOCKLIST_PATTERN_LEN) {
    return { ok: false, reason: `屏蔽词长度不能超过 ${MAX_BLOCKLIST_PATTERN_LEN} 个字符` }
  }
  if (!isRegex) {
    return { ok: true }
  }

  let inCharClass = false
  let prevWasQuantifier = false
  let prevWasGroupStart = false
  const stack: GroupFrame[] = [{ hasQuantifier: false, hasAlternation: false }]

  for (let i = 0; i < trimmed.length; i += 1) {
    const ch = trimmed[i]!

    if (ch === '\\') {
      const next = trimmed[i + 1]
      if (next === undefined) {
        return { ok: false, reason: '正则表达式结尾缺少转义字符' }
      }
      if (!inCharClass && next >= '1' && next <= '9') {
        return { ok: false, reason: '正则表达式不支持反向引用' }
      }
      i += 1
      prevWasQuantifier = false
      prevWasGroupStart = false
      continue
    }

    if (inCharClass) {
      if (ch === ']') {
        inCharClass = false
        prevWasQuantifier = false
        prevWasGroupStart = false
      }
      continue
    }

    if (ch === '[') {
      inCharClass = true
      prevWasQuantifier = false
      prevWasGroupStart = false
      continue
    }

    if (ch === '(') {
      if (trimmed[i + 1] === '?') {
        const c2 = trimmed[i + 2]
        const c3 = trimmed[i + 3]
        if (c2 === '=' || c2 === '!' || (c2 === '<' && (c3 === '=' || c3 === '!'))) {
          return { ok: false, reason: '正则表达式不支持环视断言（lookaround）' }
        }
        if (c2 === ':') {
          i += 2
        }
      }
      stack.push({ hasQuantifier: false, hasAlternation: false })
      prevWasQuantifier = false
      prevWasGroupStart = true
      continue
    }

    if (ch === ')') {
      if (stack.length <= 1) {
        return { ok: false, reason: '正则表达式括号不匹配' }
      }
      const popped = stack.pop()!
      const parent = stack[stack.length - 1]!
      const next = trimmed[i + 1]
      const nextIsRepeatingQuantifier = next === '+' || next === '*' || (next === '{' && readBracedQuantifier(trimmed, i + 1) !== null)

      if (nextIsRepeatingQuantifier && (popped.hasQuantifier || popped.hasAlternation)) {
        return { ok: false, reason: '正则表达式包含存在回溯风险的嵌套量词' }
      }
      if (popped.hasQuantifier || nextIsRepeatingQuantifier) {
        parent.hasQuantifier = true
      }
      prevWasQuantifier = false
      prevWasGroupStart = false
      continue
    }

    if (ch === '|') {
      stack[stack.length - 1]!.hasAlternation = true
      prevWasQuantifier = false
      prevWasGroupStart = false
      continue
    }

    if (ch === '+' || ch === '*' || ch === '?') {
      if (prevWasGroupStart) {
        return { ok: false, reason: '正则表达式量词缺少作用目标' }
      }
      if (prevWasQuantifier) {
        // Allow single lazy '?' after '+', '*', or '}' ONLY when NOT itself followed by another quantifier;
        // reject stacked quantifiers like ++, *+, +*, **, ??, }+, }*, or lazy followed by quantifier.
        const isLazyModifier = ch === '?' && trimmed[i - 1] !== '?' && !isQuantifierChar(trimmed[i + 1])
        if (!isLazyModifier) {
          return { ok: false, reason: '正则表达式包含嵌套或连续量词' }
        }
      } else if (ch === '+' || ch === '*') {
        stack[stack.length - 1]!.hasQuantifier = true
      }
      prevWasQuantifier = true
      prevWasGroupStart = false
      continue
    }

    if (ch === '{') {
      const braced = readBracedQuantifier(trimmed, i)
      if (braced) {
        if (prevWasGroupStart) {
          return { ok: false, reason: '正则表达式量词缺少作用目标' }
        }
        if (prevWasQuantifier) {
          return { ok: false, reason: '正则表达式包含嵌套或连续量词' }
        }
        if (braced.maxRepeat > MAX_QUANTIFIER_REPEAT) {
          return { ok: false, reason: `正则重复次数不能超过 ${MAX_QUANTIFIER_REPEAT}` }
        }
        const after = trimmed[braced.end + 1]
        if (after === '+' || after === '*' || after === '{') {
          return { ok: false, reason: '正则表达式包含嵌套或连续量词' }
        }
        stack[stack.length - 1]!.hasQuantifier = true
        i = braced.end
        prevWasQuantifier = true
        prevWasGroupStart = false
        continue
      }
    }

    prevWasQuantifier = false
    prevWasGroupStart = false
  }

  try {
    // eslint-disable-next-line no-new
    new RegExp(trimmed, 'i')
  } catch {
    return { ok: false, reason: '正则表达式语法无效' }
  }

  return { ok: true }
}

/**
 * Pre-compiles blocklist rules into O(1) UP lookup set, lowercased substrings, and validated RegExps.
 * Intended to be invoked ONLY when blocklist rules mutate (never per item inside render loops).
 */
export function compileBlocklist(state: ContentBlocklist): CompiledBlocklist {
  const upMidSet = new Set<string>()
  for (const up of state.ups ?? []) {
    const mid = typeof up?.mid === 'string' ? up.mid.trim() : ''
    if (mid) upMidSet.add(mid)
  }

  const substrings: string[] = []
  const seenSubstrings = new Set<string>()
  const regexes: RegExp[] = []
  const seenRegex = new Set<string>()

  for (const rule of state.keywords ?? []) {
    const trimmed = typeof rule?.pattern === 'string' ? rule.pattern.trim() : ''
    if (!trimmed) continue
    if (rule.isRegex) {
      const key = trimmed.toLowerCase()
      if (seenRegex.has(key)) continue
      const validation = validateBlocklistPattern(trimmed, true)
      if (!validation.ok) continue
      try {
        regexes.push(new RegExp(trimmed, 'i'))
        seenRegex.add(key)
      } catch {
        // Ignore invalid persisted regex defensively
      }
    } else {
      const lowered = trimmed.toLowerCase()
      if (seenSubstrings.has(lowered)) continue
      substrings.push(lowered)
      seenSubstrings.add(lowered)
    }
  }

  return {
    upMidSet,
    substrings,
    regexes,
  }
}

export function matchesCompiledText(compiled: CompiledBlocklist, text: string): boolean {
  if (!text) return false
  if (compiled.substrings.length === 0 && compiled.regexes.length === 0) return false
  const lowered = text.toLowerCase()
  for (let i = 0; i < compiled.substrings.length; i += 1) {
    if (lowered.includes(compiled.substrings[i]!)) return true
  }
  for (let i = 0; i < compiled.regexes.length; i += 1) {
    if (compiled.regexes[i]!.test(text)) return true
  }
  return false
}
