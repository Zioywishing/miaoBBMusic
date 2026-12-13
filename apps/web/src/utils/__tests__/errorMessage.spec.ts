import { describe, expect, it } from 'vitest'
import { AppError } from '@/types/app'
import { humanizeAppError, isTerminalCommentError } from '@/utils/errorMessage'

describe('errorMessage utilities (Sprint 19)', () => {
  it('maps structured AppError codes to concise Chinese copy', () => {
    expect(humanizeAppError(new AppError('COMMENT_AREA_NOT_FOUND', false, 'raw'), '加载失败')).toBe('原动态或评论区已不存在')
    expect(humanizeAppError(new AppError('COMMENT_NOT_FOUND', false, 'raw'), '加载失败')).toBe('原评论可能已被删除或折叠')
    expect(humanizeAppError(new AppError('COMMENTS_DISABLED', false, 'raw'), '加载失败')).toBe('该内容已关闭评论区')
    expect(humanizeAppError(new AppError('AUTH_REQUIRED', false, 'raw'), '加载失败')).toBe('请先登录 B 站账号')
    expect(humanizeAppError(new AppError('RATE_LIMITED', true, 'raw'), '加载失败')).toBe('操作过于频繁，请稍后再试')
    expect(humanizeAppError(new AppError('PLAYBACK_VIP_OR_CHARGING_REQUIRED', false, 'raw'), '加载失败')).toBe('需大会员或充电观看，暂无法播放或缓存')
    expect(humanizeAppError(new AppError('PLAYBACK_REGION_RESTRICTED', false, 'raw'), '加载失败')).toBe('因版权或地区限制，暂无法访问')
  })

  it('intercepts raw English/API error leaks and 啥都木有 strings', () => {
    expect(humanizeAppError(new Error('Bilibili returned API code -404: 啥都木有'), '评论加载失败')).toBe('内容已不存在或已被删除')
    expect(humanizeAppError(new Error('Bilibili returned API code 12002: closed'), '评论加载失败')).toBe('该内容已关闭评论区')
    expect(humanizeAppError(new Error('Bilibili returned API code -352: risk'), '加载失败')).toBe('加载失败')
    expect(humanizeAppError(new Error('source error: upstream timeout'), '加载失败')).toBe('加载失败')
    expect(humanizeAppError(new Error('http error: 502 bad gateway'), '网络异常')).toBe('网络异常')
    expect(humanizeAppError(new Error('network error'), '网络异常')).toBe('网络异常')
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
