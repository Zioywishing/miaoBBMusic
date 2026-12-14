import { describe, expect, it } from 'vitest'
import { parseCommentRichText } from '@/components/comments/richText'

describe('parseCommentRichText', () => {
  it('returns empty array for empty content and plain text segment for normal text', () => {
    expect(parseCommentRichText('')).toEqual([])
    expect(parseCommentRichText('纯文本评论，没有特殊标记')).toEqual([
      { type: 'text', text: '纯文本评论，没有特殊标记' },
    ])
  })

  it('parses exact emote matches from the provided emotes map and leaves unknown brackets as text', () => {
    const emotes = {
      '[doge]': { text: '[doge]', url: 'https://i0.hdslb.com/doge.png' },
      '[大哭]': { text: '[大哭]', url: 'https://i0.hdslb.com/cry.png' },
      '[empty]': { text: '[empty]', url: '' },
    }

    expect(parseCommentRichText('太好听了[doge]还有[未知][大哭][empty]', emotes)).toEqual([
      { type: 'text', text: '太好听了' },
      { type: 'emote', text: '[doge]', url: 'https://i0.hdslb.com/doge.png' },
      { type: 'text', text: '还有[未知]' },
      { type: 'emote', text: '[大哭]', url: 'https://i0.hdslb.com/cry.png' },
      { type: 'text', text: '[empty]' },
    ])

    // Unclosed or nested brackets stay plain text without crashing
    expect(parseCommentRichText('[[doge] [unclosed', emotes)).toEqual([
      { type: 'text', text: '[' },
      { type: 'emote', text: '[doge]', url: 'https://i0.hdslb.com/doge.png' },
      { type: 'text', text: ' [unclosed' },
    ])
  })

  it('parses MM:SS and HH:MM:SS timestamps with both ASCII and fullwidth colons', () => {
    expect(parseCommentRichText('空降：02:35 副歌和 1:02:03 返场，还有 03：05 与 01：02：03')).toEqual([
      { type: 'text', text: '空降：' },
      { type: 'timestamp', text: '02:35', ms: 155_000 },
      { type: 'text', text: ' 副歌和 ' },
      { type: 'timestamp', text: '1:02:03', ms: 3_723_000 },
      { type: 'text', text: ' 返场，还有 ' },
      { type: 'timestamp', text: '03：05', ms: 185_000 },
      { type: 'text', text: ' 与 ' },
      { type: 'timestamp', text: '01：02：03', ms: 3_723_000 },
    ])

    // MM:SS allows >= 60 minutes (e.g. long concerts) and [01:23] bracketed timestamps
    expect(parseCommentRichText('[120:30] 吉他 solo：00:05：太顶了')).toEqual([
      { type: 'text', text: '[' },
      { type: 'timestamp', text: '120:30', ms: 7_230_000 },
      { type: 'text', text: '] 吉他 solo：' },
      { type: 'timestamp', text: '00:05', ms: 5_000 },
      { type: 'text', text: '：太顶了' },
    ])
  })

  it('rejects invalid timestamps, decimals, ratios, 4-part colon strings, and URLs', () => {
    expect(parseCommentRichText('01:60 和 1:60:00 和 1:59:60 和 1:5')).toEqual([
      { type: 'text', text: '01:60 和 1:60:00 和 1:59:60 和 1:5' },
    ])

    expect(parseCommentRichText('3.12:30 与 12:34.56 与 01:23:45:67')).toEqual([
      { type: 'text', text: '3.12:30 与 12:34.56 与 01:23:45:67' },
    ])

    expect(
      parseCommentRichText('看 https://example.com:8080/01:23/@alice 和 http://localhost:3000/12:34'),
    ).toEqual([
      { type: 'text', text: '看 https://example.com:8080/01:23/@alice 和 http://localhost:3000/12:34' },
    ])
  })

  it('parses @mentions stopping at whitespace, colon, and punctuation while ignoring emails', () => {
    expect(parseCommentRichText('回复 @喵春_2026：太好听了@UP主，联系 test@example.com @')).toEqual([
      { type: 'text', text: '回复 ' },
      { type: 'mention', text: '@喵春_2026', name: '喵春_2026' },
      { type: 'text', text: '：太好听了' },
      { type: 'mention', text: '@UP主', name: 'UP主' },
      { type: 'text', text: '，联系 test@example.com @' },
    ])
  })

  it('combines mentions, timestamps, emotes, and preserves untrusted HTML characters as safe text', () => {
    const emotes = { '[星星眼]': { text: '[星星眼]', url: 'https://i0.hdslb.com/star.png' } }
    const segments = parseCommentRichText('回复@小明:01:15 <script>alert(1)</script>[星星眼]', emotes)
    expect(segments).toEqual([
      { type: 'text', text: '回复' },
      { type: 'mention', text: '@小明', name: '小明' },
      { type: 'text', text: ':' },
      { type: 'timestamp', text: '01:15', ms: 75_000 },
      { type: 'text', text: ' <script>alert(1)</script>' },
      { type: 'emote', text: '[星星眼]', url: 'https://i0.hdslb.com/star.png' },
    ])
  })

  it('parses standalone BV/av references with strict word-boundary guards and upgrades Bilibili URLs to videoRef (Sprint 10 UXO #3)', () => {
    expect(
      parseCommentRichText('推荐看 BV1xx411c7mD 和 AV170001，但 save12345 与 ABV1xx411c7mD 不是视频号'),
    ).toEqual([
      { type: 'text', text: '推荐看 ' },
      { type: 'videoRef', text: 'BV1xx411c7mD', videoId: 'BV1xx411c7mD' },
      { type: 'text', text: ' 和 ' },
      { type: 'videoRef', text: 'AV170001', videoId: 'av170001' },
      { type: 'text', text: '，但 save12345 与 ABV1xx411c7mD 不是视频号' },
    ])

    // Bilibili video URL upgrades to in-app videoRef even when allowLinks is false
    expect(
      parseCommentRichText('原版：https://www.bilibili.com/video/BV1Ab411c7mD/?p=2&t=30。'),
    ).toEqual([
      { type: 'text', text: '原版：' },
      { type: 'videoRef', text: 'BV1Ab411c7mD', videoId: 'BV1Ab411c7mD' },
      { type: 'text', text: '。' },
    ])
  })

  it('emits safe https/http links when allowLinks is true while blocking javascript/data/file protocols and trimming trailing punctuation', () => {
    expect(
      parseCommentRichText(
        '曲谱下载 (https://example.com/score_(v2).pdf)，禁 javascript:alert(1) data:text/html,x file:///etc/passwd',
        { allowLinks: true, allowVideoRefs: true },
      ),
    ).toEqual([
      { type: 'text', text: '曲谱下载 (' },
      {
        type: 'link',
        text: 'https://example.com/score_(v2).pdf',
        href: 'https://example.com/score_(v2).pdf',
      },
      {
        type: 'text',
        text: ')，禁 javascript:alert(1) data:text/html,x file:///etc/passwd',
      },
    ])
  })

  it('matches @mentions with real positive MIDs using longest-prefix-first (spaces, hyphens, dots) while rejecting invalid MIDs and partial ASCII words (Sprint 22)', () => {
    const mentions = {
      'Alice': '1001',
      'Alice Smith': '1002',
      '滑稽子-': '1418029998',
      'Dr. John Doe': '2003',
      '坏数据零': '0',
      '坏数据非数字': 'abc',
    }

    expect(
      parseCommentRichText(
        '回复 @Alice Smith 和 @Alice 与 @滑稽子-：致谢 @Dr. John Doe，忽略 @AliceBob @普通路人 @坏数据零 @坏数据非数字 test@Alice',
        mentions,
      ),
    ).toEqual([
      { type: 'text', text: '回复 ' },
      { type: 'mention', text: '@Alice Smith', name: 'Alice Smith', mid: '1002' },
      { type: 'text', text: ' 和 ' },
      { type: 'mention', text: '@Alice', name: 'Alice', mid: '1001' },
      { type: 'text', text: ' 与 ' },
      { type: 'mention', text: '@滑稽子-', name: '滑稽子-', mid: '1418029998' },
      { type: 'text', text: '：致谢 ' },
      { type: 'mention', text: '@Dr. John Doe', name: 'Dr. John Doe', mid: '2003' },
      { type: 'text', text: '，忽略 ' },
      { type: 'mention', text: '@AliceBob', name: 'AliceBob' },
      { type: 'text', text: ' ' },
      { type: 'mention', text: '@普通路人', name: '普通路人' },
      { type: 'text', text: ' ' },
      { type: 'mention', text: '@坏数据零', name: '坏数据零' },
      { type: 'text', text: ' ' },
      { type: 'mention', text: '@坏数据非数字', name: '坏数据非数字' },
      { type: 'text', text: ' test@Alice' },
    ])

    // Supports options object combining emotes + mentions and nickname colliding with option key
    expect(parseCommentRichText('致谢 @emotes', { emotes: '9988' })).toEqual([
      { type: 'text', text: '致谢 ' },
      { type: 'mention', text: '@emotes', name: 'emotes', mid: '9988' },
    ])
  })
})
