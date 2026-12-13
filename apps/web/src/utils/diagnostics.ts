import type { DiagnosticPluginEntry, DiagnosticsSummary } from '@/types/app'

export interface DiagnosticRuntimeContext {
  viewport?: string
  theme?: string
}

export function formatPlatformLabel(platform: string): string {
  const normalized = platform.trim().toLowerCase()
  if (normalized === 'desktop' || normalized === 'electron') return 'Desktop · Electron'
  if (normalized === 'mobile' || normalized === 'android') return 'Android'
  return 'Web'
}

export function formatDiagnosticBytes(bytes: number): string {
  const safe = Number.isFinite(bytes) && bytes > 0 ? bytes : 0
  if (safe < 1_000_000) return `${Math.round(safe / 1_000)} KB`
  if (safe < 1_000_000_000) return `${(safe / 1_000_000).toFixed(1)} MB`
  return `${(safe / 1_000_000_000).toFixed(2)} GB`
}

export function formatInstalledPluginsLine(plugins: readonly DiagnosticPluginEntry[]): string {
  if (!plugins.length) return '未安装扩展插件'
  return plugins
    .map((plugin) => {
      const version = plugin.version ? ` v${plugin.version.replace(/^v/i, '')}` : ''
      const suffix = plugin.enabled ? '' : '（已停用）'
      return `${plugin.name}${version}${suffix}`
    })
    .join(' · ')
}

export function formatLocalDataOverview(summary: DiagnosticsSummary): string {
  const { counts, storageBytes } = summary
  return `收藏夹 ${counts.folders} · 书签 ${counts.bookmarks} · 场景 ${counts.audioScenes} · 缓存 ${formatDiagnosticBytes(storageBytes)}`
}

export function redactDiagnosticText(raw: string): string {
  let out = raw
  // Strip Bilibili & generic cookie/token key-value pairs
  out = out.replace(
    /\b(?:SESSDATA|bili_jct|DedeUserID(?:__ckMd5)?|buvid3|buvid4|sid|ac_time_value|refresh_token|access_token)\s*=\s*[^\s;,&"'`]+/gi,
    '[REDACTED]',
  )
  // Strip HTTP auth / cookie / raw user-agent headers
  out = out.replace(/^(?:\s*(?:Set-Cookie|Cookie|Authorization|User-Agent)\s*:).*$/gim, '[REDACTED]')
  out = out.replace(/\bBearer\s+[A-Za-z0-9\-._~+/]+=*/gi, 'Bearer [REDACTED]')
  // Strip Unix / Android / macOS filesystem paths
  out = out.replace(/(?:\/(?:home|Users|data\/user\/\d+|data\/data|var\/folders|mnt\/[a-z])\/[^\s,;'"`)]*)/g, '[REDACTED]')
  // Strip Windows user filesystem paths
  out = out.replace(/\b[A-Za-z]:\\Users\\[^\s,;'"`)]*/gi, '[REDACTED]')
  return out
}

export const APP_DISPLAY_NAME = 'MiaoBili'

export function formatAppDisplayName(appName?: string): string {
  const trimmed = appName?.trim() ?? ''
  if (!trimmed || trimmed === 'MiaoMusic') return APP_DISPLAY_NAME
  return trimmed
}

export function formatDiagnosticSummary(
  summary: DiagnosticsSummary,
  runtime: DiagnosticRuntimeContext = {},
): string {
  const lines: string[] = [
    `应用版本: ${formatAppDisplayName(summary.appName)} v${summary.appVersion || '1.0.0'}`,
    `运行平台: ${formatPlatformLabel(summary.platform)}`,
  ]
  if (runtime.theme) {
    lines.push(`外观模式: ${runtime.theme}`)
  }
  if (runtime.viewport) {
    lines.push(`视口尺寸: ${runtime.viewport}`)
  }
  lines.push(
    `已安装插件 (${summary.plugins.length}): ${formatInstalledPluginsLine(summary.plugins)}`,
    `本地数据: 收藏夹 ${summary.counts.folders} · 视频 ${summary.counts.favoriteVideos} · 历史 ${summary.counts.watchHistory} · 书签 ${summary.counts.bookmarks} · 场景 ${summary.counts.audioScenes} · 本地歌词 ${summary.counts.localLyrics} · 缓存 ${formatDiagnosticBytes(summary.storageBytes)}`,
  )
  return redactDiagnosticText(lines.join('\n'))
}
