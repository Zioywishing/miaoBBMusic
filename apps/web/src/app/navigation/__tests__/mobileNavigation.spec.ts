import { afterEach, expect, it, vi } from 'vitest'
import { createRouter, createWebHashHistory } from 'vue-router'
import { handleBack, navigateBack, registerBackHandler } from '@/app/navigation/back'
import { mount } from '@vue/test-utils'
import { defineComponent, nextTick } from 'vue'
import { createPinia } from 'pinia'
import { useMobileNavigation } from '@/app/navigation/useMobileNavigation'
import { useAppStore } from '@/stores/app'
import { usePlayerStore } from '@/stores/player'

const routers: ReturnType<typeof createRouter>[] = []
async function routerAt(path: string) {
  window.history.replaceState(null, '', '/#/home')
  const router = createRouter({ history: createWebHashHistory(), routes: ['/home', '/search', '/history', '/favorites', '/settings', '/space/:mid', '/player', '/video/:videoId'].map(path => ({ path, component: { template: '<div />' }, ...(path==='/player'?{meta:{player:true},children:[{path:'plugins/:pluginId',component:{template:'<div />'}}]}:{}) })) })
  routers.push(router)
  await router.push(path)
  await router.isReady()
  return router
}
afterEach(() => {
  routers.splice(0).forEach(router => router.options.history.destroy())
  delete window.MiaoHost
  document.body.replaceChildren()
  vi.restoreAllMocks()
})

it('returns through actual page history without pushing another detail entry', async () => {
  const router = await routerAt('/favorites')
  await router.push('/video/BV123')
  await router.push('/player')
  const back = vi.spyOn(router, 'back')
  expect(navigateBack(router)).toBe(true)
  expect(back).toHaveBeenCalledOnce()
})

it('falls back for a direct player and backgrounds from the home root', async () => {
  const router = await routerAt('/player')
  const replace = vi.spyOn(router, 'replace')
  expect(navigateBack(router, '/video/BV123')).toBe(true)
  expect(replace).toHaveBeenCalledWith('/video/BV123')
  await router.replace('/home')
  expect(handleBack(router)).toBe(false)
})

it('dismisses a modal before a sidebar and leaves navigation untouched', async () => {
  const router = await routerAt('/player'), back = vi.spyOn(router, 'back')
  const sidebar = vi.fn(() => true), remove = registerBackHandler(sidebar)
  const dialog = document.createElement('dialog')
  dialog.setAttribute('open', '')
  const cancel = vi.fn((event: Event) => { event.preventDefault(); dialog.remove() })
  dialog.addEventListener('cancel', cancel)
  document.body.append(dialog)
  expect(handleBack(router)).toBe(true)
  expect(cancel).toHaveBeenCalledOnce()
  expect(sidebar).not.toHaveBeenCalled()
  expect(handleBack(router)).toBe(true)
  expect(sidebar).toHaveBeenCalledOnce()
  expect(back).not.toHaveBeenCalled()
  remove()
})

it('publishes media intent and attachment independently of app lifetime', async () => {
  const router = await routerAt('/home'), pinia = createPinia(), postMessage = vi.fn()
  window.MiaoHost = { postMessage }
  const view = mount(defineComponent({ setup() { useMobileNavigation(); return {} }, template: '<div />' }), { global: { plugins: [pinia, router] } })
  const app = useAppStore(pinia), player = usePlayerStore(pinia)
  player.replace({ sessionId: 'one', videoId: 'video', partId: 'part', title: 'Video', authorName: 'Author', durationMs: 60000, positionMs: 42000, playing: false, quality: 80 })
  app.replace('mobile', '1')
  player.attached = true
  await router.push('/player'); await nextTick()
  const latest = () => JSON.parse(postMessage.mock.calls.at(-1)![0])
  expect(latest()).toMatchObject({ type: 'playback', attached: true, playing: true, buffering: true })
  player.session!.playing = true; await nextTick()
  expect(latest()).toMatchObject({ playing: true, buffering: false })
  await router.push('/player/plugins/org.example.effect'); await nextTick()
  expect(latest()).toMatchObject({ attached: true, playing: true, buffering: false })
  player.playbackIntent = false; await nextTick()
  expect(latest()).toMatchObject({ attached: true, playing: false })
  player.attached = false
  await router.push('/favorites'); await nextTick()
  expect(latest()).toMatchObject({ attached: false, playing: false })
  view.unmount()
})
