import { mount } from '@vue/test-utils'
import { expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { EditorialTabs, UiSwitch, UiSlider, UiSelect, UiSegmented, UiAccordion } from '@/components/ui'

it('exposes switch state and emits the checked value from the native keyboard control', async () => {
  const view = mount(UiSwitch, { props: { modelValue: false }, attrs: { 'aria-label': '启用效果' }, attachTo: document.body })
  await view.get('input').setValue(true)
  expect(view.emitted('update:modelValue')).toEqual([[true]])
  await view.setProps({ disabled: true })
  expect((view.get('input').element as HTMLInputElement).disabled).toBe(true)
  view.unmount()
})
it('keeps numeric slider input separate from committed changes', async () => {
  const view = mount(UiSlider, { props: { modelValue: .2, min: 0, max: 1, step: .01 }, attachTo: document.body })
  const input = view.get('input')
  ;(input.element as HTMLInputElement).value = '.45'
  await input.trigger('input')
  expect(view.emitted('update:modelValue')).toEqual([[.45]])
  expect(view.emitted('change')).toBeUndefined()
  await input.trigger('change')
  expect(view.emitted('change')).toEqual([[.45]])
  view.unmount()
})
it('selects by keyboard, skips disabled options, and consumes Escape before page navigation', async () => {
  const view = mount(UiSelect, { props: { modelValue: 1, items: [{ value: 1, label: '浅色' }, { value: 2, label: '不可用', disabled: true }, { value: 3, label: '跟随系统' }] }, attrs: { 'aria-label': '外观' }, attachTo: document.body })
  const button = view.get('[role=combobox]')
  await button.trigger('click')
  await button.trigger('keydown', { key: 'ArrowDown' })
  await button.trigger('keydown', { key: 'Enter' })
  expect(view.emitted('change')).toEqual([[3]])
  expect(button.attributes('aria-expanded')).toBe('false')
  await button.trigger('click')
  const event = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
  button.element.dispatchEvent(event)
  expect(event.defaultPrevented).toBe(true)
  expect(button.attributes('aria-expanded')).toBe('false')
  view.unmount()
})
it('preserves accordion content while toggling its accessible expanded state', async () => {
  const view = mount(UiAccordion, { props: { label: '离线任务' }, slots: { default: '<input value="保留内容" />' }, attachTo: document.body })
  const button = view.get('button')
  expect(button.attributes('aria-expanded')).toBe('false')
  await button.trigger('click')
  expect(button.attributes('aria-expanded')).toBe('true')
  expect(view.get('input').element.value).toBe('保留内容')
  view.unmount()
})

it('reuses existing segment button DOM nodes in-place when switching active value', async () => {
  const items = [{ value: 'a', label: '推荐' }, { value: 'b', label: '热门' }, { value: 'c', label: '音乐' }]
  const view = mount(UiSegmented, { props: { modelValue: 'a', items }, attrs: { 'aria-label': '分区' }, attachTo: document.body })
  const initialButtons = view.findAll('button').map((b) => b.element)
  expect(initialButtons).toHaveLength(3)
  expect(initialButtons[0]!.getAttribute('aria-pressed')).toBe('true')
  await view.setProps({ modelValue: 'b' })
  const nextButtons = view.findAll('button').map((b) => b.element)
  expect(nextButtons[0]).toBe(initialButtons[0])
  expect(nextButtons[1]).toBe(initialButtons[1])
  expect(nextButtons[2]).toBe(initialButtons[2])
  expect(nextButtons[1]!.getAttribute('aria-pressed')).toBe('true')
  view.unmount()
})

it('keeps select open across initial 220ms focus-scroll and closes on external scroll afterwards (UXD-01)', async () => {
  let now = 1000
  const nowSpy = vi.spyOn(performance, 'now').mockImplementation(() => now)
  const items = [
    { value: 'a', label: '选项 A' },
    { value: 'b', label: '选项 B' },
  ]
  const view = mount(UiSelect, { props: { modelValue: 'a', items }, attrs: { 'aria-label': '排序' }, attachTo: document.body })
  const button = view.get('[role=combobox]')
  await button.trigger('click')
  expect(button.attributes('aria-expanded')).toBe('true')

  // Focus-scroll 20ms after open must NOT close the select
  now = 1020
  document.dispatchEvent(new Event('scroll', { bubbles: true }))
  expect(button.attributes('aria-expanded')).toBe('true')

  // External scroll after 220ms closes the select cleanly
  now = 1300
  document.dispatchEvent(new Event('scroll', { bubbles: true }))
  expect(button.attributes('aria-expanded')).toBe('false')

  nowSpy.mockRestore()
  view.unmount()
})

it('does not fight menu scrollTop on option pointermove while still scrolling on keyboard nav and caps maxHeight at 320px (UXB-06)', async () => {
  const originalHeight = window.innerHeight
  Object.defineProperty(window, 'innerHeight', { configurable: true, value: 900 })
  const items = Array.from({ length: 12 }, (_, i) => ({ value: String(i), label: `长选项 ${i + 1}` }))
  const view = mount(UiSelect, { props: { modelValue: '0', items }, attrs: { 'aria-label': '分区' }, attachTo: document.body })
  const button = view.get('[role=combobox]')
  vi.spyOn(button.element, 'getBoundingClientRect').mockReturnValue({
    x: 20, y: 80, left: 20, top: 80, right: 220, bottom: 116, width: 200, height: 36, toJSON: () => ({}),
  } as DOMRect)

  await button.trigger('click')
  const menu = view.get('.ui-select-menu').element as HTMLElement
  expect(menu.style.maxHeight).toBe('320px')

  Object.defineProperty(menu, 'scrollHeight', { configurable: true, value: 480 })
  Object.defineProperty(menu, 'clientHeight', { configurable: true, value: 200 })
  const options = Array.from(menu.querySelectorAll<HTMLButtonElement>('.ui-select-option'))
  options.forEach((opt, idx) => {
    Object.defineProperty(opt, 'offsetTop', { configurable: true, value: idx * 40 })
    Object.defineProperty(opt, 'offsetHeight', { configurable: true, value: 40 })
  })

  // Simulate user wheel-scrolling to scrollTop = 160, then hovering option 0 -> scrollTop MUST stay 160
  menu.scrollTop = 160
  options[0]!.dispatchEvent(new MouseEvent('pointermove', { bubbles: true }))
  expect(menu.scrollTop).toBe(160)

  // Keyboard ArrowDown scrolls the active option into view
  await button.trigger('keydown', { key: 'ArrowDown' })
  expect(menu.scrollTop).toBe(40)

  Object.defineProperty(window, 'innerHeight', { configurable: true, value: originalHeight })
  view.unmount()
})

it('scrolls active EditorialTab horizontally into view and updates left/right scroll fade classes (UXB-09a)', async () => {
  const items = Array.from({ length: 8 }, (_, i) => ({ value: `tab-${i}`, label: `分类标签 ${i + 1}` }))
  const view = mount(EditorialTabs, {
    props: { modelValue: 'tab-0', items, ariaLabel: '分类' },
    attachTo: document.body,
  })
  const tablist = view.get('[role="tablist"]').element as HTMLElement
  Object.defineProperty(tablist, 'clientWidth', { configurable: true, value: 200 })
  Object.defineProperty(tablist, 'scrollWidth', { configurable: true, value: 640 })
  vi.spyOn(tablist, 'getBoundingClientRect').mockReturnValue({
    x: 0, y: 0, left: 0, top: 0, right: 200, bottom: 40, width: 200, height: 40, toJSON: () => ({}),
  } as DOMRect)

  const tabs = view.findAll('[role="tab"]')
  tabs.forEach((tab, idx) => {
    vi.spyOn(tab.element, 'getBoundingClientRect').mockImplementation(() => ({
      x: idx * 80 - tablist.scrollLeft,
      y: 0,
      left: idx * 80 - tablist.scrollLeft,
      top: 0,
      right: (idx + 1) * 80 - tablist.scrollLeft,
      bottom: 40,
      width: 80,
      height: 40,
      toJSON: () => ({}),
    } as DOMRect))
  })

  tablist.scrollLeft = 0
  await view.get('[role="tablist"]').trigger('scroll')
  expect(view.get('[role="tablist"]').classes()).toContain('has-right-fade')
  expect(view.get('[role="tablist"]').classes()).not.toContain('has-left-fade')

  // Switching to an off-screen tab scrolls horizontally into view with 28px padding
  await view.setProps({ modelValue: 'tab-5' })
  await nextTick()
  expect(tablist.scrollLeft).toBeGreaterThan(200)
  expect(view.get('[role="tablist"]').classes()).toContain('has-left-fade')
  expect(view.get('[role="tablist"]').classes()).toContain('has-right-fade')

  // Reaching end removes right fade
  await view.setProps({ modelValue: 'tab-7' })
  await nextTick()
  expect(tablist.scrollLeft).toBe(440)
  expect(view.get('[role="tablist"]').classes()).toContain('has-left-fade')
  expect(view.get('[role="tablist"]').classes()).not.toContain('has-right-fade')

  view.unmount()
})
