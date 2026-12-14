import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import CommentItem from '@/components/comments/CommentItem.vue'
import CommentSection from '@/components/comments/CommentSection.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import type { CommentModel } from '@/types/comments'

function makeComment(overrides: Partial<CommentModel> = {}): CommentModel {
  return {
    rpid: 1001,
    root: 0,
    parent: 0,
    memberMid: '10001',
    memberName: '测试评论者',
    memberAvatar: '',
    memberLevel: 5,
    isUp: false,
    isPinned: false,
    message: '回复 @滑稽子- 和 @Alice Smith，问下 @普通路人 怎么看',
    emotes: {},
    pictures: [],
    mentions: {
      '滑稽子-': '1418029998',
      'Alice Smith': '20002',
      '假用户': '0',
    },
    likeCount: 12,
    liked: false,
    upLiked: false,
    replyCount: 0,
    ctime: 1_710_000_000,
    location: null,
    repliesPreview: [],
    ...overrides,
  }
}

describe('Sprint 22 Pillar 1: Comment @mention real MID space jump', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('renders matched @mentions as clickable .mention-jump buttons with real data-mid and keeps unmatched/invalid as plain spans', async () => {
    const parentClick = vi.fn()
    const wrapper = mount(CommentItem, {
      props: {
        comment: makeComment({
          message: '回复 @滑稽子- 与 @Alice Smith，不是 @普通路人 也不是 @假用户',
        }),
      },
      attrs: {
        onClick: parentClick,
      },
    })

    const jumpButtons = wrapper.findAll('[data-testid="comment-mention-jump"]')
    expect(jumpButtons).toHaveLength(2)
    expect(jumpButtons[0]!.text()).toBe('@滑稽子-')
    expect(jumpButtons[0]!.attributes('data-mid')).toBe('1418029998')
    expect(jumpButtons[0]!.attributes('aria-label')).toBe('前往 滑稽子- 空间')
    expect(jumpButtons[1]!.text()).toBe('@Alice Smith')
    expect(jumpButtons[1]!.attributes('data-mid')).toBe('20002')

    const plainSpans = wrapper.findAll('span.seg-mention')
    expect(plainSpans.map((el) => el.text())).toEqual(['@普通路人', '@假用户'])

    await jumpButtons[0]!.trigger('click')
    await jumpButtons[1]!.trigger('click')
    expect(wrapper.emitted('openUser')).toEqual([['1418029998'], ['20002']])
    // @click.stop prevents bubbling click to ancestor
    expect(parentClick).not.toHaveBeenCalled()

    wrapper.unmount()
  })

  it('bubbles @mention clicks from nested sub-replies and navigates to /space/{mid} inside CommentSection', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const transport = new MockNativeTransport({ jobTickMs: 1 })
    const services = new NativeServices(transport, mockWebPipeline)

    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: defineComponent({ template: '<div />' }) },
        { path: '/space/:mid', component: defineComponent({ template: '<div />' }) },
      ],
    })
    await router.push('/')
    await router.isReady()
    const pushSpy = vi.spyOn(router, 'push')

    const section = mount(CommentSection, {
      props: {
        videoId: 'video-1',
        aid: 100001,
      },
      global: {
        plugins: [pinia, router],
        provide: { [SERVICES_KEY as symbol]: services },
      },
    })
    await flushPromises()

    // MockNativeTransport seeds a sub-reply with message "回复 @乐迷小安：01:23 ..." and mentions: { 乐迷小安: "20001" }
    const mentionBtn = section.get('[data-testid="comment-mention-jump"]')
    expect(mentionBtn.text()).toBe('@乐迷小安')
    expect(mentionBtn.attributes('data-mid')).toBe('20001')

    await mentionBtn.trigger('click')
    expect(pushSpy).toHaveBeenCalledWith('/space/20001')
    expect(section.emitted('navigateAway')).toBeTruthy()

    section.unmount()
  })
})
