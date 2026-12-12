import { mount } from '@vue/test-utils'
import { expect, it } from 'vitest'
import { UiSwitch, UiSlider, UiSelect, UiSegmented, UiAccordion } from '@/components/ui'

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
