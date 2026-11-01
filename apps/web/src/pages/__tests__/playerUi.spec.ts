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
  await view.get('[aria-label="分辨率"]').setValue('32')
  expect(view.emitted('quality')).toEqual([[32]])
  expect(view.emitted('audioQuality')).toBeUndefined()
  await view.get('[aria-label="音轨质量"]').setValue('30216')
  expect(view.emitted('audioQuality')).toEqual([[30216]])
  expect(view.findAll('[aria-label="分辨率"] option').map(o => o.text())).toEqual(['1080P', '480P'])
  view.unmount()
})


it('closes the plugin list with Escape after a list reorder or child page removed focus',async()=>{const view=mount(PlayerView,{props,global:{stubs:{WebVideoSurface:true}},slots:{plugins:'<button>Effect</button>'},attachTo:document.body});await view.get('[aria-label="插件列表"]').trigger('click');(document.activeElement as HTMLElement|null)?.blur();document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await view.vm.$nextTick();expect(view.find('[role=dialog]').exists()).toBe(false);view.unmount()})
