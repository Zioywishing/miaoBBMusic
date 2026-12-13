import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { buildCommandItems, filterCommands } from '@/components/command/commandRegistry'
import {
  isSceneMatchingActiveNodes,
  resolveApplicableSceneNodes,
  stripTransientNodeFields,
  useAudioScenesStore,
} from '@/stores/audioScenes'
import type { AudioScene } from '@/types/app'

describe('Audio Chain Scenes store & Law 1 plugin-agnostic invariants', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('contains ZERO hardcoded plugin IDs across all Core scene files (Law 1)', () => {
    const srcRoot = join(process.cwd(), 'src')
    const forbiddenPrefix = 'org.' + 'miaobb.'
    const files = [
      'stores/audioScenes.ts',
      'components/PlayerPluginList.vue',
      'components/command/commandRegistry.ts',
      'components/command/CommandPalette.vue',
      'services/NativeServices.ts',
      'App.vue',
      'types/app.ts',
    ]
    for (const rel of files) {
      const content = readFileSync(join(srcRoot, rel), 'utf8')
      expect(content.includes(forbiddenPrefix), `${rel} must not contain hardcoded plugin IDs`).toBe(false)
    }
  })

  it('strips transient instanceId and rejects $host while preserving parameters & configuration', () => {
    const cleaned = stripTransientNodeFields([
      {
        pluginId: 'vendor.alpha',
        nodeId: 'filter',
        instanceId: 'ephemeral-uuid-1',
        parameters: { gain: 3.5, bad: Number.NaN },
        configuration: { preset: 'warm', nested: { on: true } },
      },
      {
        pluginId: '$host',
        nodeId: 'internal',
        instanceId: 'ephemeral-uuid-2',
      },
    ])

    expect(cleaned).toEqual([
      {
        pluginId: 'vendor.alpha',
        nodeId: 'filter',
        parameters: { gain: 3.5 },
        configuration: { preset: 'warm', nested: { on: true } },
      },
    ])
    expect('instanceId' in cleaned[0]!).toBe(false)
  })

  it('matches active audio nodes structurally while ignoring transient instanceId and key ordering', () => {
    const scene: AudioScene = {
      id: 'scene-1',
      name: '深夜听歌',
      createdAt: 1,
      updatedAt: 2,
      nodes: [
        {
          pluginId: 'vendor.one',
          nodeId: 'node-a',
          parameters: { low: -2, high: 1 },
          configuration: { b: 2, a: 1 },
        },
      ],
    }

    expect(
      isSceneMatchingActiveNodes(scene, [
        {
          pluginId: 'vendor.one',
          nodeId: 'node-a',
          instanceId: 'completely-different-runtime-id',
          parameters: { high: 1, low: -2 },
          configuration: { a: 1, b: 2 },
        },
      ]),
    ).toBe(true)

    expect(
      isSceneMatchingActiveNodes(scene, [
        {
          pluginId: 'vendor.one',
          nodeId: 'node-a',
          instanceId: 'id-2',
          parameters: { high: 2, low: -2 },
          configuration: { a: 1, b: 2 },
        },
      ]),
    ).toBe(false)
  })

  it('degrades gracefully on partial disabled plugins and returns empty applicable list when all are disabled', () => {
    const scene: AudioScene = {
      id: 'scene-2',
      name: '现场组合',
      createdAt: 1,
      updatedAt: 2,
      nodes: [
        { pluginId: 'vendor.enabled', nodeId: 'proc-1', parameters: { mix: 0.4 } },
        { pluginId: 'vendor.disabled', nodeId: 'proc-2', parameters: { gain: 2 } },
        { pluginId: 'vendor.missing', nodeId: 'proc-3' },
      ],
    }

    const partial = resolveApplicableSceneNodes(scene, [
      { enabled: true, manifest: { id: 'vendor.enabled', nodes: [{ id: 'proc-1' }] } },
      { enabled: false, manifest: { id: 'vendor.disabled', nodes: [{ id: 'proc-2' }] } },
    ])
    expect(partial.applicable).toHaveLength(1)
    expect(partial.applicable[0]!.pluginId).toBe('vendor.enabled')
    expect(partial.applicable[0]!.instanceId).toBeTruthy()
    expect(partial.applicable[0]!.parameters).toEqual({ mix: 0.4 })
    expect(partial.skippedCount).toBe(2)

    const allUnavailable = resolveApplicableSceneNodes(scene, [
      { enabled: false, manifest: { id: 'vendor.enabled', nodes: [{ id: 'proc-1' }] } },
    ])
    expect(allUnavailable.applicable).toHaveLength(0)
    expect(allUnavailable.skippedCount).toBe(3)
  })

  it('registers saved scenes and 全部直通 in Ctrl+K command registry when playback session is active', () => {
    const store = useAudioScenesStore()
    const scene: AudioScene = {
      id: 'scene-night',
      name: '深夜听歌',
      createdAt: 100,
      updatedAt: 200,
      nodes: [{ pluginId: 'vendor.fx', nodeId: 'main', parameters: { drive: 0.5 } }],
    }
    store.setItems([scene])
    expect(store.hasScenes).toBe(true)

    const applyAudioScene = vi.fn()
    const bypassAudioChain = vi.fn()
    const items = buildCommandItems({
      query: '',
      currentPath: '/home',
      themeMode: 'light',
      hasSession: true,
      playing: true,
      canNext: false,
      audioFocusMode: false,
      danmakuEnabled: false,
      subtitleEnabled: false,
      sleepTimerMode: 'off',
      sleepTimerFormatted: '',
      navigate: vi.fn(),
      setThemeMode: vi.fn(),
      togglePlayback: vi.fn(),
      playNext: vi.fn(),
      toggleAudioFocus: vi.fn(),
      toggleDanmaku: vi.fn(),
      toggleSubtitles: vi.fn(),
      selectSleepTimer: vi.fn(),
      openPlugins: vi.fn(),
      audioScenes: store.items,
      activeAudioNodeCount: 1,
      applyAudioScene,
      bypassAudioChain,
    })

    const sceneCmd = filterCommands(items, '深夜听歌')[0]!
    expect(sceneCmd.id).toBe('playback:scene:scene-night')
    expect(sceneCmd.title).toBe('声效场景：深夜听歌')
    void sceneCmd.run()
    expect(applyAudioScene).toHaveBeenCalledWith(scene)

    const bypassCmd = filterCommands(items, '全部直通')[0]!
    expect(bypassCmd.id).toBe('playback:scene-bypass')
    void bypassCmd.run()
    expect(bypassAudioChain).toHaveBeenCalledTimes(1)
  })
})
