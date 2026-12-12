import '@miaomusic/ui'
import { panelContext, request as call } from '@miaobb/plugin-sdk/panel'
import {
  DEFAULT_SETTINGS,
  EQ_FREQUENCIES,
  EQ_LABELS,
  PRESET_ORDER,
  PRESETS,
  detectPreset,
  normalizeSettings,
  parametersToSettings,
  settingsToParameters,
} from './dsp.js'

const PLUGIN_ID = 'org.miaobb.equalizer'
const NODE_ID = 'eq'
const el = (id) => document.getElementById(id)
const statusEl = el('status')

let playback = false
let hasSource = false
let busy = false
let changed = 0
let commitTimer
let persistTimer
let state = normalizeSettings(DEFAULT_SETTINGS)

const bandSliders = []
const bandOutputs = []

function notify(text, error = false) {
  statusEl.textContent = text
  statusEl.classList.toggle('error', error)
}

function formatDb(value) {
  const n = Number(value) || 0
  if (Math.abs(n) < 0.05) return '0.0 dB'
  return `${n > 0 ? '+' : ''}${n.toFixed(1)} dB`
}

async function failure(error) {
  const conflict = String(error).match(/PLUGIN_ORDER_CONFLICT:([a-zA-Z0-9._,-]+)/)?.[1]
  if (conflict) {
    try {
      const { items } = await call('plugins.list')
      const ids = new Set(conflict.split(','))
      const names = items.filter((p) => ids.has(p.manifest.id)).map((p) => `「${p.manifest.name}」`)
      notify(`${names.length ? names.join('与') : '所选插件'}的顺序要求存在冲突，当前播放未更改。`, true)
      return
    } catch {
      // fall through to generic message
    }
  }
  notify('暂时无法完成操作，请重试。', true)
}

async function run(action) {
  try {
    return await action()
  } catch (error) {
    await failure(error)
  }
}

function buildBandRows() {
  const list = el('band-list')
  list.replaceChildren()
  bandSliders.length = 0
  bandOutputs.length = 0

  EQ_FREQUENCIES.forEach((freq, index) => {
    const row = document.createElement('label')
    row.className = 'band-row'
    row.htmlFor = `band-${index}`

    const freqLabel = document.createElement('span')
    freqLabel.className = 'band-freq'
    freqLabel.textContent = EQ_LABELS[index]

    const slider = document.createElement('m-slider')
    slider.id = `band-${index}`
    slider.setAttribute('min', '-12')
    slider.setAttribute('max', '12')
    slider.setAttribute('step', '0.5')
    slider.setAttribute('value', '0')
    slider.setAttribute('aria-label', `${freq} Hz 增益`)

    const output = document.createElement('output')
    output.className = 'band-val'
    output.textContent = '0.0 dB'

    slider.oninput = () => {
      state.bands[index] = Number(slider.value)
      state.preset = detectPreset(state.bands, state.bassBoost, state.stereoWidth)
      scheduleChange()
    }

    row.append(freqLabel, slider, output)
    list.append(row)
    bandSliders.push(slider)
    bandOutputs.push(output)
  })
}

function renderPlaybackControls() {
  const enabled = el('enabled').checked
  const controlsDisabled = !enabled || busy || !hasSource

  el('enabled').disabled = busy || !hasSource
  el('presets').disabled = controlsDisabled
  el('bass').disabled = controlsDisabled
  el('width').disabled = controlsDisabled
  el('reset').disabled = controlsDisabled

  const detected = detectPreset(state.bands, state.bassBoost, state.stereoWidth)
  state.preset = detected
  el('presets').value = detected === 'custom' ? '' : detected
  el('preset-badge').hidden = detected !== 'custom'

  el('bass').value = String(state.bassBoost)
  el('bass-value').value = `${Math.round(state.bassBoost)}%`

  el('width').value = String(state.stereoWidth)
  el('width-value').value = `${Math.round(state.stereoWidth)}%`

  for (let i = 0; i < bandSliders.length; i++) {
    bandSliders[i].disabled = controlsDisabled
    bandSliders[i].value = String(state.bands[i])
    bandOutputs[i].value = formatDb(state.bands[i])
  }
}

function schedulePersist() {
  clearTimeout(persistTimer)
  const snapshot = normalizeSettings(state)
  persistTimer = setTimeout(() => {
    void call('plugin.settings.set', snapshot).catch(() => {})
  }, 300)
}

async function commit() {
  if (busy) return
  busy = true
  renderPlaybackControls()
  const ticket = changed
  try {
    const g = await call('player.getGraph')
    hasSource = Boolean(g.source)
    const node = g.nodes.find((n) => n.pluginId === PLUGIN_ID && n.nodeId === NODE_ID)
    const enabled = el('enabled').checked
    const parameters = settingsToParameters(state, true)
    let nodes
    if (enabled) {
      nodes = node
        ? g.nodes.map((n) => (n.instanceId === node.instanceId ? { ...n, parameters } : n))
        : [
            ...g.nodes,
            {
              pluginId: PLUGIN_ID,
              nodeId: NODE_ID,
              instanceId: crypto.randomUUID(),
              configuration: {},
              parameters,
            },
          ]
    } else {
      nodes = g.nodes.filter((n) => n.instanceId !== node?.instanceId)
    }
    await call(g.edges ? 'player.setGraph' : 'player.setNodes', {
      nodes,
      edges: g.edges,
      expectedRevision: g.graphRevision,
    })
    notify('')
  } catch (error) {
    await failure(error)
    await syncPlayback()
  } finally {
    busy = false
    renderPlaybackControls()
    if (ticket !== changed) void commit()
  }
}

function scheduleChange() {
  changed++
  renderPlaybackControls()
  schedulePersist()
  clearTimeout(commitTimer)
  commitTimer = setTimeout(() => {
    void commit()
  }, 80)
}

async function syncPlayback() {
  const g = await call('player.getGraph')
  hasSource = Boolean(g.source)
  const node = g.nodes.find((n) => n.pluginId === PLUGIN_ID && n.nodeId === NODE_ID)
  el('enabled').checked = Boolean(node)
  if (node?.parameters) {
    state = parametersToSettings(node.parameters, state)
  }
  renderPlaybackControls()
  if (!hasSource) {
    notify('请先播放一个视频。')
  }
}

function applyPreset(presetId) {
  const preset = PRESETS[presetId]
  if (!preset || presetId === 'custom') return
  state = normalizeSettings(
    {
      preset: preset.id,
      bands: [...preset.bands],
      bassBoost: preset.bassBoost,
      stereoWidth: preset.stereoWidth,
      limiter: state.limiter,
    },
    state,
  )
}

function renderSettingsControls() {
  const select = el('default-preset')
  select.value = PRESET_ORDER.includes(state.preset) ? state.preset : 'custom'
  el('limiter').checked = state.limiter !== false
}

async function init() {
  el(playback ? 'settings' : 'playback').remove()
  const stored = await call('plugin.settings.get')
  state = normalizeSettings(stored, DEFAULT_SETTINGS)

  if (playback) {
    el('playback').hidden = false
    buildBandRows()
    el('presets').items = PRESET_ORDER.map((key) => ({
      value: key,
      label: PRESETS[key].label,
    }))
    await syncPlayback()

    el('enabled').onchange = () => {
      changed++
      renderPlaybackControls()
      void commit()
    }

    el('presets').onchange = () => {
      const value = el('presets').value
      if (!value) return
      applyPreset(value)
      scheduleChange()
    }

    el('bass').oninput = () => {
      state.bassBoost = Number(el('bass').value)
      state.preset = detectPreset(state.bands, state.bassBoost, state.stereoWidth)
      scheduleChange()
    }

    el('width').oninput = () => {
      state.stereoWidth = Number(el('width').value)
      state.preset = detectPreset(state.bands, state.bassBoost, state.stereoWidth)
      scheduleChange()
    }

    el('reset').onclick = () => {
      applyPreset('flat')
      scheduleChange()
      notify('已重置为原声。')
    }
  } else {
    el('settings').hidden = false
    const select = el('default-preset')
    select.items = [
      ...PRESET_ORDER.map((key) => ({ value: key, label: PRESETS[key].label })),
      ...(state.preset === 'custom' ? [{ value: 'custom', label: '自定义' }] : []),
    ]
    renderSettingsControls()

    select.onchange = () =>
      run(async () => {
        const chosen = select.value
        if (chosen === 'custom') return
        applyPreset(chosen)
        state = normalizeSettings(await call('plugin.settings.set', state), DEFAULT_SETTINGS)
        select.items = PRESET_ORDER.map((key) => ({ value: key, label: PRESETS[key].label }))
        renderSettingsControls()
        notify('默认预设已保存。')
      })

    el('limiter').onchange = () =>
      run(async () => {
        state = normalizeSettings(
          await call('plugin.settings.set', { limiter: el('limiter').checked }),
          state,
        )
        renderSettingsControls()
        notify('已保存。')
      })

    el('restore-defaults').onclick = () =>
      run(async () => {
        el('restore-defaults').disabled = true
        try {
          state = normalizeSettings(
            await call('plugin.settings.set', DEFAULT_SETTINGS),
            DEFAULT_SETTINGS,
          )
          select.items = PRESET_ORDER.map((key) => ({ value: key, label: PRESETS[key].label }))
          renderSettingsControls()
          notify('已恢复默认参数。')
        } finally {
          el('restore-defaults').disabled = false
        }
      })
  }
}

addEventListener(
  'pagehide',
  () => {
    clearTimeout(commitTimer)
    clearTimeout(persistTimer)
  },
  { once: true },
)

void panelContext().then(({ mode }) => {
  playback = mode === 'playback'
  return run(init)
})
