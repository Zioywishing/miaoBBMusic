import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, ref } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import DynamicFeedList from '@/components/dynamic/DynamicFeedList.vue'
import FollowingPageView from '@/pages/following/components/FollowingPageView.vue'
import { useFollowingPage } from '@/pages/following/hooks/useFollowingPage'
import SpacePageView from '@/pages/space/components/SpacePageView.vue'
import { useSpacePage } from '@/pages/space/hooks/useSpacePage'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useCommentsStore } from '@/stores/comments'
import { useSettingsStore } from '@/stores/settings'
import type { DynamicFeedItem } from '@/types/dynamic'

const SNOWFLAKE_OID_64 = '1029384756192837465'

if (typeof HTMLDialogElement !== 'undefined') {
  if (!HTMLDialogElement.prototype.showModal) {
    HTMLDialogElement.prototype.showModal = function showModal() {
      this.setAttribute('open', '')
    }
  }
  if (!HTMLDialogElement.prototype.close) {
    HTMLDialogElement.prototype.close = function close() {
      this.removeAttribute('open')
    }
  }
}

function makeDynamicFixtures(): DynamicFeedItem[] {
  return [
    {
      id: 'dyn-av-1',
      kind: 'av',
      authorMid: '1001',
      authorName: '视频 UP',
      authorAvatarUrl: '',
      pubTimeLabel: '1小时前',
      pubTs: 1_700_000_000,
      title: '纯视频动态',
      text: '新投稿上线',
      emotes: {},
      images: [],
      video: {
        videoId: 'BV1xx411c7mD',
        bvid: 'BV1xx411c7mD',
        aid: 100001,
        title: '纯视频动态标题',
        authorName: '视频 UP',
        authorId: '1001',
        coverId: 'mock-cover-1',
        durationMs: 180_000,
        plays: 12_000,
        tone: 'amber',
      },
      commentCount: 15,
      forwardCount: 3,
      likeCount: 120,
      liked: false,
      orig: null,
      commentIdStr: '100001',
      commentType: 1,
    },
    {
      id: 'dyn-draw-1',
      kind: 'draw',
      authorMid: '1002',
      authorName: '摄影 UP',
      authorAvatarUrl: '',
      pubTimeLabel: '2小时前',
      pubTs: 1_700_000_000,
      title: '',
      text: '今天拍的九宫格',
      emotes: {},
      images: [{ url: 'https://i0.hdslb.com/draw-1.jpg', width: 800, height: 600 }],
      video: null,
      commentCount: 48,
      forwardCount: 5,
      likeCount: 300,
      liked: false,
      orig: null,
      commentIdStr: '300011',
      commentType: 11,
    },
    {
      id: 'dyn-fwd-video-1',
      kind: 'forward',
      authorMid: '1003',
      authorName: '转发 UP',
      authorAvatarUrl: '',
      pubTimeLabel: '30分钟前',
      pubTs: 1_700_000_000,
      title: '',
      text: '转发一条超棒的视频，评论区聊聊！',
      emotes: {},
      images: [],
      video: null,
      commentCount: 12,
      forwardCount: 2,
      likeCount: 64,
      liked: false,
      orig: {
        id: 'dyn-orig-1',
        kind: 'av',
        deleted: false,
        deletedReason: null,
        authorMid: '2001',
        authorName: '原作者',
        text: '原视频动态',
        emotes: {},
        images: [],
        video: {
          videoId: 'BV1origVideo1',
          bvid: 'BV1origVideo1',
          aid: 200001,
          title: '被转发的原视频',
          authorName: '原作者',
          authorId: '2001',
          coverId: 'mock-cover-2',
          durationMs: 240_000,
          plays: 90_000,
          tone: 'amber',
        },
      },
      commentIdStr: SNOWFLAKE_OID_64,
      commentType: 17,
    },
    {
      id: 'dyn-word-1',
      kind: 'word',
      authorMid: '1004',
      authorName: '文字 UP',
      authorAvatarUrl: '',
      pubTimeLabel: '10分钟前',
      pubTs: 1_700_000_000,
      title: '',
      text: '今晚直播见！',
      emotes: {},
      images: [],
      video: null,
      commentCount: 7,
      forwardCount: 1,
      likeCount: 25,
      liked: false,
      orig: null,
      commentIdStr: '1029384756192837466',
      commentType: 17,
    },
  ]
}

async function createEnv() {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()
  const auth = useAuthStore(pinia)
  auth.replace('authenticated', { userId: 'user-1', displayName: '测试用户', avatarId: '' })
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/following', component: defineComponent({ template: '<div />' }) },
      { path: '/space/:mid', component: defineComponent({ template: '<div />' }) },
      { path: '/video/:videoId', component: defineComponent({ template: '<div />' }) },
      { path: '/login', component: defineComponent({ template: '<div />' }) },
    ],
  })
  await router.push('/following')
  await router.isReady()
  return { pinia, services, router, transport }
}

afterEach(() => {
  vi.restoreAllMocks()
})

describe('Sprint 16 Pillar 3: Dynamic comments drawer, 64-bit oidStr & Top-Layer Lightbox', () => {
  it('routes pure av dynamics to video page while opening real drawers for draw (11), word (17), and forward-video (17) with 0 precision loss on 19-digit oidStr', async () => {
    const { pinia, services, router } = await createEnv()
    // Even if user disabled Watch Page comments globally, dynamic drawer MUST still show via forceShow!
    useSettingsStore(pinia).patch({ showComments: false })

    const listSpy = vi.spyOn(services.comments, 'list')
    const items = makeDynamicFixtures()

    const wrapper = mount(DynamicFeedList, {
      props: { items },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })

    const cards = wrapper.findAll('.dynamic-card')
    expect(cards).toHaveLength(4)

    // 1. Pure av dynamic -> emits openComments('BV1xx411c7mD'), does NOT open drawer
    await cards[0]!.get('[data-testid="dynamic-comment-btn"]').trigger('click')
    expect(wrapper.emitted('openComments')?.[0]).toEqual(['BV1xx411c7mD'])
    expect(wrapper.find('[data-testid="dynamic-comments-drawer"]').exists()).toBe(false)

    // 2. Draw dynamic (type=11) -> opens drawer with oidStr='300011', replyType=11, single heading only!
    await cards[1]!.get('[data-testid="dynamic-comment-btn"]').trigger('click')
    await flushPromises()
    const drawDrawer = wrapper.get('[data-testid="dynamic-comments-drawer"]')
    expect(drawDrawer.findAll('h2').map((h) => h.text())).toEqual(['评论 · 48'])
    expect(listSpy).toHaveBeenCalledWith(
      expect.objectContaining({ oidStr: '300011', replyType: 11 }),
    )
    const commentsStore = useCommentsStore(pinia)
    expect(commentsStore.byVideo['dyn:11:300011']).toBeDefined()

    // Close drawer before next check
    await drawDrawer.get('[aria-label="关闭"]').trigger('click')
    expect(wrapper.find('[data-testid="dynamic-comments-drawer"]').exists()).toBe(false)

    // 3. Forward dynamic forwarding a video -> opens THIS forward dynamic's own type=17 drawer with EXACT 19-digit SNOWFLAKE_OID_64!
    expect(String(Number(SNOWFLAKE_OID_64))).not.toBe(SNOWFLAKE_OID_64) // Confirm > MAX_SAFE_INTEGER
    await cards[2]!.get('[data-testid="dynamic-comment-btn"]').trigger('click')
    await flushPromises()

    expect(listSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ oidStr: SNOWFLAKE_OID_64, replyType: 17 }),
    )
    expect(commentsStore.byVideo[`dyn:17:${SNOWFLAKE_OID_64}`]).toBeDefined()
    expect(wrapper.get('[data-testid="dynamic-comments-drawer"] h2').text()).toBe('评论 · 12')

    // Clicking the quoted original video inside the forward card STILL emits openVideo for BV1origVideo1
    await cards[2]!.get('[data-testid="dynamic-orig-video"]').trigger('click')
    expect(wrapper.emitted('openVideo')?.[0]?.[0]).toMatchObject({ videoId: 'BV1origVideo1' })

    // 4. Word dynamic (type=17) -> opens drawer with exact 19-digit oidStr
    await cards[3]!.get('[data-testid="dynamic-comment-btn"]').trigger('click')
    await flushPromises()
    expect(listSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ oidStr: '1029384756192837466', replyType: 17 }),
    )

    wrapper.unmount()
  })

  it('opens ImageGalleryLightbox as a native <dialog showModal()> Top-Layer above UiDrawer, and Escape/cancel closes ONLY Lightbox or Emoji Popover', async () => {
    const { pinia, services, router } = await createEnv()
    const items = makeDynamicFixtures()

    vi.spyOn(services.comments, 'list').mockResolvedValue({
      aid: 0,
      oidStr: SNOWFLAKE_OID_64,
      replyType: 17,
      total: 1,
      next: 1,
      nextOffset: null,
      isEnd: true,
      pinned: null,
      items: [
        {
          rpid: 9001,
          parent: 0,
          root: 0,
          memberMid: '555',
          memberName: '热心网友',
          memberAvatar: '',
          memberLevel: 6,
          isUp: false,
          isPinned: false,
          upLiked: false,
          message: '配图来了！推荐看看 BV1xx411c7mD',
          likeCount: 9,
          liked: false,
          replyCount: 0,
          ctime: 1_700_000_000,
          location: '',
          emotes: {},
          pictures: ['https://i0.hdslb.com/cmt-img-1.jpg', 'https://i0.hdslb.com/cmt-img-2.jpg'],
          repliesPreview: [],
        },
      ],
    })

    const showModalSpy = vi.spyOn(HTMLDialogElement.prototype, 'showModal')
    const wrapper = mount(DynamicFeedList, {
      props: { items },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })

    // Open forward dynamic comment drawer
    const cards = wrapper.findAll('.dynamic-card')
    await cards[2]!.get('[data-testid="dynamic-comment-btn"]').trigger('click')
    await flushPromises()
    const drawerCallsBefore = showModalSpy.mock.calls.length
    expect(drawerCallsBefore).toBeGreaterThanOrEqual(1)

    // 1. Open comment image Lightbox -> MUST be native <dialog> opened with showModal() ABOVE UiDrawer
    const thumb = wrapper.get('.picture-thumb')
    await thumb.trigger('click')
    await flushPromises()

    const lightbox = wrapper.get('[data-testid="comment-lightbox"]')
    expect(lightbox.element.tagName).toBe('DIALOG')
    expect(lightbox.attributes('open')).toBeDefined()
    expect(showModalSpy.mock.calls.length).toBeGreaterThan(drawerCallsBefore)

    // Pressing Escape / firing cancel on Lightbox closes ONLY Lightbox, keeping UiDrawer open!
    await lightbox.trigger('cancel')
    await flushPromises()
    expect(wrapper.find('[data-testid="comment-lightbox"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="dynamic-comments-drawer"]').exists()).toBe(true)

    // 2. Open Emoji UiPopover inside UiDrawer -> native <dialog> cancel (Chromium CloseWatcher) closes ONLY popover, keeping UiDrawer open!
    const emojiTrigger = wrapper.get('[aria-label="选择表情"]')
    await emojiTrigger.trigger('click')
    await flushPromises()
    expect(wrapper.find('.ui-popover-content').exists()).toBe(true)

    const drawerDialogEl = wrapper.get('[data-testid="dynamic-comments-drawer"]').element as HTMLDialogElement
    const cancelEv = new Event('cancel', { cancelable: true })
    drawerDialogEl.dispatchEvent(cancelEv)
    await flushPromises()
    expect(cancelEv.defaultPrevented).toBe(true)
    expect(wrapper.find('.ui-popover-content').exists()).toBe(false)
    expect(wrapper.find('[data-testid="dynamic-comments-drawer"]').exists()).toBe(true)

    // Re-open Emoji UiPopover and verify window capture Escape + paired CloseWatcher cancel ALSO keep UiDrawer open!
    await emojiTrigger.trigger('click')
    await flushPromises()
    expect(wrapper.find('.ui-popover-content').exists()).toBe(true)
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', cancelable: true }))
    drawerDialogEl.dispatchEvent(new Event('cancel', { cancelable: true }))
    await flushPromises()
    expect(wrapper.find('.ui-popover-content').exists()).toBe(false)
    expect(wrapper.find('[data-testid="dynamic-comments-drawer"]').exists()).toBe(true)

    // 2b. S17-UX2-03: A leaving .ui-popover-content (.popover-motion-leave-active) MUST NOT block a fast 2nd Escape cancel from closing UiDrawer!
    const leavingGhost = document.createElement('div')
    leavingGhost.className = 'ui-popover-content popover-motion-leave-active popover-motion-leave-to'
    drawerDialogEl.appendChild(leavingGhost)
    drawerDialogEl.dispatchEvent(new Event('cancel', { cancelable: true }))
    await flushPromises()
    expect(wrapper.find('[data-testid="dynamic-comments-drawer"]').exists()).toBe(false)

    // Re-open drawer to verify 3. Clicking a comment author / videoRef closes drawer BEFORE navigating away (0 ghost backdrops)
    await cards[2]!.get('[data-testid="dynamic-comment-btn"]').trigger('click')
    await flushPromises()
    const pushSpy = vi.spyOn(router, 'push')
    await wrapper.get('[data-testid="comment-video-ref"]').trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="dynamic-comments-drawer"]').exists()).toBe(false)
    expect(pushSpy).toHaveBeenCalledWith('/video/BV1xx411c7mD')

    wrapper.unmount()
  })

  it('syncs commentCount in real time on post & delete with exact 64-bit oidStr across DynamicFeedList, Following, and Space', async () => {
    const { pinia, services, router } = await createEnv()
    const postSpy = vi.spyOn(services.comments, 'post')
    const deleteSpy = vi.spyOn(services.comments, 'delete')
    const likeSpy = vi.spyOn(services.comments, 'like')
    const items = makeDynamicFixtures()

    vi.spyOn(services.comments, 'list').mockResolvedValue({
      aid: 0,
      oidStr: SNOWFLAKE_OID_64,
      replyType: 17,
      total: 12,
      next: 1,
      nextOffset: null,
      isEnd: true,
      pinned: null,
      items: [],
    })
    postSpy.mockResolvedValue({
      rpid: 99001,
      parent: 0,
      root: 0,
      memberMid: 'user-1',
      memberName: '测试用户',
      memberAvatar: '',
      memberLevel: 5,
      isUp: false,
      isPinned: false,
      upLiked: false,
      message: '动态评论来啦',
      likeCount: 0,
      liked: false,
      replyCount: 0,
      ctime: 1_700_000_100,
      location: '',
      emotes: {},
      pictures: [],
      repliesPreview: [],
    })
    likeSpy.mockResolvedValue({ rpid: 99001, liked: true })
    deleteSpy.mockResolvedValue({ aid: 0, oidStr: SNOWFLAKE_OID_64, replyType: 17, rpid: 99001, deleted: true })

    // Mount real FollowingPage host (useFollowingPage + FollowingPageView, mirroring following/index.vue)
    vi.spyOn(services.following, 'portal').mockResolvedValue([])
    vi.spyOn(services.following, 'feed').mockResolvedValue({
      items: [],
      dynamics: items,
      offset: '',
      hasMore: false,
    })

    const FollowingHost = defineComponent({
      components: { FollowingPageView },
      setup() {
        const { vm, actions } = useFollowingPage(services, (to) => { void router.push(to) })
        void actions.ensureLoaded()
        return { vm, actions }
      },
      template: '<FollowingPageView :model="vm" />',
    })

    const followingWrapper = mount(FollowingHost, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    const fwdCard = followingWrapper.findAll('.dynamic-card')[2]!
    expect(fwdCard.get('[data-testid="dynamic-comment-btn"]').text()).toContain('12')

    await fwdCard.get('[data-testid="dynamic-comment-btn"]').trigger('click')
    await flushPromises()

    // Post comment -> oidStr verbatim, both drawer title and card footer increment 12 -> 13!
    await followingWrapper.get('.composer-input').setValue('动态评论来啦')
    await followingWrapper.get('form.composer').trigger('submit')
    await flushPromises()

    expect(postSpy).toHaveBeenCalledWith(
      expect.objectContaining({ oidStr: SNOWFLAKE_OID_64, replyType: 17, message: '动态评论来啦' }),
    )
    expect(followingWrapper.get('[data-testid="dynamic-comments-drawer"] h2').text()).toBe('评论 · 13')
    expect(followingWrapper.findAll('.dynamic-card')[2]!.get('[data-testid="dynamic-comment-btn"]').text()).toContain('13')

    // Like own comment -> oidStr verbatim!
    await followingWrapper.get('[data-testid="dynamic-comments-drawer"] [aria-label="点赞评论"]').trigger('click')
    await flushPromises()
    expect(likeSpy).toHaveBeenCalledWith(
      expect.objectContaining({ oidStr: SNOWFLAKE_OID_64, replyType: 17, rpid: 99001, liked: true }),
    )

    // Delete own comment (two-tap confirm) -> oidStr verbatim, both drawer title and card footer decrement 13 -> 12!
    await followingWrapper.get('[data-testid="dynamic-comments-drawer"] [aria-label="删除评论"]').trigger('click')
    await followingWrapper.get('[data-testid="dynamic-comments-drawer"] .delete-confirm-btn').trigger('click')
    await flushPromises()
    expect(deleteSpy).toHaveBeenCalledWith(
      expect.objectContaining({ oidStr: SNOWFLAKE_OID_64, replyType: 17, rpid: 99001 }),
    )
    expect(followingWrapper.get('[data-testid="dynamic-comments-drawer"] h2').text()).toBe('评论 · 12')
    expect(followingWrapper.findAll('.dynamic-card')[2]!.get('[data-testid="dynamic-comment-btn"]').text()).toContain('12')
    followingWrapper.unmount()

    // Verify SpacePage host (useSpacePage + SpacePageView, mirroring space/index.vue) also syncs commentCount!
    vi.spyOn(services.space, 'profile').mockResolvedValue({
      mid: '1003',
      name: '转发 UP',
      avatarId: '',
      topPhotoId: null,
      sign: '测试简介',
      level: 6,
      fans: 1000,
      followingCount: 10,
      archiveCount: 5,
      likeNum: 500,
      following: false,
    })
    vi.spyOn(services.space, 'videos').mockResolvedValue({
      mid: '1003',
      items: [],
      page: 1,
      pageSize: 20,
      total: 0,
      hasMore: false,
    })
    vi.spyOn(services.space, 'dynamics').mockResolvedValue({
      items: [items[2]!],
      offset: '',
      hasMore: false,
    })

    const SpaceHost = defineComponent({
      components: { SpacePageView },
      setup() {
        const mid = ref('1003')
        const { vm, actions } = useSpacePage(services, mid, (to) => { void router.push(to) })
        void actions.load()
        actions.setTab('dynamics')
        return { vm, actions }
      },
      template: '<SpacePageView :model="vm" />',
    })

    const spaceWrapper = mount(SpaceHost, {
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    const spaceCard = spaceWrapper.get('.dynamic-card')
    expect(spaceCard.get('[data-testid="dynamic-comment-btn"]').text()).toContain('12')
    await spaceCard.get('[data-testid="dynamic-comment-btn"]').trigger('click')
    await flushPromises()

    await spaceWrapper.get('.composer-input').setValue('空间动态评论')
    await spaceWrapper.get('form.composer').trigger('submit')
    await flushPromises()

    expect(spaceWrapper.get('[data-testid="dynamic-comments-drawer"] h2').text()).toBe('评论 · 13')
    expect(spaceWrapper.get('.dynamic-card [data-testid="dynamic-comment-btn"]').text()).toContain('13')
    spaceWrapper.unmount()
  })
})
