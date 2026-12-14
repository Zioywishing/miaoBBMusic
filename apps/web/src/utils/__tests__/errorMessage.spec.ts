import { describe, expect, it } from 'vitest'
import { AppError } from '@/types/app'
import { humanizeAppError, isTerminalCommentError } from '@/utils/errorMessage'

describe('errorMessage utilities (Sprint 19 + Sprint 20)', () => {
  it('maps structured AppError codes to concise Chinese copy', () => {
    expect(humanizeAppError(new AppError('COMMENT_AREA_NOT_FOUND', false, 'raw'), '加载失败')).toBe('原动态或评论区已不存在')
    expect(humanizeAppError(new AppError('COMMENT_NOT_FOUND', false, 'raw'), '加载失败')).toBe('原评论可能已被删除或折叠')
    expect(humanizeAppError(new AppError('COMMENTS_DISABLED', false, 'raw'), '加载失败')).toBe('该内容已关闭评论区')
    expect(humanizeAppError(new AppError('AUTH_REQUIRED', false, 'raw'), '加载失败')).toBe('请先登录 B 站账号')
    expect(humanizeAppError(new AppError('UNAUTHENTICATED', false, 'raw'), '加载失败')).toBe('请先登录 B 站账号')
    expect(humanizeAppError(new AppError('RATE_LIMITED', true, 'raw'), '加载失败')).toBe('请求过于频繁或触发安全校验，请稍后再试')
    expect(humanizeAppError(new AppError('PLAYBACK_VIP_OR_CHARGING_REQUIRED', false, 'raw'), '加载失败')).toBe('需大会员或充电观看，暂无法播放或缓存')
    expect(humanizeAppError(new AppError('PLAYBACK_REGION_RESTRICTED', false, 'raw'), '加载失败')).toBe('因版权或地区限制，暂无法访问')
    expect(humanizeAppError(new AppError('FAV_ALREADY_EXISTS', false, 'raw'), '操作失败')).toBe('该视频已在目标收藏夹中')
    expect(humanizeAppError(new AppError('FAV_LIMIT_EXCEEDED', false, 'raw'), '操作失败')).toBe('目标收藏夹数量已达上限')
    expect(humanizeAppError(new AppError('WATCH_LATER_FULL', false, 'raw'), '操作失败')).toBe('稍后再看列表已达上限，请先清理部分视频')
    expect(humanizeAppError(new AppError('LIVE_FORMAT_UNSUPPORTED', false, 'raw'), '播放失败')).toBe('当前线路格式暂不兼容，正在切换其他线路')
    expect(humanizeAppError(new AppError('LIVE_PLAYBACK_TIMEOUT', true, 'raw'), '播放失败')).toBe('直播流连接超时，请刷新或切换线路')
    expect(humanizeAppError(new AppError('HLS_PLAYLIST_HTTP_502', true, 'raw'), '播放失败')).toBe('直播流暂时中断，请尝试切换线路或刷新')
    expect(humanizeAppError(new AppError('HLS_MSE_APPEND_FAILED', true, 'raw'), '播放失败')).toBe('直播流暂时中断，请尝试切换线路或刷新')
    expect(humanizeAppError(new AppError('MEDIA_WORKER_FAILED', false, 'raw'), '播放失败')).toBe('播放引擎初始化失败，请重试')
    expect(humanizeAppError(new AppError('BOOTSTRAP_FAILED', false, 'raw'), '初始化失败')).toBe('应用初始化失败，请重启后重试')
  })

  it('intercepts raw English/API error leaks, Bilibili numeric codes, and network errors', () => {
    expect(humanizeAppError(new Error('Bilibili returned API code -404: 啥都木有'), '评论加载失败')).toBe('内容已不存在或已被删除')
    expect(humanizeAppError(new Error('Bilibili returned API code 12002: closed'), '评论加载失败')).toBe('该内容已关闭评论区')
    expect(humanizeAppError(new Error('Bilibili returned API code 12015: captcha'), '发送失败')).toBe('评论发送失败，请检查内容后重试')
    expect(humanizeAppError(new Error('Bilibili returned API code -101: not login'), '加载失败')).toBe('请先登录 B 站账号')
    expect(humanizeAppError(new Error('Bilibili returned API code -352: risk'), '加载失败')).toBe('请求过于频繁或触发安全校验，请稍后再试')
    expect(humanizeAppError(new Error('Bilibili returned API code -412: blocked'), '加载失败')).toBe('请求过于频繁或触发安全校验，请稍后再试')
    expect(humanizeAppError(new Error('Bilibili returned API code 11201: dup'), '操作失败')).toBe('该视频已在目标收藏夹中')
    expect(humanizeAppError(new Error('Bilibili returned API code 11202: full'), '操作失败')).toBe('目标收藏夹数量已达上限')
    expect(humanizeAppError(new Error('Bilibili returned API code 90001: toview full'), '操作失败')).toBe('稍后再看列表已达上限，请先清理部分视频')
    expect(humanizeAppError(new Error('HLS_PLAYLIST_HTTP_404'), '直播失败')).toBe('直播流暂时中断，请尝试切换线路或刷新')
    expect(humanizeAppError(new Error('source error: upstream timeout'), '加载失败')).toBe('加载失败')
    expect(humanizeAppError(new Error('http error: 502 bad gateway'), '网络异常')).toBe('网络异常')
    expect(humanizeAppError(new Error(`Failed to ${'f'}etch`), '网络异常')).toBe('网络异常')
    expect(humanizeAppError(new Error('connect ECONNREFUSED 127.0.0.1'), '网络异常')).toBe('网络异常')
    expect(humanizeAppError(new Error('TypeError: cannot read properties of undefined'), '加载失败')).toBe('加载失败')
    expect(humanizeAppError(new Error('Unknown english exception'), '默认提示')).toBe('默认提示')
    expect(humanizeAppError(null, '默认提示')).toBe('默认提示')
    expect(humanizeAppError(new Error('自定义中文错误提示'), '默认提示')).toBe('自定义中文错误提示')
  })

  it('identifies terminal comment errors vs retryable transient errors', () => {
    expect(isTerminalCommentError(new AppError('COMMENT_AREA_NOT_FOUND', false, ''))).toBe(true)
    expect(isTerminalCommentError(new AppError('COMMENT_NOT_FOUND', false, ''))).toBe(true)
    expect(isTerminalCommentError(new AppError('COMMENTS_DISABLED', false, ''))).toBe(true)
    expect(isTerminalCommentError(new Error('Bilibili returned API code -404: 啥都木有'))).toBe(true)
    expect(isTerminalCommentError(new Error('Bilibili returned API code 12002: disabled'))).toBe(true)

    expect(isTerminalCommentError(new AppError('SOURCE_ERROR', true, 'timeout'))).toBe(false)
    expect(isTerminalCommentError(new AppError('AUTH_REQUIRED', false, 'login'))).toBe(false)
    expect(isTerminalCommentError(new Error('network error'))).toBe(false)
  })
})
