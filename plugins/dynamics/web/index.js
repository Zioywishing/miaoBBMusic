import {
  DEFAULT_SETTINGS,
  DYNAMICS_PRESETS,
  createDynamicsProcessor,
  normalizeSettings,
} from './dsp.js'

const SETTINGS_KEY = 'configuration'

export function createPlan(_context, selection) {
  if (selection.nodeId !== 'dynamics') throw Error('UNKNOWN_EFFECT')
  return {
    nodes: [{ id: 'dynamics', nodeId: 'dynamics' }],
    edges: [],
    inputs: [{ kind: 'audio', to: { node: 'dynamics', port: 0 } }],
    outputs: [{ kind: 'audio', from: { node: 'dynamics', port: 0 } }],
    order: { stage: 325 },
  }
}

export function createNode(id, context, configuration = {}) {
  if (id !== 'dynamics') throw Error('UNKNOWN_NODE')
  const defaults = normalizeSettings({
    ...DEFAULT_SETTINGS,
    ...(context?.configuration ?? {}),
    ...(configuration ?? {}),
  })
  const processor = createDynamicsProcessor(defaults)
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
    return { items: DYNAMICS_PRESETS.map((item) => ({ ...item })) }
  }
  throw Error('PLUGIN_METHOD_NOT_FOUND')
}

export async function dispose() {
  // Stateless plugin lifecycle; per-node processors clean up on node.dispose().
}
