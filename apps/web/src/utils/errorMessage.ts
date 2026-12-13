const CODE_MESSAGES: Record<string, string> = {
  COMMENT_AREA_NOT_FOUND: '原动态或评论区已不存在',
  COMMENT_NOT_FOUND: '原评论可能已被删除或折叠',
  COMMENTS_DISABLED: '该内容已关闭评论区',
  AUTH_REQUIRED: '请先登录 B 站账号',
  RATE_LIMITED: '操作过于频繁，请稍后再试',
  PLAYBACK_VIP_OR_CHARGING_REQUIRED: '需大会员或充电观看，暂无法播放或缓存',
  PLAYBACK_REGION_RESTRICTED: '因版权或地区限制，暂无法访问',
  PLAYBACK_CHEESE_UNSUPPORTED: 'B 站课堂内容暂不支持站内播放',
  PLAYBACK_VIDEO_UNAVAILABLE: '视频或剧集已失效',
  RELATION_PRIVACY_RESTRICTED: '该用户已设置隐私，无法查看',
}

const TERMINAL_COMMENT_CODES = new Set([
  'COMMENT_AREA_NOT_FOUND',
  'COMMENT_NOT_FOUND',
  'COMMENTS_DISABLED',
])

const RAW_INTERNAL_PREFIX_RE = /^(Bilibili returned API code|source error:|http error:|network error|bilibili transport failed)/i

function extractCodeAndMessage(caught: unknown): { code: string; message: string } {
  if (typeof caught === 'string') {
    return { code: '', message: caught.trim() }
  }
  if (caught && typeof caught === 'object') {
    const obj = caught as { code?: unknown; message?: unknown }
    const code = typeof obj.code === 'string' ? obj.code.trim() : ''
    const message = typeof obj.message === 'string' ? obj.message.trim() : ''
    return { code, message }
  }
  return { code: '', message: '' }
}

export function isTerminalCommentError(caught: unknown): boolean {
  const { code, message } = extractCodeAndMessage(caught)
  if (code && TERMINAL_COMMENT_CODES.has(code)) {
    return true
  }
  if (!message) {
    return false
  }
  if (
    message.includes('啥都木有')
    || /\bcode\s*-404\b/i.test(message)
    || /\bcode\s*(12002|12006|12022|12051|12052)\b/i.test(message)
  ) {
    return true
  }
  return false
}

export function humanizeAppError(caught: unknown, fallback: string): string {
  const { code, message } = extractCodeAndMessage(caught)
  if (code && CODE_MESSAGES[code]) {
    return CODE_MESSAGES[code]!
  }
  if (!message) {
    return fallback
  }
  if (message.includes('啥都木有') || /\bcode\s*-404\b/i.test(message)) {
    return '内容已不存在或已被删除'
  }
  if (/\bcode\s*(12002|12051|12052)\b/i.test(message)) {
    return '该内容已关闭评论区'
  }
  if (/\bcode\s*12006\b/i.test(message)) {
    return '原评论可能已被删除或折叠'
  }
  if (/\bcode\s*-101\b/i.test(message)) {
    return '请先登录 B 站账号'
  }
  if (RAW_INTERNAL_PREFIX_RE.test(message)) {
    return fallback
  }
  return message
}
