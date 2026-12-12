import { mount } from '@vue/test-utils'
import { defineComponent, onMounted, onUnmounted } from 'vue'
import { afterEach, expect, it, vi } from 'vitest'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import type { PlayerSessionView } from '@/pages/player/types'

const session: PlayerSessionView = { sessionId: 'session', videoId: 'video', partId: 'part', title: 'Video', authorName: 'Author', durationMs: 60000, positionMs: 10000, playing: true, quality: 80, positionLabel: '0:10', durationLabel: '1:00', qualityLabel: '1080P', nextQuality: 64 }
const props = { session, epoch: 1, desiredPlaying: true, playbackBuffering: false, volume: 1, volumeLabel: '100%', playbackRateLabel: '1×' }
afterEach(() => vi.useRealTimers())

it('loads enhancement UI only while the sidebar is open and restores focus on Escape', async () => {
  const start = vi.fn(), stop = vi.fn()
  const Settings = defineComponent({ setup() { onMounted(start); onUnmounted(stop); return {} }, template: '<button>插件设置</button>' })
  const view = mount(PlayerView, { props, global: { stubs: { WebVideoSurface: true } }, slots: { plugins: Settings }, attachTo: document.body })
  expect(start).not.toHaveBeenCalled()
  expect(view.find('[role=dialog]').exists()).toBe(false)
  await view.get('[aria-label="插件列表"]').trigger('click')
  expect(start).toHaveBeenCalledOnce()
  expect(view.get('[role=dialog]').attributes('aria-label')).toBe('播放器插件')
  await view.trigger('keydown', { key: 'Escape' })
  expect(stop).toHaveBeenCalledOnce()
  expect(document.activeElement).toBe(view.get('[aria-label="插件列表"]').element)
  view.unmount()
})

it('hides overlay controls during playback and leaves range keyboard interaction intact', async () => {
  vi.useFakeTimers()
  const view = mount(PlayerView, { props, global: { stubs: { WebVideoSurface: true } }, attachTo: document.body })
  await vi.advanceTimersByTimeAsync(2500)
  expect(view.classes()).toContain('controls-hidden')
  await view.trigger('pointermove')
  expect(view.classes()).not.toContain('controls-hidden')
  await view.trigger('keydown', { key: ' ' })
  expect(view.emitted('toggle')).toHaveLength(1)
  await view.get('[aria-label="播放进度"]').trigger('keydown', { key: 'ArrowRight' })
  expect(view.emitted('seek')).toBeUndefined()
  view.unmount()
  expect(vi.getTimerCount()).toBe(0)
})

it('offers actual resolution and audio options independently', async () => {
  const view = mount(PlayerView, { global: { stubs: { WebVideoSurface: true } }, props: { ...props, videoQualities: [{ value: 80, label: '1080P' }, { value: 32, label: '480P' }], audioQuality: 30280, audioQualities: [{ value: 30280, label: '高品质 · AAC' }, { value: 30216, label: '标准 · AAC' }] } })
  await view.get('[aria-label="分辨率"]').trigger('click')
  expect(view.findAll('[role="option"]').map(option => option.text())).toEqual(['1080P', '480P'])
  await view.findAll('[role="option"]')[1]!.trigger('click')
  expect(view.emitted('quality')).toEqual([[32]])
  expect(view.emitted('audioQuality')).toBeUndefined()
  await view.get('[aria-label="关闭插件"]').trigger('click')
  await view.get('[aria-label="音轨质量"]').trigger('click')
  await view.findAll('[role="option"]')[1]!.trigger('click')
  expect(view.emitted('audioQuality')).toEqual([[30216]])
  view.unmount()
})

it('keeps a seek draft through playback polling and commits it once on release', async () => {
  const view = mount(PlayerView, { props, global: { stubs: { WebVideoSurface: true } } })
  const slider = view.get('[aria-label="播放进度"]')
  await slider.trigger('pointerdown')
  ;(slider.element as HTMLInputElement).value = '40000'
  await slider.trigger('input')
  await view.setProps({ session: { ...session, positionMs: 11000, positionLabel: '0:11' } })
  expect((slider.element as HTMLInputElement).value).toBe('40000')
  expect(slider.attributes('aria-valuetext')).toBe('0:40 / 1:00')
  expect(view.emitted('seek')).toBeUndefined()
  await slider.trigger('change')
  expect(view.emitted('seek')).toEqual([[40000]])
  await view.setProps({ session: { ...session, positionMs: 12000, positionLabel: '0:12' } })
  expect((slider.element as HTMLInputElement).value).toBe('40000')
  await view.setProps({ epoch: 2, session: { ...session, positionMs: 40000, positionLabel: '0:40' } })
  await view.setProps({ session: { ...session, positionMs: 41000, positionLabel: '0:41' } })
  expect((slider.element as HTMLInputElement).value).toBe('41000')
  view.unmount()
})

it('cancels a seek draft on pointer cancellation, source replacement, or failure', async () => {
  const view = mount(PlayerView, { props, global: { stubs: { WebVideoSurface: true } } })
  const slider = view.get('[aria-label="播放进度"]')
  const preview = async () => { await slider.trigger('pointerdown'); (slider.element as HTMLInputElement).value = '40000'; await slider.trigger('input') }
  await preview(); await slider.trigger('pointercancel')
  expect((slider.element as HTMLInputElement).value).toBe('10000')
  expect(view.emitted('seek')).toBeUndefined()
  await preview(); await view.setProps({ session: { ...session, sessionId: 'next', positionMs: 2000 } })
  expect((slider.element as HTMLInputElement).value).toBe('2000')
  await preview(); await slider.trigger('change'); await view.setProps({ playbackError: 'Seek failed' })
  expect((slider.element as HTMLInputElement).value).toBe('2000')
  view.unmount()
})

it('commits native keyboard range input without requiring a pointer gesture', async () => {
  const view = mount(PlayerView, { props, global: { stubs: { WebVideoSurface: true } } })
  const slider = view.get('[aria-label="播放进度"]')
  ;(slider.element as HTMLInputElement).value = '11000'
  await slider.trigger('input'); await slider.trigger('change')
  expect(view.emitted('seek')).toEqual([[11000]])
  view.unmount()
})


it('closes the plugin list with Escape after a list reorder or child page removed focus',async()=>{const view=mount(PlayerView,{props,global:{stubs:{WebVideoSurface:true}},slots:{plugins:'<button>Effect</button>'},attachTo:document.body});await view.get('[aria-label="插件列表"]').trigger('click');(document.activeElement as HTMLElement|null)?.blur();document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await view.vm.$nextTick();expect(view.find('[role=dialog]').exists()).toBe(false);view.unmount()})
