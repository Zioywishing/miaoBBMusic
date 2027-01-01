import type { SettingsBlockKeyword, SettingsBlockUp } from '../../contracts/settings';

export const BLOCKLIST_LIMIT = 200;
export const BLOCKLIST_PREVIEW_LIMIT = 6;
export const BLOCKLIST_KEYWORD_MAX_CHARS = 80;

const MAX_U64_DECIMAL = '18446744073709551615';

function isAsciiDigit(code: number): boolean {
  return code >= 0x30 && code <= 0x39;
}

/**
 * Pure TypeScript regex safety & syntax validator aligned 1:1 with
 * `src/settings_ui.rs::regex_error`.
 */
export function validateBlockRegex(pattern: string): string | null {
  const STACKED = '正则表达式包含嵌套或连续量词';
  const NO_TARGET = '正则表达式量词缺少作用目标';

  const groups: Array<readonly [boolean, boolean]> = [];
  let repeat = false;
  let alternate = false;
  let inClass = false;
  let afterRepeat = false;
  let afterOpen = false;
  let i = 0;

  while (i < pattern.length) {
    const ch = pattern.charCodeAt(i);
    i += 1;

    if (ch === 0x5c /* '\' */) {
      if (i >= pattern.length) {
        return '正则表达式结尾缺少转义字符';
      }
      const next = pattern.charCodeAt(i);
      if (!inClass && next >= 0x31 /* '1' */ && next <= 0x39 /* '9' */) {
        return '正则表达式不支持反向引用';
      }
      const cp = pattern.codePointAt(i) ?? next;
      i += cp > 0xffff ? 2 : 1;
      afterOpen = false;
      afterRepeat = false;
      continue;
    }

    if (inClass) {
      if (ch === 0x5d /* ']' */) {
        inClass = false;
      }
      afterOpen = false;
      afterRepeat = false;
      continue;
    }

    if (ch === 0x5b /* '[' */) {
      inClass = true;
      afterOpen = false;
      afterRepeat = false;
      continue;
    }

    if (ch === 0x28 /* '(' */) {
      const c0 = i < pattern.length ? pattern.charCodeAt(i) : -1;
      const c1 = i + 1 < pattern.length ? pattern.charCodeAt(i + 1) : -1;
      const c2 = i + 2 < pattern.length ? pattern.charCodeAt(i + 2) : -1;
      if (c0 === 0x3f /* '?' */) {
        if (c1 === 0x3d /* '=' */ || c1 === 0x21 /* '!' */) {
          return '正则表达式不支持环视断言（lookaround）';
        }
        if (c1 === 0x3c /* '<' */ && (c2 === 0x3d /* '=' */ || c2 === 0x21) /* '!' */) {
          return '正则表达式不支持环视断言（lookaround）';
        }
        if (c1 === 0x3a /* ':' */) {
          i += 2;
        }
      }
      groups.push([repeat, alternate]);
      repeat = false;
      alternate = false;
      afterOpen = true;
      afterRepeat = false;
      continue;
    }

    if (ch === 0x29 /* ')' */) {
      const popped = groups.pop();
      if (popped === undefined) {
        return '正则表达式括号不匹配';
      }
      const [parentRepeat, parentAlternate] = popped;
      const next = i < pattern.length ? pattern.charCodeAt(i) : -1;
      const repeating =
        next === 0x2b /* '+' */ || next === 0x2a /* '*' */ || next === 0x7b; /* '{' */
      if (repeating && (repeat || alternate)) {
        return '正则表达式包含存在回溯风险的嵌套量词';
      }
      repeat = parentRepeat || repeat || repeating;
      alternate = parentAlternate;
      afterOpen = false;
      afterRepeat = false;
      continue;
    }

    if (ch === 0x7c /* '|' */) {
      alternate = true;
      afterOpen = false;
      afterRepeat = false;
      continue;
    }

    if (ch === 0x2a /* '*' */ || ch === 0x2b /* '+' */ || ch === 0x3f /* '?' */) {
      if (afterOpen) {
        return NO_TARGET;
      }
      const prev = i >= 2 ? pattern.charCodeAt(i - 2) : -1;
      const next = i < pattern.length ? pattern.charCodeAt(i) : -1;
      if (
        afterRepeat &&
        (ch !== 0x3f /* '?' */ ||
          prev === 0x3f /* '?' */ ||
          next === 0x2b /* '+' */ ||
          next === 0x2a /* '*' */ ||
          next === 0x3f /* '?' */ ||
          next === 0x7b) /* '{' */
      ) {
        return STACKED;
      }
      if (ch !== 0x3f /* '?' */) {
        repeat = true;
      }
      afterRepeat = true;
      continue;
    }

    if (ch === 0x7b /* '{' */ && i < pattern.length && isAsciiDigit(pattern.charCodeAt(i))) {
      const closeIdx = pattern.indexOf('}', i);
      if (closeIdx !== -1) {
        const range = pattern.slice(i, closeIdx);
        let allValid = true;
        for (let r = 0; r < range.length; r++) {
          const rc = range.charCodeAt(r);
          if (rc !== 0x2c /* ',' */ && !isAsciiDigit(rc)) {
            allValid = false;
            break;
          }
        }
        if (allValid) {
          if (afterOpen) {
            return NO_TARGET;
          }
          if (afterRepeat) {
            return STACKED;
          }
          const parts = range.split(',');
          for (let p = 0; p < parts.length; p++) {
            const num = parts[p]!;
            let count = 0;
            for (let d = 0; d < num.length; d++) {
              count = count * 10 + (num.charCodeAt(d) - 0x30);
              if (count > 100) {
                return '正则重复次数不能超过 100';
              }
            }
          }
          i = closeIdx + 1;
          repeat = true;
          afterRepeat = true;
          continue;
        }
      }
    }

    afterOpen = false;
    afterRepeat = false;
  }

  if (inClass || groups.length > 0) {
    return '正则表达式语法无效';
  }

  try {
    // Validate remaining syntax (e.g., invalid ranges like `{5,2}` or leading quantifiers like `*abc`).
    // eslint-disable-next-line no-new
    new RegExp(pattern);
  } catch {
    return '正则表达式语法无效';
  }

  return null;
}

export function validateBlockKeyword(
  rawPattern: string,
  isRegex: boolean,
  existing: readonly SettingsBlockKeyword[],
): string | null {
  const trimmed = rawPattern.trim();
  const charCount = Array.from(trimmed).length;
  if (charCount === 0) {
    return '请输入屏蔽词';
  }
  if (charCount > BLOCKLIST_KEYWORD_MAX_CHARS) {
    return '屏蔽词长度不能超过 80 个字符';
  }
  if (isRegex) {
    const regexErr = validateBlockRegex(trimmed);
    if (regexErr !== null) {
      return regexErr;
    }
  }
  const folded = trimmed.toLowerCase();
  const duplicate = existing.some(
    (rule) => rule.isRegex === isRegex && rule.pattern.trim().toLowerCase() === folded,
  );
  if (duplicate) {
    return '该屏蔽规则已存在';
  }
  return null;
}

/**
 * Normalizes a Bilibili UP UID (`mid`) into a canonical non-zero decimal string within u64 range.
 * Returns `null` when invalid.
 */
export function normalizeBlockUpMid(raw: string): string | null {
  const trimmed = raw.trim();
  if (trimmed.length === 0 || !/^\d+$/.test(trimmed)) {
    return null;
  }
  const stripped = trimmed.replace(/^0+/, '');
  if (stripped.length === 0) {
    return null;
  }
  if (
    stripped.length > MAX_U64_DECIMAL.length ||
    (stripped.length === MAX_U64_DECIMAL.length && stripped > MAX_U64_DECIMAL)
  ) {
    return null;
  }
  return stripped;
}

export function validateBlockUpMid(
  raw: string,
  existing: readonly SettingsBlockUp[] = [],
): string | null {
  const trimmed = raw.trim();
  if (trimmed.length === 0) {
    return '请输入 UP 主 UID';
  }
  const normalized = normalizeBlockUpMid(trimmed);
  if (normalized === null) {
    return '请输入有效的正整数 UID';
  }
  if (existing.some((up) => normalizeBlockUpMid(up.mid) === normalized)) {
    return '该 UP 主已在屏蔽列表中';
  }
  return null;
}
