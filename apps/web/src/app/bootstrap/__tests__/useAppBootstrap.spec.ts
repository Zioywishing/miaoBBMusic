import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it } from 'vitest'
import { MockNativeTransport } from '@test/MockNativeTransport'
import { useAppBootstrap } from '@/app/bootstrap/useAppBootstrap'
import { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useFavoriteStore } from '@/stores/favorites'
import { useModelStore } from '@/stores/models'
import { useSettingsStore } from '@/stores/settings'

describe('useAppBootstrap', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('hydrates every shared store from Native', async () => {
    const services = new NativeServices(new MockNativeTransport())
    const bootstrap = useAppBootstrap(services)

    await bootstrap.start()

    expect(bootstrap.ready.value).toBe(true)
    expect(useAuthStore().user?.displayName).toBe('喵春')
    expect(useFavoriteStore().tree.nodes).toHaveLength(2)
    expect(useModelStore().models).toHaveLength(3)
    expect(useSettingsStore().settings.resumePlayback).toBe(true)
  })

  it('re-hydrates after a native event sequence gap', async () => {
    const transport = new MockNativeTransport()
    const services = new NativeServices(transport)
    const bootstrap = useAppBootstrap(services)
    await bootstrap.start()

    await services.favorites.createFolder({ label: '子目录', parentNodeId: 'folder-ktv' })
    await Promise.resolve()

    expect(useFavoriteStore().tree.nodes[0].nodes[0].label).toBe('子目录')
  })
})
