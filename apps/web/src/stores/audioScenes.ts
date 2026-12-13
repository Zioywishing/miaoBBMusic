import { defineStore } from 'pinia'
import type { AudioNodeSelection, AudioScene, AudioSceneNode } from '@/types/app'

export const MAX_AUDIO_SCENES = 20

export interface InstalledPluginDescriptor {
  enabled: boolean
  manifest: {
    id: string
    name?: string
    nodes?: ReadonlyArray<{ id: string }>
  }
}

export interface SceneResolutionResult {
  applicable: AudioNodeSelection[]
  skippedCount: number
}

function clonePlainObject<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}

function canonicalizeValue(value: unknown): unknown {
  if (Array.isArray(value)) {
    return value.map(canonicalizeValue)
  }
  if (value !== null && typeof value === 'object') {
    const sorted: Record<string, unknown> = {}
    for (const key of Object.keys(value as Record<string, unknown>).sort()) {
      const child = (value as Record<string, unknown>)[key]
      if (child !== undefined) {
        sorted[key] = canonicalizeValue(child)
      }
    }
    return sorted
  }
  return value
}

function normalizeParameters(params?: Record<string, number>): Record<string, number> | undefined {
  if (!params) return undefined
  const entries = Object.entries(params).filter(([, v]) => typeof v === 'number' && Number.isFinite(v))
  if (entries.length === 0) return undefined
  const out: Record<string, number> = {}
  for (const [key, value] of entries) {
    out[key] = value
  }
  return out
}

function normalizeConfiguration(config?: Record<string, unknown>): Record<string, unknown> | undefined {
  if (!config || typeof config !== 'object' || Array.isArray(config)) return undefined
  const keys = Object.keys(config)
  if (keys.length === 0) return undefined
  return clonePlainObject(config)
}

function createInstanceId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID()
  }
  return `node-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`
}

export function stripTransientNodeFields(nodes: readonly AudioNodeSelection[]): AudioSceneNode[] {
  const result: AudioSceneNode[] = []
  for (const node of nodes) {
    const pluginId = node.pluginId.trim()
    const nodeId = node.nodeId.trim()
    if (!pluginId || !nodeId || pluginId === '$host') continue
    const parameters = normalizeParameters(node.parameters)
    const configuration = normalizeConfiguration(node.configuration)
    result.push({
      pluginId,
      nodeId,
      ...(parameters ? { parameters } : {}),
      ...(configuration ? { configuration } : {}),
    })
  }
  return result
}

function nodeStructuralSignature(node: AudioSceneNode | AudioNodeSelection): string {
  const parameters = normalizeParameters(node.parameters)
  const configuration = normalizeConfiguration(node.configuration)
  return JSON.stringify(
    canonicalizeValue({
      pluginId: node.pluginId.trim(),
      nodeId: node.nodeId.trim(),
      ...(parameters ? { parameters } : {}),
      ...(configuration ? { configuration } : {}),
    }),
  )
}

export function isSceneMatchingActiveNodes(
  scene: AudioScene,
  activeNodes: readonly AudioNodeSelection[],
): boolean {
  if (scene.nodes.length === 0 || scene.nodes.length !== activeNodes.length) {
    return false
  }
  for (let i = 0; i < scene.nodes.length; i += 1) {
    if (nodeStructuralSignature(scene.nodes[i]!) !== nodeStructuralSignature(activeNodes[i]!)) {
      return false
    }
  }
  return true
}

export function resolveApplicableSceneNodes(
  scene: AudioScene,
  installedPlugins: readonly InstalledPluginDescriptor[],
): SceneResolutionResult {
  const enabledMap = new Map<string, InstalledPluginDescriptor>()
  for (const plugin of installedPlugins) {
    if (plugin.enabled && plugin.manifest?.id) {
      enabledMap.set(plugin.manifest.id, plugin)
    }
  }

  const applicable: AudioNodeSelection[] = []
  let skippedCount = 0

  for (const node of scene.nodes) {
    const plugin = enabledMap.get(node.pluginId)
    if (!plugin) {
      skippedCount += 1
      continue
    }
    const declaredNodes = plugin.manifest.nodes
    if (declaredNodes && declaredNodes.length > 0 && !declaredNodes.some((item) => item.id === node.nodeId)) {
      skippedCount += 1
      continue
    }
    const parameters = normalizeParameters(node.parameters)
    const configuration = normalizeConfiguration(node.configuration)
    applicable.push({
      pluginId: node.pluginId,
      nodeId: node.nodeId,
      instanceId: createInstanceId(),
      ...(parameters ? { parameters } : {}),
      ...(configuration ? { configuration } : {}),
    })
  }

  return { applicable, skippedCount }
}

export const useAudioScenesStore = defineStore('audioScenes', {
  state: (): {
    items: AudioScene[]
    loaded: boolean
    loading: boolean
    error: string | null
  } => ({
    items: [],
    loaded: false,
    loading: false,
    error: null,
  }),
  getters: {
    hasScenes: (state): boolean => state.items.length > 0,
    atCapacity: (state): boolean => state.items.length >= MAX_AUDIO_SCENES,
  },
  actions: {
    setItems(items: readonly AudioScene[]) {
      this.items = [...items]
      this.loaded = true
      this.loading = false
      this.error = null
    },
    setLoading(loading: boolean) {
      this.loading = loading
    },
    setError(error: string | null) {
      this.error = error
      this.loading = false
    },
    reset() {
      this.items = []
      this.loaded = false
      this.loading = false
      this.error = null
    },
  },
})
