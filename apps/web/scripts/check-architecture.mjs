import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { dirname, extname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const projectRoot = import.meta.url.startsWith('file:') ? resolve(dirname(fileURLToPath(import.meta.url)), '..') : process.cwd()
const sourceRoot = join(projectRoot, 'src')

function filesUnder(directory) {
  if (!existsSync(directory)) return []
  return readdirSync(directory).flatMap((name) => {
    const path = join(directory, name)
    return statSync(path).isDirectory() ? filesUnder(path) : [path]
  })
}

const RAW_INSTANCEOF_MESSAGE_RE =
  /\b(error|err|caught|reason)\s+instanceof\s+(?:Error|AppError)\s*(?:\?\s*\1\.message\b|&&\s*\1\.message\b)/
const RAW_TEMPLATE_ERROR_RE =
  /`[^`]*\$\{[^}]*\b(error|err|caught|reason)\s+instanceof\s+(?:Error|AppError)\s*\?\s*\1\.message\b[^}]*\}[^`]*`/
const RAW_INTERNAL_PREFIX_LITERAL_RE =
  /['"`](?:Bilibili returned API code|HLS_PLAYLIST_HTTP_|HLS_INIT_HTTP_|HLS_SEG_HTTP_|BOOTSTRAP_FAILED)['"`]/
const RAW_APP_ERROR_TERNARY_RE =
  /\b(appError|caught|error|err)\??\.message\s*&&\s*\1\??\.message\s*!==[\s\S]{0,80}?\?\s*\1\??\.message\b/

export function isUiErrorGuardTarget(normalizedName) {
  if (
    normalizedName.includes('__tests__/')
    || /\.(?:spec|test)\.[cm]?[jt]s$/.test(normalizedName)
    || normalizedName === 'src/utils/errorMessage.ts'
    || normalizedName.startsWith('src/services/')
    || normalizedName.startsWith('src/hybrid/')
    || normalizedName.startsWith('e2e/')
  ) {
    return false
  }
  return (
    normalizedName.startsWith('src/pages/')
    || normalizedName.startsWith('src/components/')
    || normalizedName.startsWith('src/app/bootstrap/')
    || normalizedName === 'src/App.vue'
    || normalizedName === 'src/playback/LiveStreamPlayer.ts'
  )
}

export function detectRawErrorLeaks(source, name) {
  const normalized = name.replace(/\\/g, '/')
  if (!isUiErrorGuardTarget(normalized)) return []

  const lines = source.split(/\r?\n/)
  const hits = new Set()

  const hasAllowOptOut = (startIdx, endIdx) => {
    const scanStart = Math.max(0, startIdx - 4)
    for (let i = endIdx; i >= scanStart; i--) {
      const line = lines[i] ?? ''
      if (line.includes('arch-allow-raw-error')) return true
      if (i < startIdx && line.trim() === '') break
    }
    return false
  }

  for (let i = 0; i < lines.length; i++) {
    const rawLine = lines[i] ?? ''
    const trimmed = rawLine.trim()
    if (!trimmed || trimmed.startsWith('//') || trimmed.startsWith('*') || trimmed.startsWith('/*')) {
      continue
    }

    // Build a small 4-line code window (ignoring comment-only lines) to catch multi-line ternaries
    const windowLines = [rawLine]
    let endIdx = i
    for (let k = 1; k <= 3 && i + k < lines.length; k++) {
      const nextLine = lines[i + k] ?? ''
      const nextTrimmed = nextLine.trim()
      if (!nextTrimmed) break
      if (nextTrimmed.startsWith('//') || nextTrimmed.startsWith('*')) continue
      windowLines.push(nextLine)
      endIdx = i + k
    }

    if (hasAllowOptOut(i, endIdx)) continue

    const chunk = windowLines.join('\n')
    const lineNo = i + 1

    if (RAW_TEMPLATE_ERROR_RE.test(rawLine)) {
      hits.add(`${normalized}:${lineNo}: 禁止在模板字符串中直接向用户拼接原始异常 .message，请使用 humanizeAppError`)
      continue
    }
    if (RAW_INSTANCEOF_MESSAGE_RE.test(chunk)) {
      // Only attribute on the line containing instanceof so multi-line windows never duplicate reports
      if (/\b(?:error|err|caught|reason)\s+instanceof\s+(?:Error|AppError)\b/.test(rawLine)) {
        hits.add(`${normalized}:${lineNo}: 禁止直接将原始 Error/AppError .message 暴露到 UI，请使用 humanizeAppError`)
      }
      continue
    }
    if (RAW_APP_ERROR_TERNARY_RE.test(chunk)) {
      if (/\b(?:appError|caught|error|err)\??\.message\s*&&/.test(rawLine)) {
        hits.add(`${normalized}:${lineNo}: 禁止直接透传原始 appError.message 到 UI，请使用 humanizeAppError`)
      }
      continue
    }
    if (RAW_INTERNAL_PREFIX_LITERAL_RE.test(rawLine)) {
      hits.add(`${normalized}:${lineNo}: 禁止在 UI 源码中硬编码原始内部错误码/英文前缀，请统一由 humanizeAppError 映射`)
    }
  }

  return [...hits]
}

export function runArchitectureCheck() {
  const checkedRoots = [sourceRoot, join(projectRoot, 'e2e')]
  const files = checkedRoots.flatMap(filesUnder).filter((path) => ['.ts', '.vue', '.mjs'].includes(extname(path)))
  const failures = []

  for (const path of files) {
    const source = readFileSync(path, 'utf8')
    const name = relative(projectRoot, path).replace(/\\/g, '/')
    if (/\b(?:from\s*|import\s*\()\s*['"]\.\.?\//.test(source)) failures.push(`${name}: 禁止相对模块导入`)
    if (/\b(?:fetch|XMLHttpRequest|WebSocket|localStorage|sessionStorage|indexedDB|caches)\b/.test(source) && !name.includes('hybrid/') && !name.startsWith('src/playback/')) failures.push(`${name}: Web 业务代码禁止直接 I/O`)
    if (name.startsWith('src/playback/') && /@\/(?:pages|plugins|stores|services|hybrid)\//.test(source)) failures.push(`${name}: 播放内核不得依赖页面、插件或应用服务`)
    if (name.startsWith('src/plugins/') && /@\/pages\//.test(source)) failures.push(`${name}: 插件不得反向依赖页面`)
    if (name.includes('src/stores/') && /@\/(?:services|hybrid)\/|@contracts\//.test(source)) failures.push(`${name}: Store 不得导入 Service、Hybrid 或 DTO`)
    failures.push(...detectRawErrorLeaks(source, name))
  }

  if (failures.length) throw new Error(failures.join('\n'))
  return files.length
}

const currentFile = import.meta.url.startsWith('file:') ? fileURLToPath(import.meta.url) : ''
const invokedPath = process.argv[1] ? resolve(process.argv[1]) : ''
if (invokedPath && currentFile && invokedPath === currentFile) {
  const count = runArchitectureCheck()
  console.log(`Architecture rules passed for ${count} source files`)
}
