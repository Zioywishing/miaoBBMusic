import { mockWebPipeline } from '@test/mockWebPipeline'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { useMessagesStore } from '@/stores/messages'
import { useFavoriteStore } from '@/stores/favorites'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'

describe('useAppBootstrap', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('hydrates core stores without loading plugins or scanning storage', async () => {
    const transport = new MockNativeTransport()
    const request = vi.spyOn(transport, 'request')
    const services = new NativeServices(transport, mockWebPipeline)
    const bootstrap = useAppBootstrap(services)

    await bootstrap.start()

    expect(bootstrap.ready.value).toBe(true)
    expect(useAuthStore().user?.displayName).toBe('喵春')
    expect(useFavoriteStore().tree.nodes).toHaveLength(2)
    expect(request.mock.calls.map(([method]) => method)).toEqual(['system.handshake', 'app.getCoreSnapshot', 'blocklist.get'])
    expect(useBlocklistStore().loaded).toBe(true)
    expect(useMessagesStore().totalUnread).toBe(0)
    expect(useSettingsStore().settings.resumePlayback).toBe(true)
  })

  it('re-hydrates after a native event sequence gap', async () => {
    const transport = new MockNativeTransport()
    const services = new NativeServices(transport, mockWebPipeline)
    const bootstrap = useAppBootstrap(services)
    await bootstrap.start()

    await services.favorites.createFolder({ label: '子目录', parentNodeId: 'folder-ktv' })
    await Promise.resolve()

    expect(useFavoriteStore().tree.nodes[0].nodes[0].label).toBe('子目录')
  })

  it('marks authStore.sessionExpired on auth.expired ONLY when authenticated (ignores anonymous guests)', async () => {
    const transport = new MockNativeTransport()
    const services = new NativeServices(transport, mockWebPipeline)
    const bootstrap = useAppBootstrap(services)
    await bootstrap.start()

    const authStore = useAuthStore()
    expect(authStore.status).toBe('authenticated')
    expect(authStore.sessionExpired).toBe(false)

    // Simulate expired cookie (-101 -> AUTH_REQUIRED) while still authenticated in UI
    vi.spyOn(transport, 'request').mockRejectedValueOnce({ code: 'AUTH_REQUIRED', retryable: false })
    await expect(services.watchLater.list()).rejects.toMatchObject({ code: 'AUTH_REQUIRED' })
    await Promise.resolve()
    expect(authStore.sessionExpired).toBe(true)

    // Anonymous guests hitting AUTH_REQUIRED must NOT trigger sessionExpired banner
    authStore.replace('anonymous', null)
    expect(authStore.sessionExpired).toBe(false)
    vi.spyOn(transport, 'request').mockRejectedValueOnce({ code: 'AUTH_REQUIRED', retryable: false })
    await expect(services.watchLater.list()).rejects.toMatchObject({ code: 'AUTH_REQUIRED' })
    await Promise.resolve()
    expect(authStore.sessionExpired).toBe(false)
    bootstrap.stop()
  })

  it('hydrates saved queue ONLY when restoreQueueOnLaunch is true and never auto-plays (Sprint 7 Law 5)', async () => {
    const transport = new MockNativeTransport()
    const services = new NativeServices(transport, mockWebPipeline)

    // Pre-seed saved queue and enable opt-in setting before cold start
    await services.settings.update({ restoreQueueOnLaunch: true })
    await services.queue.save({
      items: [
        { videoId: 'BV1restored01', partId: 'p1', title: '恢复曲目 A', authorName: 'UP A', durationMs: 210_000 },
        { videoId: 'BV1restored02', partId: 'p2', title: '恢复曲目 B', authorName: 'UP B', durationMs: 185_000 },
      ],
      currentIndex: 1,
      playMode: 'loop',
    })

    // Fresh Pinia simulates a cold launch
    setActivePinia(createPinia())
    const request = vi.spyOn(transport, 'request')
    const bootstrap = useAppBootstrap(services)
    await bootstrap.start()

    const methods = request.mock.calls.map(([method]) => method)
    expect(methods).toContain('queue.getSaved')
    expect(useQueueStore().items.map((item) => item.videoId)).toEqual(['BV1restored01', 'BV1restored02'])
    expect(useQueueStore().currentIndex).toBe(1)
    expect(useQueueStore().playMode).toBe('loop')
    // Strict zero auto-play invariant
    expect(usePlayerStore().session).toBeNull()

    // Subsequent hydrate refresh does NOT call queue.getSaved again
    request.mockClear()
    await bootstrap.refresh()
    expect(request.mock.calls.map(([method]) => method)).not.toContain('queue.getSaved')
    bootstrap.stop()
  })

  it('calls messages.unread STRICTLY ONLY when showMessagesNav is true and user is authenticated (Sprint 12 Law 5)', async () => {
    // Default showMessagesNav: false -> 0 messages.unread RPCs
    const transportOff = new MockNativeTransport()
    const requestOff = vi.spyOn(transportOff, 'request')
    const servicesOff = new NativeServices(transportOff, mockWebPipeline)
    const bootOff = useAppBootstrap(servicesOff)
    await bootOff.start()
    expect(requestOff.mock.calls.map(([m]) => m)).not.toContain('messages.unread')
    expect(useMessagesStore().totalUnread).toBe(0)
    bootOff.stop()

    // Opt-in showMessagesNav: true + authenticated -> hydrates unread count once
    const transportOn = new MockNativeTransport()
    const servicesOn = new NativeServices(transportOn, mockWebPipeline)
    await servicesOn.settings.update({ showMessagesNav: true })

    setActivePinia(createPinia())
    const requestOn = vi.spyOn(transportOn, 'request')
    const bootOn = useAppBootstrap(servicesOn)
    await bootOn.start()
    expect(requestOn.mock.calls.map(([m]) => m)).toContain('messages.unread')
    expect(useMessagesStore().totalUnread).toBeGreaterThan(0)
    bootOn.stop()
  })
})
