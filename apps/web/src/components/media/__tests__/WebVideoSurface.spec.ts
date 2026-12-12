import { mount } from '@vue/test-utils'
import { nextTick } from 'vue'
import { expect, it, vi } from 'vitest'
import WebVideoSurface from '@/components/media/WebVideoSurface.vue'
import { SERVICES_KEY } from '@/services/context'

it('retains the poster until the pipeline draws its first frame, rather than trusting metadata readiness', async () => {
  const attach = vi.fn(), detach = vi.fn()
  const view = mount(WebVideoSurface, {
    props: { epoch: 1, posterUrl: '/poster.jpg', sessionKey: 'v1:p1' },
    global: { provide: { [SERVICES_KEY]: { webPipeline: { attach, detach } } } },
  })
  const canvas = view.get('canvas').element as HTMLCanvasElement
  expect(attach).toHaveBeenCalledWith(canvas)
  expect(canvas.width).toBe(0)
  expect(view.attributes('data-frame-ready')).toBe('false')
  await view.setProps({ width: 1920, height: 1080 })
  expect(view.get('.video-poster').classes()).not.toContain('is-painted')
  canvas.width = 1920; canvas.height = 1080
  await Promise.resolve(); await nextTick()
  expect(view.attributes('data-frame-ready')).toBe('true')
  expect(view.get('.video-poster').classes()).toContain('is-painted')
  await view.setProps({ fullscreen: true })
  expect(view.get('canvas').element).toBe(canvas)
  expect(canvas.width).toBe(1920)
  view.unmount()
  expect(detach).toHaveBeenCalledWith(canvas)
})

it('waits for the current playback epoch before attaching, so old queued frames cannot replace the poster', async () => {
  const attach = vi.fn(), detach = vi.fn()
  const view = mount(WebVideoSurface, { props: { epoch: 0, posterUrl: '/poster.jpg' }, global: { provide: { [SERVICES_KEY]: { webPipeline: { attach, detach } } } } })
  expect(attach).not.toHaveBeenCalled()
  await view.setProps({ epoch: 2 })
  expect(attach).toHaveBeenCalledOnce()
  await view.setProps({ epoch: 3 })
  expect(attach).toHaveBeenCalledOnce()
  view.unmount()
  expect(detach).toHaveBeenCalledOnce()
})

it('resets painted state and clears stale canvas dimensions when sessionKey switches to a new track', async () => {
  const attach = vi.fn(), detach = vi.fn()
  const view = mount(WebVideoSurface, {
    props: { epoch: 1, posterUrl: '/poster-a.jpg', sessionKey: 'v1:p1' },
    global: { provide: { [SERVICES_KEY]: { webPipeline: { attach, detach } } } },
  })
  const canvas = view.get('canvas').element as HTMLCanvasElement
  canvas.width = 1280; canvas.height = 720
  await Promise.resolve(); await nextTick()
  expect(view.attributes('data-frame-ready')).toBe('true')

  // Switching to a new sessionKey resets painted and clears stale dimensions
  await view.setProps({ sessionKey: 'v2:p1', posterUrl: '/poster-b.jpg' })
  expect(view.attributes('data-frame-ready')).toBe('false')
  expect(canvas.width).toBe(0)
  expect(canvas.height).toBe(0)

  // Drawing the new track's first frame marks painted = true again
  canvas.width = 1920; canvas.height = 1080
  await Promise.resolve(); await nextTick()
  expect(view.attributes('data-frame-ready')).toBe('true')
  view.unmount()
})
