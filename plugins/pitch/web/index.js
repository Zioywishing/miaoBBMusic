import {
  DEFAULT_SETTINGS,
  TARGET_LUFS_OPTIONS,
  createPitchProcessor,
  normalizeSettings,
} from './dsp.js'

const SETTINGS_KEY = 'configuration'

export function createPlan(_context, selection) {
  if (selection.nodeId !== 'pitch') throw Error('UNKNOWN_EFFECT')
  return {
    nodes: [{ id: 'pitch', nodeId: 'pitch' }],
    edges: [],
    inputs: [{ kind: 'audio', to: { node: 'pitch', port: 0 } }],
    outputs: [{ kind: 'audio', from: { node: 'pitch', port: 0 } }],
    order: { stage: 250 },
  }
}

export function createNode(id, context, configuration = {}) {
  if (id !== 'pitch') throw Error('UNKNOWN_NODE')
  const defaults = normalizeSettings({
    ...DEFAULT_SETTINGS,
    ...(context?.configuration ?? {}),
    ...(configuration ?? {}),
  })
  const processor = createPitchProcessor(defaults)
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
  if (method === 'plugin.loudness.targets') {
    return { items: TARGET_LUFS_OPTIONS.map((item) => ({ ...item })) }
  }
  throw Error('PLUGIN_METHOD_NOT_FOUND')
}

export async function dispose() {
  // Stateless plugin lifecycle; per-node processors clean up on node.dispose().
}
