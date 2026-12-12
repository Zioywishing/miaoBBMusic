import { mount } from '@vue/test-utils'
import { nextTick } from 'vue'
import { expect, it, vi } from 'vitest'
import WebVideoSurface from '@/components/media/WebVideoSurface.vue'
import { SERVICES_KEY } from '@/services/context'

it('retains the poster until the pipeline draws its first frame, rather than trusting metadata readiness', async () => {
  const attach = vi.fn(), detach = vi.fn()
  const view = mount(WebVideoSurface, {
    props: { epoch: 1, posterUrl: '/poster.jpg' },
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
