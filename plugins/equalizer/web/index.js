import {
  DEFAULT_SETTINGS,
  PRESET_ORDER,
  PRESETS,
  createEqualizerProcessor,
  normalizeSettings,
} from './dsp.js'

const SETTINGS_KEY = 'configuration'

export function createPlan(_context, selection) {
  if (selection.nodeId !== 'eq') throw Error('UNKNOWN_EFFECT')
  return {
    nodes: [{ id: 'eq', nodeId: 'eq' }],
    edges: [],
    inputs: [{ kind: 'audio', to: { node: 'eq', port: 0 } }],
    outputs: [{ kind: 'audio', from: { node: 'eq', port: 0 } }],
    order: { stage: 300 },
  }
}

export function createNode(id, context, configuration = {}) {
  if (id !== 'eq') throw Error('UNKNOWN_NODE')
  const defaults = normalizeSettings({
    ...DEFAULT_SETTINGS,
    ...(context?.configuration ?? {}),
    ...(configuration ?? {}),
  })
  const processor = createEqualizerProcessor(defaults)
  return {
    process([input], parameters = {}, signal) {
      if (signal?.aborted) throw new DOMException('Cancelled', 'AbortError')
      if (!input || input.kind !== 'audio') throw Error('INVALID_AUDIO_INPUT')
      return processor.process(input, parameters)
    },
    dispose() {
      processor.reset()
    },
  }
}

async function readSettings(context) {
  const stored = await context?.storage?.get?.(SETTINGS_KEY)
  const merged = stored && typeof stored === 'object'
    ? stored
    : (context?.configuration ?? {})
  return normalizeSettings(merged, DEFAULT_SETTINGS)
}

export async function call(method, payload = {}, context) {
  if (method === 'plugin.settings.get') {
    return readSettings(context)
  }
  if (method === 'plugin.settings.set') {
    const current = await readSettings(context)
    const next = normalizeSettings(payload, current)
    await context?.storage?.put?.(SETTINGS_KEY, next)
    return next
  }
  if (method === 'plugin.presets.list') {
    return {
      items: PRESET_ORDER.map((key) => {
        const preset = PRESETS[key]
        return {
          id: preset.id,
          label: preset.label,
          bands: [...preset.bands],
          bassBoost: preset.bassBoost,
          stereoWidth: preset.stereoWidth,
        }
      }),
    }
  }
  throw Error('PLUGIN_METHOD_NOT_FOUND')
}

export async function dispose() {
  // Stateless plugin lifecycle; per-node processors clean up on node.dispose().
}
