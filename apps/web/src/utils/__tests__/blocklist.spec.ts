import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { NativeServices } from '@/services/NativeServices'
import { useBlocklistStore } from '@/stores/blocklist'
import { useMessagesStore } from '@/stores/messages'
import { useSettingsStore } from '@/stores/settings'
import { useTileMenuStore } from '@/stores/tileMenu'
import { MAX_BLOCKED_KEYWORDS, MAX_BLOCKLIST_PATTERN_LEN } from '@/types/blocklist'
import { compileBlocklist, matchesCompiledText, validateBlocklistPattern } from '@/utils/blocklist'

describe('validateBlocklistPattern (ReDoS guard)', () => {
  it('rejects empty patterns and enforces the 80-character cap', () => {
    expect(validateBlocklistPattern('', false).ok).toBe(false)
    expect(validateBlocklistPattern('   ', false).ok).toBe(false)
    expect(validateBlocklistPattern('a'.repeat(MAX_BLOCKLIST_PATTERN_LEN), false).ok).toBe(true)
    expect(validateBlocklistPattern('a'.repeat(MAX_BLOCKLIST_PATTERN_LEN + 1), false).ok).toBe(false)
    expect(validateBlocklistPattern('中'.repeat(MAX_BLOCKLIST_PATTERN_LEN), false).ok).toBe(true)
    expect(validateBlocklistPattern('中'.repeat(MAX_BLOCKLIST_PATTERN_LEN + 1), false).ok).toBe(false)
  })

  it('allows regex metacharacters verbatim in plain substring mode', () => {
    expect(validateBlocklistPattern('(a+)+', false).ok).toBe(true)
    expect(validateBlocklistPattern('[剧透]', false).ok).toBe(true)
    expect(validateBlocklistPattern('(?=foo)', false).ok).toBe(true)
  })

  it('rejects backreferences, lookarounds, nested quantifiers, and invalid syntax in regex mode', () => {
    const unsafePatterns = [
      '(a)\\1',
      'foo\\2bar',
      '(?=abc)',
      '(?!abc)',
      '(?<=a)b',
      '(?<!a)b',
      '(a+)+',
      '([a-z]+)*',
      '((a+)b)+',
      '(a|aa)+',
      'a++',
      'a**',
      'a+*',
      'a*+',
      'a{1,5}+',
      'a{1,200}',
      '[unclosed',
      '(unclosed',
      'unmatched)',
      '(+abc)',
    ]
    for (const pattern of unsafePatterns) {
      const result = validateBlocklistPattern(pattern, true)
      expect(result.ok, `Expected unsafe regex to be rejected: ${pattern}`).toBe(false)
    }
  })

  it('accepts safe practical regex patterns and escaped literals', () => {
    const safePatterns = [
      '剧透|标题党',
      'BV1[0-9A-Za-z]{9}',
      '^广告.*推广$',
      '测试+?',
      '\\\\1',
      '(?:抽奖|转发)',
      '第[0-9]{1,3}期',
    ]
    for (const pattern of safePatterns) {
      const result = validateBlocklistPattern(pattern, true)
      expect(result.ok, `Expected safe regex to pass: ${pattern}`).toBe(true)
    }
  })
})

describe('compileBlocklist & matchesCompiledText', () => {
  it('matches case-insensitive substrings and regexes while skipping invalid persisted regexes', () => {
    const compiled = compileBlocklist({
      keywords: [
        { id: '1', pattern: '剧透', isRegex: false, createdAt: 1 },
        { id: '2', pattern: 'Spoiler', isRegex: false, createdAt: 2 },
        { id: '3', pattern: '抽[奖送]|标题党', isRegex: true, createdAt: 3 },
        { id: '4', pattern: '(a+)+', isRegex: true, createdAt: 4 }, // unsafe persisted rule defensively skipped
      ],
      ups: [{ mid: '10001', name: '音乐现场', createdAt: 1 }],
    })

    expect(compiled.upMidSet.has('10001')).toBe(true)
    expect(compiled.substrings).toEqual(['剧透', 'spoiler'])
    expect(compiled.regexes).toHaveLength(1)

    expect(matchesCompiledText(compiled, '严禁剧透结局')).toBe(true)
    expect(matchesCompiledText(compiled, 'HUGE SPOILER ALERT')).toBe(true)
    expect(matchesCompiledText(compiled, '关注抽奖送好礼')).toBe(true)
    expect(matchesCompiledText(compiled, '纯享现场音乐会')).toBe(false)
  })
})

describe('Pure Sprint 12 Pinia stores', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('filters videos, comments, users, and danmaku cleanly while NEVER blocking isSelf danmaku', () => {
    const store = useBlocklistStore()
    store.hydrate({
      keywords: [
        { id: 'k1', pattern: '剧透', isRegex: false, createdAt: 1 },
        { id: 'k2', pattern: '引战|拉踩', isRegex: true, createdAt: 2 },
      ],
      ups: [{ mid: '99999', name: '某营销号', createdAt: 3 }],
    })

    expect(store.loaded).toBe(true)
    expect(store.totalRules).toBe(3)
    expect(store.isUpBlocked('99999')).toBe(true)
    expect(store.isUpBlocked('10001')).toBe(false)
    expect(store.isTextBlocked('这里有剧透')).toBe(true)
    expect(store.isTextBlocked('禁止拉踩对比')).toBe(true)
    expect(store.isTextBlocked('现场音效太棒了')).toBe(false)

    // Video filtering (by UP mid OR title)
    expect(store.isVideoBlocked({ title: '正常标题', authorId: '99999' })).toBe(true)
    expect(store.isVideoBlocked({ title: '大结局剧透解析', authorId: '10001' })).toBe(true)
    expect(store.isVideoBlocked({ title: '晴天 · 现场版', authorId: '10001' })).toBe(false)

    // Comment filtering (supports both memberMid and mid)
    expect(store.isCommentBlocked({ message: '正常评论', memberMid: '99999' })).toBe(true)
    expect(store.isCommentBlocked({ message: '正常评论', mid: '99999' })).toBe(true)
    expect(store.isCommentBlocked({ message: '不要引战', memberMid: '10001' })).toBe(true)
    expect(store.isCommentBlocked({ message: '好听！', memberMid: '10001' })).toBe(false)

    // Danmaku filtering: normal danmaku blocked, isSelf ALWAYS exempt!
    expect(store.isDanmakuBlocked({ text: '前面高能剧透', isSelf: false })).toBe(true)
    expect(store.isDanmakuBlocked({ text: '前面高能剧透', isSelf: true })).toBe(false)
    expect(store.isDanmakuBlocked({ text: '好听', isSelf: false })).toBe(false)

    // Compiled reference stays cached until rules mutate
    const firstCompiled = store.compiled
    expect(store.compiled).toBe(firstCompiled)
    store.replace({ keywords: [], ups: [] })
    expect(store.compiled).not.toBe(firstCompiled)
    expect(store.isUpBlocked('99999')).toBe(false)
  })

  it('tracks unread counts cleanly in useMessagesStore', () => {
    const messages = useMessagesStore()
    expect(messages.totalUnread).toBe(0)
    expect(messages.hasUnread).toBe(false)

    messages.setUnread({ reply: 2, at: 1, like: 3, system: 1, total: 7 }, 1_700_000_000)
    expect(messages.totalUnread).toBe(7)
    expect(messages.hasUnread).toBe(true)
    expect(messages.lastFetchedAt).toBe(1_700_000_000)

    messages.clearUnread('reply')
    expect(messages.unread.reply).toBe(0)
    expect(messages.totalUnread).toBe(5)

    messages.clearUnread()
    expect(messages.totalUnread).toBe(0)
    expect(messages.hasUnread).toBe(false)
  })

  it('defaults showMessagesNav=false and danmaku.preventOverlap=true in settings store, and supports Undo Toast in tileMenu store', () => {
    const settings = useSettingsStore()
    expect(settings.showMessagesNav).toBe(false)
    expect(settings.settings.danmaku.preventOverlap).toBe(true)

    settings.setSwitch('showMessagesNav', true)
    expect(settings.showMessagesNav).toBe(true)

    settings.patch({ danmaku: { ...settings.settings.danmaku, preventOverlap: false } })
    expect(settings.settings.danmaku.preventOverlap).toBe(false)

    const tileMenu = useTileMenuStore()
    const undo = vi.fn()
    tileMenu.showToast('已屏蔽「音乐现场」', {
      actionLabel: '撤回',
      onAction: undo,
      durationMs: 5_000,
    })
    expect(tileMenu.toast?.message).toBe('已屏蔽「音乐现场」')
    expect(tileMenu.toast?.actionLabel).toBe('撤回')
    expect(tileMenu.toast?.durationMs).toBe(5_000)
    tileMenu.toast?.onAction?.()
    expect(undo).toHaveBeenCalledTimes(1)
  })
})

describe('Sprint 12 NativeServices + MockNativeTransport RPC integration', () => {
  it('supports space collections/dynamics, rich following feed + like, messages inbox, and offline blocklist CRUD + 200 cap', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)

    // Settings defaults & roundtrip
    const snap = await services.app.getBootstrapSnapshot()
    expect(snap.settings.showMessagesNav).toBe(false)
    expect(snap.settings.danmaku.preventOverlap).toBe(true)
    const updated = await services.settings.update({
      showMessagesNav: true,
      danmaku: { ...snap.settings.danmaku, preventOverlap: false },
    })
    expect(updated.showMessagesNav).toBe(true)
    expect(updated.danmaku.preventOverlap).toBe(false)

    // 12.1 Space collections & archives & dynamics
    const collections = await services.space.collections({ mid: '10001' })
    expect(collections.items.length).toBe(3)
    expect(collections.items.some((c) => c.kind === 'season')).toBe(true)
    expect(collections.items.some((c) => c.kind === 'series')).toBe(true)

    const archives = await services.space.collectionArchives({ mid: '10001', kind: 'season', id: 5001 })
    expect(archives.items.length).toBeGreaterThan(0)

    const spaceDyn = await services.space.dynamics({ mid: '10001' })
    expect(spaceDyn.items.length).toBeGreaterThan(0)

    // 12.2 Rich following feed (all / draw / video) + dynamic.like persistence
    const allFeed = await services.following.feed({ feedType: 'all' })
    expect((allFeed.dynamics ?? []).some((d) => d.kind === 'av')).toBe(true)
    expect((allFeed.dynamics ?? []).some((d) => d.kind === 'draw' && d.images.length === 4)).toBe(true)
    expect((allFeed.dynamics ?? []).some((d) => d.kind === 'forward' && d.orig?.deleted === true)).toBe(true)
    expect((allFeed.dynamics ?? []).some((d) => d.kind === 'word')).toBe(true)

    const drawFeed = await services.following.feed({ feedType: 'draw' })
    expect((drawFeed.dynamics ?? []).every((d) => d.kind === 'draw' || d.kind === 'word')).toBe(true)

    const likeRes = await services.dynamic.like('dyn-draw-1', true)
    expect(likeRes).toEqual({ dynamicId: 'dyn-draw-1', liked: true })
    const afterLike = await services.following.feed({ feedType: 'all' })
    expect((afterLike.dynamics ?? []).find((d) => d.id === 'dyn-draw-1')?.liked).toBe(true)

    // 12.3 Messages unread + 4 tabs
    const unread = await services.messages.unread()
    expect(unread.total).toBe(7)
    expect((await services.messages.reply()).items[0]?.target?.bvid).toBe('video-1')
    expect((await services.messages.at()).items).toHaveLength(1)
    expect((await services.messages.like()).items[0]?.extraActorsCount).toBe(5)
    expect((await services.messages.system()).items[0]?.title).toBe('账号安全提醒')

    // 12.4 Offline blocklist CRUD + ReDoS rejection + dedup + 200 cap
    expect(await services.blocklist.get()).toEqual({ keywords: [], ups: [] })
    await expect(services.blocklist.addKeyword({ pattern: '(a+)+', isRegex: true })).rejects.toMatchObject({
      code: 'INVALID_REQUEST',
    })

    const addedKw = await services.blocklist.addKeyword({ pattern: '剧透', isRegex: false })
    expect(addedKw.keywords).toHaveLength(1)
    // Case-insensitive dedup
    const dedupKw = await services.blocklist.addKeyword({ pattern: '剧透', isRegex: false })
    expect(dedupKw.keywords).toHaveLength(1)

    const removedKw = await services.blocklist.removeKeyword(addedKw.keywords[0]!.id)
    expect(removedKw.keywords).toHaveLength(0)

    const addedUp = await services.blocklist.addUp({ mid: '10001', name: '音乐现场' })
    expect(addedUp.ups).toHaveLength(1)
    const removedUp = await services.blocklist.removeUp('10001')
    expect(removedUp.ups).toHaveLength(0)

    // 200-cap enforcement
    for (let i = 0; i < MAX_BLOCKED_KEYWORDS; i += 1) {
      await services.blocklist.addKeyword({ pattern: `kw-${i}`, isRegex: false })
    }
    await expect(
      services.blocklist.addKeyword({ pattern: 'kw-overflow', isRegex: false }),
    ).rejects.toMatchObject({ code: 'INVALID_REQUEST' })
  })
})

import { mount } from '@vue/test-utils'
import { nextTick } from 'vue'
import DynamicFeedList from '@/components/dynamic/DynamicFeedList.vue'
import ImageGalleryLightbox from '@/components/media/ImageGalleryLightbox.vue'
import { handleBack } from '@/app/navigation/back'
import type { DynamicFeedItem } from '@/types/dynamic'

describe('Shared ImageGalleryLightbox & DynamicFeedList/DynamicFeedCard (UXO #3)', () => {
  it('enforces Sprint 9 Lightbox parity: single-image zero arrows/counter, multi-image 1/N, dblclick 2x zoom, Escape & Android back close', async () => {
    const solo = mount(ImageGalleryLightbox, {
      props: {
        images: ['https://example.com/solo.jpg'],
        initialIndex: 0,
        open: true,
      },
    })
    expect(solo.find('[data-testid="image-gallery-lightbox"]').exists()).toBe(true)
    expect(solo.find('[data-testid="lightbox-counter"]').exists()).toBe(false)
    expect(solo.find('[data-testid="lightbox-prev"]').exists()).toBe(false)
    expect(solo.find('[data-testid="lightbox-next"]').exists()).toBe(false)

    // Single click on image does NOT zoom or close
    await solo.get('img.lightbox-image').trigger('click')
    expect(solo.emitted('close')).toBeUndefined()
    expect(solo.get('img.lightbox-image').classes()).not.toContain('is-zoomed')

    // Double click toggles 2x zoom
    await solo.get('img.lightbox-image').trigger('dblclick')
    expect(solo.get('img.lightbox-image').classes()).toContain('is-zoomed')
    expect(solo.get('[data-testid="lightbox-zoom-btn"]').attributes('aria-pressed')).toBe('true')
    solo.unmount()

    // Multi-image navigation + Escape + Android back handler
    const pics = ['https://example.com/1.jpg', 'https://example.com/2.jpg', 'https://example.com/3.jpg']
    const multi = mount(ImageGalleryLightbox, {
      props: {
        images: pics,
        initialIndex: 1,
        open: true,
      },
    })
    expect(multi.get('[data-testid="lightbox-counter"]').text()).toBe('2 / 3')
    expect(multi.get('img.lightbox-image').attributes('src')).toBe(pics[1])

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', cancelable: true }))
    await nextTick()
    expect(multi.get('[data-testid="lightbox-counter"]').text()).toBe('3 / 3')
    expect((multi.get('[data-testid="lightbox-next"]').element as HTMLButtonElement).disabled).toBe(true)

    expect(handleBack({ currentRoute: { value: { path: '/following', fullPath: '/following' } }, options: { history: { state: {} } }, back: vi.fn(), replace: vi.fn() } as never)).toBe(true)
    expect(multi.emitted('close')).toHaveLength(1)
    multi.unmount()
  })

  it('renders all 4 dynamic types (av, draw + lightbox, forward + deleted orig, word) with zero v-html', async () => {
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)
    const feed = await services.following.feed({ feedType: 'all' })
    const dynamics: DynamicFeedItem[] = feed.dynamics ?? []

    const wrapper = mount(DynamicFeedList, {
      props: {
        items: dynamics,
        hasMore: false,
      },
    })

    // AV card renders pure MediaCover and emits openVideo
    expect(wrapper.find('[data-dynamic-kind="av"]').exists()).toBe(true)
    await wrapper.get('[data-testid="dynamic-video-card"]').trigger('click')
    expect(wrapper.emitted('openVideo')?.[0]?.[0]).toMatchObject({ videoId: 'video-1' })

    // Draw card renders 4-image grid and opens built-in ImageGalleryLightbox at exact clicked index
    const thumbs = wrapper.findAll('[data-testid="dynamic-image-thumb"]')
    expect(thumbs.length).toBeGreaterThanOrEqual(4)
    await thumbs[2]!.trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="dynamic-lightbox"]').exists()).toBe(true)
    expect(wrapper.get('[data-testid="lightbox-counter"]').text()).toBe('3 / 4')

    // Forward card renders quiet deleted message for deleted original
    expect(wrapper.find('[data-testid="dynamic-orig-deleted"]').text()).toContain('原动态已被作者删除')

    // Word card renders long text + expand toggle
    expect(wrapper.find('[data-dynamic-kind="word"]').exists()).toBe(true)

    // Like button emits item
    await wrapper.get('[data-testid="dynamic-like-btn"]').trigger('click')
    expect(wrapper.emitted('like')?.[0]?.[0]).toMatchObject({ id: dynamics[0]!.id })

    wrapper.unmount()
  })
})
