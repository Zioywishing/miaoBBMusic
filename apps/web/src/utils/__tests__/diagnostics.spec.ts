import { describe, expect, it } from 'vitest'
import {
  formatDiagnosticSummary,
  formatInstalledPluginsLine,
  formatLocalDataOverview,
  formatPlatformLabel,
  redactDiagnosticText,
} from '@/utils/diagnostics'
import type { DiagnosticsSummary } from '@/types/app'

describe('diagnostics formatting & adversarial redaction (UXO #4)', () => {
  it('maps platform identifiers strictly to abstract labels with zero User-Agent exposure', () => {
    expect(formatPlatformLabel('desktop')).toBe('Desktop · Electron')
    expect(formatPlatformLabel('mobile')).toBe('Android')
    expect(formatPlatformLabel('browser')).toBe('Web')
    expect(formatPlatformLabel('Mozilla/5.0 (X11; Linux x86_64)')).toBe('Web')
  })

  it('formats privacy-safe summary with dynamic plugins and counts', () => {
    const summary: DiagnosticsSummary = {
      appName: 'MiaoMusic',
      appVersion: '1.0.0',
      platform: 'desktop',
      storageBytes: 12_582_912,
      counts: {
        folders: 3,
        favoriteVideos: 42,
        watchHistory: 18,
        bookmarks: 5,
        audioScenes: 2,
        localLyrics: 1,
      },
      plugins: [
        { name: '演示插件 A', version: '2.2.0', enabled: true },
        { name: '演示插件 B', version: '1.0.0', enabled: false },
      ],
    }

    const text = formatDiagnosticSummary(summary, { theme: 'dark', viewport: '1440×900' })
    expect(text).toContain('MiaoBili v1.0.0')
    expect(text).toContain('Desktop · Electron')
    expect(text).toContain('外观模式: dark')
    expect(text).toContain('视口尺寸: 1440×900')
    expect(text).toContain('演示插件 A v2.2.0')
    expect(text).toContain('演示插件 B v1.0.0（已停用）')
    expect(text).toContain('收藏夹 3')
    expect(text).toContain('缓存 12.6 MB')

    expect(formatInstalledPluginsLine([])).toBe('未安装扩展插件')
    expect(formatLocalDataOverview(summary)).toBe('收藏夹 3 · 书签 5 · 缓存 12.6 MB')
    expect(text).toContain('本地字幕 1')
    expect(text).not.toContain('场景 2')
  })

  it('scrubs adversarial credentials, cookies, Bearer tokens, User-Agent, and filesystem paths with zero leaks', () => {
    const adversarial = [
      'SESSDATA=secret_sess_12345; bili_jct=csrf_token_999; DedeUserID=88481234',
      'Cookie: SESSDATA=another_secret; buvid3=ABC-123',
      'Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.payload.sig',
      'User-Agent: Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36',
      'Linux path: /home/miaospring/.config/MiaoMusic/db.sqlite',
      'macOS path: /Users/alice/Library/ApplicationSupport/MiaoMusic',
      'Android path: /data/user/0/com.miaobb.music/files/cache',
      'Windows path: C:\\Users\\bob\\AppData\\Roaming\\MiaoMusic',
    ].join('\n')

    const redacted = redactDiagnosticText(adversarial)
    expect(redacted).not.toContain('secret_sess_12345')
    expect(redacted).not.toContain('csrf_token_999')
    expect(redacted).not.toContain('88481234')
    expect(redacted).not.toContain('another_secret')
    expect(redacted).not.toContain('eyJhbGciOiJIUzI1NiJ9')
    expect(redacted).not.toContain('Mozilla/5.0')
    expect(redacted).not.toContain('/home/miaospring')
    expect(redacted).not.toContain('/Users/alice')
    expect(redacted).not.toContain('/data/user/0')
    expect(redacted).not.toContain('C:\\Users\\bob')

    // Even if a plugin name embeds a path or credential, formatDiagnosticSummary scrubs it
    const poisoned = formatDiagnosticSummary({
      appName: 'MiaoMusic',
      appVersion: '1.0.0',
      platform: 'desktop',
      storageBytes: 0,
      counts: { folders: 0, favoriteVideos: 0, watchHistory: 0, bookmarks: 0, audioScenes: 0, localLyrics: 0 },
      plugins: [{ name: 'BadPlugin SESSDATA=leak99 /home/miaospring/secret', version: '1.0.0', enabled: true }],
    })
    expect(poisoned).not.toContain('leak99')
    expect(poisoned).not.toContain('/home/miaospring')
  })
})
