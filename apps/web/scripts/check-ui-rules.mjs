import { readdirSync, readFileSync } from 'node:fs'
import { join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { auditBoxModel } from './ui-box-model.mjs'

const SCOPED_GLOBAL_ROOT_RE = /:global\(\s*(?::root|html)\b/
const RAW_SCROLL_INTO_VIEW_RE = /(?:\?\.|\.)scrollIntoView(?:\?\.)?\s*\(/
const PSEUDO_ELEMENT_RE = /::?(?:before|after)\b/i
const NEGATIVE_LENGTH_RE = /^-(?:0*\.[0-9]*[1-9]|[1-9])/
const NEGATIVE_CALC_RE = /^calc\(\s*-(?:0*\.[0-9]*[1-9]|[1-9])/i
const ZERO_ALPHA_COLOR_RE = /^(?:rgba|hsla)\(\s*[^,]+,\s*[^,]+,\s*[^,]+,\s*0(?:\.0+)?%?\s*\)$/i
const SCROLLABLE_KEYWORD_RE = /^(?:auto|scroll)$/i

function stripCodeComments(source) {
  return String(source ?? '')
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/(^|[\s;{}(),])\/\/[^\r\n]*/g, '$1')
}

function extractCssFromSource(source) {
  const text = String(source ?? '')
  const styleBlocks = [...text.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi)]
  if (styleBlocks.length > 0) {
    return styleBlocks.map((m) => m[1]).join('\n')
  }
  if (/<(?:template|script)\b/i.test(text)) {
    return ''
  }
  return text
}

function extractSfcTemplate(source) {
  const text = String(source ?? '')
  const rootMatch = /^<template(?:\s[^>]*)?>/im.exec(text) ?? /<template(?:\s[^>]*)?>/i.exec(text)
  if (!rootMatch) return ''
  const tokenRe = /<template(?:\s[^>]*)?>|<\/template\s*>/gi
  tokenRe.lastIndex = rootMatch.index
  let depth = 0
  const contentStart = rootMatch.index + rootMatch[0].length
  let match
  while ((match = tokenRe.exec(text)) !== null) {
    if (match[0].startsWith('</')) {
      depth -= 1
      if (depth === 0) {
        return text.slice(contentStart, match.index)
      }
    } else if (!match[0].endsWith('/>')) {
      depth += 1
    }
  }
  return text.slice(contentStart)
}

function splitCssTokens(value) {
  const tokens = []
  let current = ''
  let depth = 0
  for (const ch of value) {
    if (ch === '(') depth += 1
    else if (ch === ')' && depth > 0) depth -= 1
    if (/\s/.test(ch) && depth === 0) {
      if (current) {
        tokens.push(current)
        current = ''
      }
    } else {
      current += ch
    }
  }
  if (current) tokens.push(current)
  return tokens
}

function isNegativeCssToken(token) {
  const cleaned = String(token ?? '').trim()
  return NEGATIVE_LENGTH_RE.test(cleaned) || NEGATIVE_CALC_RE.test(cleaned)
}

function isOpaqueBackgroundValue(rawValue) {
  const val = String(rawValue ?? '')
    .replace(/\s*!important\s*$/i, '')
    .trim()
    .toLowerCase()
  if (!val) return false
  if (val === 'transparent' || val === 'none') return false
  if (ZERO_ALPHA_COLOR_RE.test(val)) return false
  return true
}

export function auditScopedGlobalRoot(source) {
  const withoutComments = String(source ?? '').replace(/\/\*[\s\S]*?\*\//g, '')
  if (!SCOPED_GLOBAL_ROOT_RE.test(withoutComments)) return []
  return [
    '禁止在 scoped 样式中使用 :global(:root / :global(html)（Vite/Vue SFC 会丢弃后代选择器并污染全局根画布）；请改用 Design System 语义 Token 或不加 :global() 的 :root[data-appearance="dark"] .selector',
  ]
}

export function auditRawScrollIntoView(source) {
  const cleaned = stripCodeComments(source)
  if (!RAW_SCROLL_INTO_VIEW_RE.test(cleaned)) return []
  return [
    '禁止直接调用原生 .scrollIntoView()（会沿祖先链联动滚动外层非滚动容器）；请改用 @/utils/scrollSurface 的 scrollElementWithinContainer 或 scrollElementIntoClosestSurface',
  ]
}

export function auditOpaqueNegativePseudoCurtain(source) {
  const css = extractCssFromSource(source).replace(/\/\*[\s\S]*?\*\//g, '')
  if (!css) return []

  const failures = []
  for (const rule of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const rawSelector = rule[1].trim()
    if (!rawSelector || rawSelector.startsWith('@')) continue
    const selectors = rawSelector.split(',').map((s) => s.trim())
    if (!selectors.some((sel) => PSEUDO_ELEMENT_RE.test(sel))) continue

    let hasNegativeVerticalOffset = false
    let hasOpaqueBackground = false

    for (const decl of rule[2].split(';')) {
      const colonIdx = decl.indexOf(':')
      if (colonIdx === -1) continue
      const prop = decl.slice(0, colonIdx).trim().toLowerCase()
      const rawValue = decl.slice(colonIdx + 1).trim()
      const valueWithoutImportant = rawValue.replace(/\s*!important\s*$/i, '').trim()

      if (
        prop === 'top' ||
        prop === 'bottom' ||
        prop === 'inset-block-start' ||
        prop === 'inset-block-end'
      ) {
        if (isNegativeCssToken(valueWithoutImportant)) {
          hasNegativeVerticalOffset = true
        }
      } else if (prop === 'inset-block') {
        const tokens = splitCssTokens(valueWithoutImportant)
        if (tokens.some(isNegativeCssToken)) {
          hasNegativeVerticalOffset = true
        }
      } else if (prop === 'inset') {
        const tokens = splitCssTokens(valueWithoutImportant)
        if (
          isNegativeCssToken(tokens[0]) ||
          (tokens.length >= 3 && isNegativeCssToken(tokens[2]))
        ) {
          hasNegativeVerticalOffset = true
        }
      } else if (prop === 'background' || prop === 'background-color') {
        if (isOpaqueBackgroundValue(rawValue)) {
          hasOpaqueBackground = true
        }
      }
    }

    if (hasNegativeVerticalOffset && hasOpaqueBackground) {
      failures.push(
        `禁止在伪元素 (${rawSelector.replace(/\s+/g, ' ')}) 中使用负 top/bottom 偏移 + 不透明背景遮罩幕布（容易误遮挡返回栏/页面头部）；请使用显式滚动边界与语义层级 Token (--z-sticky-media / --z-page-chrome)`,
      )
    }
  }
  return failures
}

export function auditExplicitScrollSurfaces(source) {
  const text = String(source ?? '')
  const styleBlocks = [...text.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi)]
  if (styleBlocks.length === 0) return []

  const css = styleBlocks
    .map((m) => m[1])
    .join('\n')
    .replace(/\/\*[\s\S]*?\*\//g, '')

  let needsY = false
  let needsX = false

  for (const rule of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const rawSelector = rule[1].trim()
    if (!rawSelector || rawSelector.startsWith('@')) continue
    const effectiveSelectors = rawSelector
      .split(',')
      .map((s) => s.trim())
      .filter((sel) => sel && !/\btextarea\b/i.test(sel) && !/:deep\(\s*\.ui-select-menu\s*\)/i.test(sel))
    if (effectiveSelectors.length === 0) continue

    for (const decl of rule[2].split(';')) {
      const colonIdx = decl.indexOf(':')
      if (colonIdx === -1) continue
      const prop = decl.slice(0, colonIdx).trim().toLowerCase()
      const value = decl
        .slice(colonIdx + 1)
        .replace(/\s*!important\s*$/i, '')
        .trim()
      if (!value) continue

      if (prop === 'overflow-y' || prop === 'overflow-block') {
        if (SCROLLABLE_KEYWORD_RE.test(value)) needsY = true
      } else if (prop === 'overflow-x' || prop === 'overflow-inline') {
        if (SCROLLABLE_KEYWORD_RE.test(value)) needsX = true
      } else if (prop === 'overflow') {
        const tokens = splitCssTokens(value)
        if (tokens.length === 1) {
          if (SCROLLABLE_KEYWORD_RE.test(tokens[0])) needsY = true
        } else if (tokens.length >= 2) {
          if (SCROLLABLE_KEYWORD_RE.test(tokens[0])) needsX = true
          if (SCROLLABLE_KEYWORD_RE.test(tokens[1])) needsY = true
        }
      }
    }
  }

  if (!needsY && !needsX) return []

  const template = extractSfcTemplate(text).replace(/<!--[\s\S]*?-->/g, '')
  const declaredAxes = new Set()
  let hasInvalidStaticAttr = false

  for (const match of template.matchAll(/(?<![:\w-])data-scroll-surface\s*=\s*["']([^"']*)["']/gi)) {
    const val = match[1].trim().toLowerCase()
    if (val === 'y') {
      declaredAxes.add('y')
    } else if (val === 'x') {
      declaredAxes.add('x')
    } else if (val === 'both') {
      declaredAxes.add('y')
      declaredAxes.add('x')
    } else {
      hasInvalidStaticAttr = true
    }
  }

  for (const match of template.matchAll(/(?::|v-bind:)data-scroll-surface\s*=\s*["']([^"']*)["']/gi)) {
    const expr = match[1].trim()
    if (!expr || /^(?:null|undefined|false|''|"")$/i.test(expr)) continue
    const stringLiterals = [...expr.matchAll(/['"]([^'"]*)['"]/g)].map((m) => m[1].trim().toLowerCase())
    if (stringLiterals.length > 0) {
      for (const lit of stringLiterals) {
        if (lit === 'y') declaredAxes.add('y')
        else if (lit === 'x') declaredAxes.add('x')
        else if (lit === 'both') {
          declaredAxes.add('y')
          declaredAxes.add('x')
        }
      }
    } else {
      declaredAxes.add('y')
      declaredAxes.add('x')
    }
  }

  const missingAxes = []
  if (needsY && !declaredAxes.has('y')) missingAxes.push('"y"')
  if (needsX && !declaredAxes.has('x')) missingAxes.push('"x"')

  if (missingAxes.length === 0) return []

  const axisHint = missingAxes.join(' / ')
  if (declaredAxes.size === 0) {
    const detail = hasInvalidStaticAttr
      ? '存在无效的 data-scroll-surface 取值（仅允许 "y" | "x" | "both"）'
      : '模板中缺少显式 data-scroll-surface 标注'
    return [
      `该滚动的区域必须显式标注 data-scroll-surface（否则均视为不可滚动区域）：样式声明了滚动容器，但${detail}，请为滚动容器补充 data-scroll-surface=${axisHint}（或 "both"）`,
    ]
  }
  return [
    `该滚动的区域必须按轴向显式标注 data-scroll-surface：样式声明了对应轴向滚动，但模板缺少 data-scroll-surface=${axisHint}（或 "both"）`,
  ]
}

export function runUiRulesCheck() {
  const repository = fileURLToPath(new URL('../../../', import.meta.url))
  function files(dir) {
    return readdirSync(dir, { withFileTypes: true }).flatMap(entry =>
      ['node_modules', '__tests__', 'test', 'tests', 'dist', 'build', 'target'].includes(entry.name)
        ? []
        : entry.isDirectory()
          ? files(join(dir, entry.name))
          : [join(dir, entry.name)],
    )
  }
  const sources = ['apps/web/src', 'packages/ui/src', 'packages/plugin-sdk/src', 'plugins']
    .flatMap(dir => files(join(repository, dir)))
    .filter(path => /\.(?:vue|css|scss|less|html|js|ts|mjs)$/.test(path))
  const failures = []
  for (const path of sources) {
    const source = readFileSync(path, 'utf8'), name = relative(repository, path)
    const isTestFile = /\.(?:spec|test)\.[cm]?[jt]s$/i.test(name)
    for (const failure of auditBoxModel(source, { canonical: name === 'packages/ui/src/styles.css' })) {
      failures.push(`${name}: ${failure}`)
    }
    if (/\.(?:vue|css|scss|less)$/.test(path)) {
      for (const failure of auditScopedGlobalRoot(source)) {
        failures.push(`${name}: ${failure}`)
      }
      for (const failure of auditOpaqueNegativePseudoCurtain(source)) {
        failures.push(`${name}: ${failure}`)
      }
    }
    if (
      !isTestFile &&
      (name.startsWith('apps/web/src/') || name.startsWith('packages/ui/src/')) &&
      /\.(?:vue|ts|js|mjs)$/.test(path)
    ) {
      for (const failure of auditRawScrollIntoView(source)) {
        failures.push(`${name}: ${failure}`)
      }
    }
    if (/\.vue$/.test(path)) {
      for (const failure of auditExplicitScrollSurfaces(source)) {
        failures.push(`${name}: ${failure}`)
      }
    }
    if (/font-size:\s*1vw/.test(source)) {
      failures.push(`${name}: use readable rem typography, not viewport-scaled body text`)
    }
    const template = extractSfcTemplate(source)
    for (const term of ['Native 已连接', 'Native Bridge', 'Bridge Mock', 'Native Core']) {
      if (template.includes(term)) failures.push(`${name}: implementation detail in product UI: ${term}`)
    }
  }
  if (failures.length) throw new Error(failures.join('\n'))
  console.log(`UI rules passed for ${sources.length} source files: shared border-box reset, no component or plugin overrides, no :global(:root|html) leaks, no raw scrollIntoView, no opaque negative curtains, all scroll surfaces explicit`)
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  runUiRulesCheck()
}
