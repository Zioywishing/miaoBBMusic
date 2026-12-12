import { mount } from '@vue/test-utils'
import { createPinia } from 'pinia'
import { defineComponent, nextTick } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, expect, it, vi } from 'vitest'
import { useMobileAppearance } from '@/app/navigation/useMobileAppearance'
import { useAppStore } from '@/stores/app'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'

afterEach(() => {
  delete window.MiaoHost
  document.documentElement.style.removeProperty('--surface')
  vi.unstubAllGlobals()
})

async function fixture(followSystem = false, connected = true) {
  let changed: ((event: MediaQueryListEvent) => void) | undefined
  const media = {
    matches: false,
    addEventListener: vi.fn((_type: string, callback: typeof changed) => { changed = callback }),
    removeEventListener: vi.fn(),
  }
  vi.stubGlobal('matchMedia', vi.fn(() => media))
  document.documentElement.style.setProperty('--surface', '#ffffff')
  const postMessage = vi.fn()
  if (connected) window.MiaoHost = { postMessage }
  const pinia = createPinia(), app = useAppStore(pinia), settings = useSettingsStore(pinia), player = usePlayerStore(pinia)
  settings.replace({ ...settings.settings, followSystem })
  app.replace('mobile', '1')
  const router = createRouter({ history: createMemoryHistory(), routes: [
    { path: '/search', component: { template: '<div />' } },
    { path: '/player', component: { template: '<div />' }, meta: { player: true }, children: [{ path: 'plugins/:pluginId', component: { template: '<div />' } }] },
  ] })
  await router.push('/search'); await router.isReady()
  const view = mount(defineComponent({ setup() { useMobileAppearance(); return {} }, template: '<div />' }), { global: { plugins: [pinia, router] } })
  return { view, router, settings, player, postMessage, media, changed: (matches: boolean) => changed?.({ matches } as MediaQueryListEvent), latest: () => JSON.parse(postMessage.mock.calls.at(-1)![0]) }
}

it('syncs system dark mode and explicit light mode using the actual page surface', async () => {
  const state = await fixture(true)
  try {
    expect(state.latest()).toEqual({ version: 1, type: 'appearance', dark: false, background: '#ffffff' })
    document.documentElement.style.setProperty('--surface', '#161616')
    state.changed(true); await nextTick()
    expect(state.latest()).toMatchObject({ dark: true, background: '#161616' })
    document.documentElement.style.setProperty('--surface', '#fafafa')
    state.settings.settings.followSystem = false; await nextTick()
    expect(state.latest()).toMatchObject({ dark: false, background: '#fafafa' })
  } finally { state.view.unmount() }
  expect(state.media.removeEventListener).toHaveBeenCalledWith('change', expect.any(Function))
})

it('keeps player system bars black through plugin routes and restores the page theme on return', async () => {
  const state = await fixture()
  try {
    state.player.replace({ sessionId: 'one', videoId: 'video', partId: 'part', title: 'Video', authorName: 'Author', durationMs: 60000, positionMs: 0, playing: false, quality: 80 })
    state.player.attached = true; state.player.expanded = true
    await state.router.push('/player'); await nextTick()
    expect(state.latest()).toMatchObject({ dark: true, background: '#000000' })
    const count = state.postMessage.mock.calls.length
    await state.router.push('/player/plugins/example'); await nextTick()
    expect(state.postMessage).toHaveBeenCalledTimes(count)
    state.player.attached = false; state.player.expanded = false
    await state.router.push('/search'); await nextTick()
    expect(state.latest()).toMatchObject({ dark: false, background: '#ffffff' })
  } finally { state.view.unmount() }
})

it('resends the resolved theme when the host becomes ready after the page', async () => {
  const state = await fixture(false, false)
  try {
    expect(state.postMessage).not.toHaveBeenCalled()
    window.MiaoHost = { postMessage: state.postMessage }
    window.dispatchEvent(new Event('miao-native-ready'))
    expect(state.latest()).toMatchObject({ type: 'appearance', dark: false, background: '#ffffff' })
  } finally { state.view.unmount() }
})
