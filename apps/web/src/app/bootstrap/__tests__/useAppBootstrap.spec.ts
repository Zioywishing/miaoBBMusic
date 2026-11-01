import { mockWebPipeline } from '@test/mockWebPipeline'
import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useFavoriteStore } from '@/stores/favorites'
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
    expect(request.mock.calls.map(([method]) => method)).toEqual(['system.handshake', 'app.getCoreSnapshot'])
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
})
