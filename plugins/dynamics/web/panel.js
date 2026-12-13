import '@miaomusic/ui'
import { panelContext, request as call } from '@miaobb/plugin-sdk/panel'
import {
  DEFAULT_SETTINGS,
  DYNAMICS_PRESETS,
  PRESETS,
  normalizeSettings,
  parametersToSettings,
  settingsToParameters,
} from './dsp.js'

const PLUGIN_ID = 'org.miaobb.dynamics'
const NODE_ID = 'dynamics'

const el = (id) => document.getElementById(id)

let playback = false
let busy = false
let changed = 0
let hasSource = true
let commitTimer = null
let persistTimer = null
let state = normalizeSettings(DEFAULT_SETTINGS)
let baselinePreset = DEFAULT_SETTINGS.preset

function notify(text = '', isError = false) {
  const status = el('status')
  status.textContent = text
  status.classList.toggle('error', isError)
}

function getBaseline() {
  return PRESETS[baselinePreset] ?? PRESETS[DEFAULT_SETTINGS.preset]
}

async function failure(error) {
  const message = String(error?.message ?? error ?? '')
  const conflict = message.match(/PLUGIN_ORDER_CONFLICT:([a-zA-Z0-9._,-]+)/)?.[1]
  if (conflict) {
    try {
      const { items } = await call('plugins.list')
      const ids = new Set(conflict.split(','))
      const names = items.filter((p) => ids.has(p.manifest.id)).map((p) => `「${p.manifest.name}」`)
      notify(
        names.length
          ? `${names.join('与')}的顺序要求存在冲突，当前播放未更改。`
          : '插件顺序存在冲突，当前播放未更改。',
        true,
      )
      return
    } catch {}
  }
  notify('暂时无法应用深夜动态设置，请重试。', true)
}

async function run(action) {
  try {
    await action()
  } catch (error) {
    await failure(error)
  }
}

function renderPlaybackControls() {
  const enabled = el('enabled').checked
  const controlsDisabled = !enabled || !hasSource
  const isBypass =
    enabled &&
    (state.preset === 'bypass' ||
      (state.compression <= 0 && state.crossfeed <= 0 && state.vocalClarity <= 0))
  const base = getBaseline()

  el('enabled').disabled = busy || !hasSource
  el('preset-section').classList.toggle('is-disabled', controlsDisabled)
  el('sliders-group').classList.toggle('is-disabled', controlsDisabled)
  el('sliders-group').classList.toggle('is-bypass', !controlsDisabled && isBypass)

  el('custom-label').hidden = state.preset !== 'custom'

  const tabs = document.querySelectorAll('#preset-tabs .preset-tab')
  for (const tab of tabs) {
    const id = tab.dataset.preset
    const active = state.preset === id
    tab.classList.toggle('is-active', active)
    tab.setAttribute('aria-pressed', active ? 'true' : 'false')
    tab.disabled = controlsDisabled
  }

  const compSlider = el('compression')
  compSlider.value = state.compression
  compSlider.disabled = controlsDisabled
  const compReset = el('compression-reset')
  compReset.textContent = `${state.compression}%`
  compReset.classList.toggle('is-neutral', state.compression === base.compression)
  compReset.disabled = controlsDisabled

  const xfSlider = el('crossfeed')
  xfSlider.value = state.crossfeed
  xfSlider.disabled = controlsDisabled
  const xfReset = el('crossfeed-reset')
  xfReset.textContent = `${state.crossfeed}%`
  xfReset.classList.toggle('is-neutral', state.crossfeed === base.crossfeed)
  xfReset.disabled = controlsDisabled

  const claritySlider = el('vocal-clarity')
  claritySlider.value = state.vocalClarity
  claritySlider.disabled = controlsDisabled
  const clarityReset = el('vocal-clarity-reset')
  clarityReset.textContent = `${state.vocalClarity}%`
  clarityReset.classList.toggle('is-neutral', state.vocalClarity === base.vocalClarity)
  clarityReset.disabled = controlsDisabled

  const limiterSwitch = el('limiter')
  limiterSwitch.checked = state.limiter !== false
  limiterSwitch.disabled = controlsDisabled

  el('reset').disabled = controlsDisabled
}

function schedulePersist() {
  clearTimeout(persistTimer)
  persistTimer = setTimeout(() => {
    void call('plugin.settings.set', state).catch(() => {})
  }, 300)
}

async function commit() {
  if (!playback) return
  if (busy) return
  busy = true
  const ticket = changed
  el('enabled').disabled = true
  try {
    const g = await call('player.getGraph')
    hasSource = Boolean(g.source)
    if (!hasSource) {
      el('enabled').checked = false
      notify('请先播放一个视频。')
      return
    }
    const want = el('enabled').checked
    const node = g.nodes.find((n) => n.pluginId === PLUGIN_ID && n.nodeId === NODE_ID)
    const parameters = settingsToParameters(state, true)
    let nodes
    if (want) {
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

function applyManualPatch(patch) {
  state = normalizeSettings({ ...state, ...patch, preset: 'custom' }, state)
  scheduleChange()
}

async function syncPlayback() {
  const g = await call('player.getGraph')
  hasSource = Boolean(g.source)
  const node = g.nodes.find((n) => n.pluginId === PLUGIN_ID && n.nodeId === NODE_ID)
  el('enabled').checked = Boolean(node)
  if (node?.parameters) {
    state = parametersToSettings(node.parameters, state)
    if (state.preset !== 'custom') {
      baselinePreset = state.preset
    }
  }
  renderPlaybackControls()
  if (!hasSource) {
    notify('请先播放一个视频。')
  }
}

function renderSettingsControls() {
  const presetValue = state.preset in PRESETS ? state.preset : DEFAULT_SETTINGS.preset
  el('default-preset').value = presetValue
  el('default-limiter').checked = state.limiter !== false
}

async function init() {
  el(playback ? 'settings' : 'playback').remove()
  const stored = await call('plugin.settings.get')
  state = normalizeSettings(stored, DEFAULT_SETTINGS)
  if (state.preset !== 'custom' && state.preset in PRESETS) {
    baselinePreset = state.preset
  }

  if (playback) {
    el('playback').hidden = false
    await syncPlayback()

    el('enabled').onchange = () => {
      changed++
      renderPlaybackControls()
      void commit()
    }

    el('preset-tabs').onclick = (event) => {
      const target = event.target.closest('.preset-tab')
      if (!target || target.disabled) return
      const presetId = target.dataset.preset
      if (!presetId || !(presetId in PRESETS)) return
      baselinePreset = presetId
      state = normalizeSettings({ preset: presetId, enabled: true, limiter: state.limiter }, state)
      scheduleChange()
    }

    el('compression').oninput = () => {
      applyManualPatch({ compression: Number(el('compression').value) })
    }

    el('compression-reset').onclick = () => {
      const base = getBaseline()
      if (state.compression === base.compression) return
      state = normalizeSettings({ ...state, compression: base.compression, preset: 'custom' }, state)
      scheduleChange()
    }

    el('crossfeed').oninput = () => {
      applyManualPatch({ crossfeed: Number(el('crossfeed').value) })
    }

    el('crossfeed-reset').onclick = () => {
      const base = getBaseline()
      if (state.crossfeed === base.crossfeed) return
      state = normalizeSettings({ ...state, crossfeed: base.crossfeed, preset: 'custom' }, state)
      scheduleChange()
    }

    el('vocal-clarity').oninput = () => {
      applyManualPatch({ vocalClarity: Number(el('vocal-clarity').value) })
    }

    el('vocal-clarity-reset').onclick = () => {
      const base = getBaseline()
      if (state.vocalClarity === base.vocalClarity) return
      state = normalizeSettings({ ...state, vocalClarity: base.vocalClarity, preset: 'custom' }, state)
      scheduleChange()
    }

    el('limiter').onchange = () => {
      state = normalizeSettings({ ...state, limiter: el('limiter').checked }, state)
      scheduleChange()
    }

    el('reset').onclick = () => {
      baselinePreset = DEFAULT_SETTINGS.preset
      state = normalizeSettings(DEFAULT_SETTINGS, DEFAULT_SETTINGS)
      scheduleChange()
      notify('已恢复默认设置。')
    }
  } else {
    el('settings').hidden = false
    const select = el('default-preset')
    select.items = DYNAMICS_PRESETS.map((item) => ({
      value: item.id,
      label: item.label,
    }))
    renderSettingsControls()

    select.onchange = () =>
      run(async () => {
        const chosen = select.value
        state = normalizeSettings(
          await call('plugin.settings.set', { preset: chosen, limiter: state.limiter }),
          state,
        )
        renderSettingsControls()
        notify('默认声学预设已保存。')
      })

    el('default-limiter').onchange = () =>
      run(async () => {
        state = normalizeSettings(
          await call('plugin.settings.set', { limiter: el('default-limiter').checked }),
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
