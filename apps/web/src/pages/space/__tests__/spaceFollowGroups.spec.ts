import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, nextTick } from 'vue'
import { createMemoryHistory, createRouter, RouterView } from 'vue-router'
import { mockWebPipeline } from '@test/mockWebPipeline'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import SpacePage from '@/pages/space/index.vue'
import { SERVICES_KEY } from '@/services/context'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'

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

async function mountSpaceHost(
  mid: string,
  options: {
    currentUserMid?: string | null
    authenticated?: boolean
    followingProfile?: boolean
  } = {},
) {
  const pinia = createPinia()
  setActivePinia(pinia)
  const transport = new MockNativeTransport({ jobTickMs: 1 })
  const services = new NativeServices(transport, mockWebPipeline)
  await useAppBootstrap(services).start()

  if (options.followingProfile !== undefined) {
    const origProfile = services.space.profile.bind(services.space)
    vi.spyOn(services.space, 'profile').mockImplementation(async (targetMid) => {
      const p = await origProfile(targetMid)
      return { ...p, following: options.followingProfile! }
    })
  }

  const auth = useAuthStore(pinia)
  if (options.authenticated === false) {
    auth.replace('anonymous', null)
  } else {
    auth.replace('authenticated', {
      userId: options.currentUserMid ?? '10001',
      displayName: '我自己',
      avatarId: '',
    })
  }

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/space/:mid', component: SpacePage, props: true },
      { path: '/login', component: defineComponent({ template: '<div data-testid="login-view">login</div>' }) },
      { path: '/video/:videoId', component: defineComponent({ template: '<div />' }) },
    ],
  })

  await router.push(`/space/${encodeURIComponent(mid)}`)
  await router.isReady()

  const wrapper = mount(RouterView, {
    attachTo: document.body,
    global: {
      plugins: [pinia, router],
      provide: { [SERVICES_KEY as symbol]: services },
    },
  })
  await flushPromises()
  return { wrapper, services, router, pinia }
}

describe('Sprint 21 Pillar 3 — Follow Groups & Special Follow (-10) Server Management', () => {
  afterEach(() => {
    vi.useRealTimers()
    document.body.innerHTML = ''
  })

  it('enforces strict 0 DOM & 0 RPC gating on !isSelf spaces, followers tab, unfollowed/guest profiles, and exposes space-follow-group-btn only when !isSelf && following && authenticated', async () => {
    // 1. Other user space (not following) -> 0 DOM for space-follow-group-btn + 0 relation.tags RPC even when opening drawer!
    const otherUnfollowed = await mountSpaceHost('10002', {
      currentUserMid: '10001',
      followingProfile: false,
    })
    const tagsSpy1 = vi.spyOn(otherUnfollowed.services.relation, 'tags')
    expect(otherUnfollowed.wrapper.find('[data-testid="space-follow-group-btn"]').exists()).toBe(false)

    await otherUnfollowed.wrapper.get('[data-testid="space-following-trigger"]').trigger('click')
    await flushPromises()
    expect(otherUnfollowed.wrapper.find('[data-testid="relations-tag-bar"]').exists()).toBe(false)
    expect(otherUnfollowed.wrapper.find('[data-testid="relations-manage-tags-btn"]').exists()).toBe(false)
    expect(otherUnfollowed.wrapper.find('[data-testid="relation-row-group-btn"]').exists()).toBe(false)
    expect(tagsSpy1).toHaveBeenCalledTimes(0)
    otherUnfollowed.wrapper.unmount()

    // 2. Guest (unauthenticated) on other space -> 0 DOM for space-follow-group-btn & 0 relation.tags RPC
    const guestHost = await mountSpaceHost('10002', {
      authenticated: false,
      followingProfile: true,
    })
    const tagsSpy2 = vi.spyOn(guestHost.services.relation, 'tags')
    expect(guestHost.wrapper.find('[data-testid="space-follow-group-btn"]').exists()).toBe(false)
    expect(tagsSpy2).toHaveBeenCalledTimes(0)
    guestHost.wrapper.unmount()

    // 3. Self space -> 0 DOM for space-follow-group-btn, and followers tab has 0 DOM for tag bar & 0 relation.tags RPC!
    const selfHost = await mountSpaceHost('10003', { currentUserMid: '10003' })
    const tagsSpy3 = vi.spyOn(selfHost.services.relation, 'tags')
    expect(selfHost.wrapper.find('[data-testid="space-follow-group-btn"]').exists()).toBe(false)

    await selfHost.wrapper.get('[data-testid="space-fans-trigger"]').trigger('click')
    await flushPromises()
    expect(selfHost.wrapper.find('[data-testid="relations-tag-bar"]').exists()).toBe(false)
    expect(selfHost.wrapper.find('[data-testid="relations-manage-tags-btn"]').exists()).toBe(false)
    expect(selfHost.wrapper.find('[data-testid="relation-row-group-btn"]').exists()).toBe(false)
    expect(tagsSpy3).toHaveBeenCalledTimes(0)
    selfHost.wrapper.unmount()

    // 4. Authenticated viewing other followed UP -> space-follow-group-btn renders & opens FollowGroupDialog (assign)
    const otherFollowed = await mountSpaceHost('10002', {
      currentUserMid: '10001',
      followingProfile: true,
    })
    const tagsSpy4 = vi.spyOn(otherFollowed.services.relation, 'tags')
    const userTagsSpy = vi.spyOn(otherFollowed.services.relation, 'userTags')
    const groupBtn = otherFollowed.wrapper.find('[data-testid="space-follow-group-btn"]')
    expect(groupBtn.exists()).toBe(true)
    expect(tagsSpy4).toHaveBeenCalledTimes(0)

    await groupBtn.trigger('click')
    await flushPromises()
    expect(tagsSpy4).toHaveBeenCalledTimes(1)
    expect(userTagsSpy).toHaveBeenCalledWith('10002')
    expect(document.body.querySelector('[data-testid="follow-group-dialog"]')).not.toBeNull()
    expect(document.body.querySelector('[data-testid="follow-group-target-hint"]')?.textContent).toContain('10002'.length ? '选择关注分组' : '')
    otherFollowed.wrapper.unmount()
  })

  it('switches between 特别关注 (-10) and custom tags via real server tagMembers RPC, dims tag bar & shows honest scope hint on search, and restores selected tag on clear', async () => {
    vi.useFakeTimers()
    const { wrapper, services } = await mountSpaceHost('10003', { currentUserMid: '10003' })
    const tagsSpy = vi.spyOn(services.relation, 'tags')
    const membersSpy = vi.spyOn(services.relation, 'tagMembers')
    const followingsSpy = vi.spyOn(services.space, 'followings')

    await wrapper.get('[data-testid="space-following-trigger"]').trigger('click')
    await flushPromises()

    expect(tagsSpy).toHaveBeenCalledTimes(1)
    expect(wrapper.find('[data-testid="relations-tag-bar"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="relations-tag-pill-all"]').classes()).toContain('is-active')
    expect(wrapper.find('[data-testid="relations-tag-pill--10"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="relations-tag-pill-0"]').exists()).toBe(true)

    // Switch to 特别关注 (-10) -> real server relation.tagMembers RPC
    await wrapper.get('[data-testid="relations-tag-pill--10"]').trigger('click')
    await flushPromises()
    expect(membersSpy).toHaveBeenLastCalledWith({ tagId: -10, page: 1, pageSize: 20 })
    expect(wrapper.get('[data-testid="relations-tag-pill--10"]').classes()).toContain('is-active')
    expect(wrapper.findAll('[data-testid="relation-row-group-btn"]').length).toBeGreaterThan(0)

    // Type search keyword -> dims tag bar, highlights 全部关注, shows honest hint, calls full followings search
    const searchInput = wrapper.get('[data-testid="relations-search-input"]')
    await searchInput.setValue('吉他')
    vi.advanceTimersByTime(360)
    await flushPromises()

    expect(followingsSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ mid: '10003', keyword: '吉他', page: 1 }),
    )
    expect(wrapper.get('[data-testid="relations-tag-bar"]').classes()).toContain('is-search-dimmed')
    expect(wrapper.get('[data-testid="relations-tag-pill-all"]').classes()).toContain('is-active')
    expect(wrapper.get('[data-testid="relations-tag-pill--10"]').classes()).not.toContain('is-active')
    expect(wrapper.get('[data-testid="relations-search-scope-hint"]').text()).toBe('正在全部关注中搜索')

    // Clearing search restores previously selected 特别关注 (-10) tag seamlessly!
    await wrapper.get('[data-testid="relations-search-clear"]').trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="relations-search-scope-hint"]').exists()).toBe(false)
    expect(wrapper.get('[data-testid="relations-tag-bar"]').classes()).not.toContain('is-search-dimmed')
    expect(wrapper.get('[data-testid="relations-tag-pill--10"]').classes()).toContain('is-active')
    expect(membersSpy).toHaveBeenLastCalledWith({ tagId: -10, page: 1, pageSize: 20 })

    wrapper.unmount()
  })

  it('supports FollowGroupDialog assign mode: inline create (with duplicate 22106 humanized error), special follow toggle, save with re-entry guard, and list/count sync', async () => {
    const { wrapper, services } = await mountSpaceHost('10003', { currentUserMid: '10003' })
    const setTagsSpy = vi.spyOn(services.relation, 'setUserTags')
    const createTagSpy = vi.spyOn(services.relation, 'createTag')

    await wrapper.get('[data-testid="space-following-trigger"]').trigger('click')
    await flushPromises()

    // Click row-level group button on first followed UP
    const rowGroupBtn = wrapper.findAll('[data-testid="relation-row-group-btn"]')[0]!
    await rowGroupBtn.trigger('click')
    await flushPromises()

    expect(document.body.querySelector('[data-testid="follow-group-dialog"]')).not.toBeNull()
    expect(document.body.querySelector('[data-testid="follow-group-special-row"]')).not.toBeNull()

    // Duplicate tag name (22106 -> RELATION_TAG_DUPLICATE) displays clean humanized Chinese error!
    const existingCustomRow = document.body.querySelector<HTMLElement>('[data-testid="follow-group-option-row"]')
    const existingName = existingCustomRow?.querySelector('.group-row-name')?.textContent?.trim() ?? '特别关注'
    const inlineInput = wrapper.get('[data-testid="follow-group-inline-input"]')
    await inlineInput.setValue(existingName)
    await wrapper.get('[data-testid="follow-group-inline-submit"]').trigger('click')
    await flushPromises()
    expect(wrapper.get('[data-testid="follow-group-error"]').text()).toBe('分组名称已存在')

    // Valid new tag name creates tag & auto-checks it in assign mode!
    await inlineInput.setValue('现场演出')
    await wrapper.get('[data-testid="follow-group-inline-submit"]').trigger('click')
    await flushPromises()
    expect(createTagSpy).toHaveBeenLastCalledWith('现场演出')
    const createdRow = Array.from(document.body.querySelectorAll<HTMLElement>('[data-testid="follow-group-option-row"]'))
      .find((el) => el.textContent?.includes('现场演出'))
    expect(createdRow).toBeDefined()
    expect(createdRow!.classList.contains('is-checked')).toBe(true)

    // Ensure 特别关注 (-10) is checked (toggle if unchecked)
    const specialRow = document.body.querySelector<HTMLElement>('[data-testid="follow-group-special-row"]')!
    if (!specialRow.classList.contains('is-checked')) {
      const specialCb = specialRow.querySelector<HTMLElement>('m-checkbox')!
      specialCb.dispatchEvent(new Event('change', { bubbles: true }))
      await nextTick()
    }

    // Re-entry guard: trigger two rapid save clicks while setUserTags is pending -> only 1 RPC!
    let releaseSave!: () => void
    const origSetUserTags = services.relation.setUserTags.bind(services.relation)
    setTagsSpy.mockImplementationOnce(
      (input) =>
        new Promise((resolve) => {
          releaseSave = () => { void origSetUserTags(input).then(resolve) }
        }),
    )

    const saveBtn = wrapper.get('[data-testid="follow-group-save-btn"]')
    await saveBtn.trigger('click')
    await saveBtn.trigger('click')
    expect(setTagsSpy).toHaveBeenCalledTimes(1)

    releaseSave()
    await flushPromises()

    expect(document.body.querySelector('[data-testid="follow-group-dialog"]')).toBeNull()
    expect(wrapper.get('[data-testid="relations-feedback"]').text()).toBe('已设为特别关注')

    wrapper.unmount()
  })

  it('supports FollowGroupDialog manage mode: system tags (tagId <= 0) strictly 0 DOM edit/delete, custom inline rename (Escape cancels edit only), and delete confirm locking default focus on 取消', async () => {
    const { wrapper, services } = await mountSpaceHost('10003', { currentUserMid: '10003' })
    const renameSpy = vi.spyOn(services.relation, 'renameTag')
    const deleteSpy = vi.spyOn(services.relation, 'deleteTag')

    await wrapper.get('[data-testid="space-following-trigger"]').trigger('click')
    await flushPromises()

    // Open Manage mode from tag bar
    await wrapper.get('[data-testid="relations-manage-tags-btn"]').trigger('click')
    await flushPromises()

    expect(document.body.querySelector('[data-testid="follow-group-dialog"]')).not.toBeNull()

    // System tags (-10 & 0) MUST have strictly 0 DOM edit and delete buttons!
    const systemRows = Array.from(document.body.querySelectorAll<HTMLElement>('[data-testid="follow-group-system-row"]'))
    expect(systemRows.length).toBeGreaterThanOrEqual(2)
    for (const row of systemRows) {
      expect(Number(row.dataset.tagId)).toBeLessThanOrEqual(0)
      expect(row.querySelector('[data-testid="follow-group-rename-btn"]')).toBeNull()
      expect(row.querySelector('[data-testid="follow-group-delete-btn"]')).toBeNull()
    }

    // Custom tag row: inline rename + Escape cancels rename WITHOUT closing outer dialog!
    const customRow = wrapper.findAll('[data-testid="follow-group-manage-row"]')[0]!
    const customTagId = Number(customRow.attributes('data-tag-id'))
    expect(customTagId).toBeGreaterThan(0)

    await customRow.get('[data-testid="follow-group-rename-btn"]').trigger('click')
    await nextTick()
    const renameInput = wrapper.get('[data-testid="follow-group-rename-input"]')
    await renameInput.trigger('keydown', { key: 'Escape' })
    await nextTick()
    expect(wrapper.find('[data-testid="follow-group-rename-input"]').exists()).toBe(false)
    expect(document.body.querySelector('[data-testid="follow-group-dialog"]')).not.toBeNull()

    // Re-enter rename and save new name
    await wrapper.findAll('[data-testid="follow-group-manage-row"]')[0]!.get('[data-testid="follow-group-rename-btn"]').trigger('click')
    await nextTick()
    await wrapper.get('[data-testid="follow-group-rename-input"]').setValue('宝藏乐队')
    await wrapper.get('[data-testid="follow-group-rename-confirm"]').trigger('click')
    await flushPromises()
    expect(renameSpy).toHaveBeenCalledWith({ tagId: customTagId, name: '宝藏乐队' })
    expect(wrapper.text()).toContain('宝藏乐队')

    // Click delete -> opens confirmation dialog with honest copy & default focus strictly locked on 取消!
    await wrapper.findAll('[data-testid="follow-group-manage-row"]')[0]!.get('[data-testid="follow-group-delete-btn"]').trigger('click')
    await nextTick()
    await flushPromises()

    const deleteDialog = document.body.querySelector<HTMLElement>('[data-testid="follow-group-delete-dialog"]')
    expect(deleteDialog).not.toBeNull()
    expect(deleteDialog!.textContent).toContain('删除分组不会取消关注 UP 主')
    const cancelBtn = document.body.querySelector<HTMLButtonElement>('[data-testid="follow-group-delete-cancel"]')!
    expect(document.activeElement).toBe(cancelBtn)

    // Cancel invokes 0 deleteTag RPCs
    cancelBtn.click()
    await nextTick()
    expect(deleteSpy).toHaveBeenCalledTimes(0)
    expect(document.body.querySelector('[data-testid="follow-group-delete-dialog"]')).toBeNull()

    // Re-open delete confirm and confirm deletion
    await wrapper.findAll('[data-testid="follow-group-manage-row"]')[0]!.get('[data-testid="follow-group-delete-btn"]').trigger('click')
    await nextTick()
    const confirmBtn = document.body.querySelector<HTMLButtonElement>('[data-testid="follow-group-delete-confirm"]')!
    confirmBtn.click()
    await flushPromises()

    expect(deleteSpy).toHaveBeenCalledWith(customTagId)
    expect(document.body.querySelector('[data-testid="follow-group-delete-dialog"]')).toBeNull()
    expect(wrapper.find(`[data-testid="relations-tag-pill-${customTagId}"]`).exists()).toBe(false)

    wrapper.unmount()
  })
})
