import { readdirSync, readFileSync, statSync } from 'node:fs'
import { extname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const sourceRoot = fileURLToPath(new URL('../src', import.meta.url))

function filesUnder(directory) {
  return readdirSync(directory).flatMap((name) => {
    const path = join(directory, name)
    return statSync(path).isDirectory() ? filesUnder(path) : [path]
  })
}

function matchingBrace(source, openingIndex) {
  let depth = 1
  for (let cursor = openingIndex + 1; cursor < source.length; cursor += 1) {
    if (source[cursor] === '{') depth += 1
    if (source[cursor] === '}') depth -= 1
    if (depth === 0) return cursor
  }
  throw new Error('CSS 花括号未闭合')
}

function extractMobileCss(css) {
  const blocks = []
  const ranges = []
  const marker = /@media\s*\(max-width:\s*750px\)\s*\{/g
  for (const match of css.matchAll(marker)) {
    const opening = match.index + match[0].length - 1
    const closing = matchingBrace(css, opening)
    blocks.push(css.slice(opening + 1, closing))
    ranges.push([match.index, closing + 1])
  }
  let desktopCss = css
  for (const [start, end] of ranges.reverse()) desktopCss = `${desktopCss.slice(0, start)}${desktopCss.slice(end)}`
  return { blocks, desktopCss }
}

function parseRules(css) {
  const rules = new Map()
  let cursor = 0
  while (cursor < css.length) {
    const opening = css.indexOf('{', cursor)
    if (opening < 0) break
    const header = css.slice(cursor, opening).trim().replace(/\s+/g, ' ')
    const closing = matchingBrace(css, opening)
    const body = css.slice(opening + 1, closing)
    cursor = closing + 1
    if (!header || header.startsWith('@') || body.includes('{')) continue
    const declarations = new Map()
    for (const declaration of body.split(';')) {
      const separator = declaration.indexOf(':')
      if (separator < 0) continue
      const property = declaration.slice(0, separator).trim()
      const value = declaration.slice(separator + 1).trim()
      if (property && value) declarations.set(property, value)
    }
    for (const selector of header.split(',').map((value) => value.trim()).filter(Boolean)) {
      const known = rules.get(selector) ?? new Map()
      for (const [property, value] of declarations) known.set(property, value)
      rules.set(selector, known)
    }
  }
  return rules
}

function hiddenOnMobile(selector, mobileRules) {
  return [...mobileRules].some(([mobileSelector, declarations]) => {
    if (declarations.get('display') !== 'none') return false
    return selector === mobileSelector || selector.startsWith(`${mobileSelector} `) || selector.startsWith(`${mobileSelector}>`) || selector.startsWith(`${mobileSelector}:`)
  })
}

function mobileOverrideFor(selector, property, mobileRules) {
  const declarations = mobileRules.get(selector)
  if (!declarations) return undefined
  const direct = declarations.get(property)
  if (direct) return direct
  const widthProperties = {
    border: 'border-width',
    'border-top': 'border-top-width',
    'border-right': 'border-right-width',
    'border-bottom': 'border-bottom-width',
    'border-left': 'border-left-width',
    outline: 'outline-width',
  }
  const widthProperty = widthProperties[property]
  if (widthProperty) return declarations.get(widthProperty)
  if (['top', 'right', 'bottom', 'left'].includes(property) && declarations.get('position') === 'static') return '0rem'
  return undefined
}

const vueFiles = filesUnder(sourceRoot).filter((path) => extname(path) === '.vue')
if (!vueFiles.length) throw new Error('未找到 Vue SFC')
const inheritedPxViolations = []

for (const path of vueFiles) {
  const source = readFileSync(path, 'utf8')
  const styles = [...source.matchAll(/<style(?:\s[^>]*)?>([\s\S]*?)<\/style>/g)].map((match) => match[1])
  for (const style of styles) {
    const { blocks, desktopCss } = extractMobileCss(style)
    const mobileRules = parseRules(blocks.join('\n'))
    const desktopRules = parseRules(desktopCss)
    for (const block of blocks) {
    const forbiddenPx = block.match(/-?\d*\.?\d+px/g)
    if (forbiddenPx) throw new Error(`${path} 的手机样式必须全部使用 rem：${[...new Set(forbiddenPx)].join(', ')}`)
    }
    for (const [selector, declarations] of desktopRules) {
      if (hiddenOnMobile(selector, mobileRules)) continue
      for (const [property, value] of declarations) {
        if (!/-?\d*\.?\d+px/.test(value)) continue
        const mobileValue = mobileOverrideFor(selector, property, mobileRules)
        if (!mobileValue || /-?\d*\.?\d+px/.test(mobileValue)) {
          inheritedPxViolations.push(`${path} 的 ${selector} 在手机端继承了 ${property}: ${value}`)
        }
      }
    }
  }
  const template = source.split('<template>')[1] ?? ''
  const leaked = ['Native 已连接', 'Native Bridge', 'Bridge Mock', 'Native Core', 'IPC', 'FFI'].find((term) => template.includes(term))
  if (leaked) throw new Error(`${path} 向用户泄漏架构术语：${leaked}`)
}

if (inheritedPxViolations.length) {
  throw new Error(`手机端必须用 rem 显式覆盖桌面 px：\n${inheritedPxViolations.join('\n')}`)
}

const appSource = readFileSync(join(sourceRoot, 'App.vue'), 'utf8')
if (!appSource.includes(':root { font-size: 1vw;')) throw new Error('手机布局必须保持 750px = 100rem（根字号 1vw）')

console.log(`UI rules passed for ${vueFiles.length} Vue SFCs`)
