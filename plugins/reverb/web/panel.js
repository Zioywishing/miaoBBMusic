import '@miaomusic/ui'
import { panelContext, request as call } from '@miaobb/plugin-sdk/panel'
import {
  DEFAULT_SETTINGS,
  PRESETS,
  REVERB_PRESETS,
  normalizeSettings,
  parametersToSettings,
  settingsToParameters,
} from './dsp.js'

const PLUGIN_ID = 'org.miaobb.reverb'
const NODE_ID = 'reverb'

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
  notify('暂时无法应用空间混响设置，请重试。', true)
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
  const isBypass = enabled && (state.preset === 'bypass' || state.wet <= 0)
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

  const wetSlider = el('wet')
  wetSlider.value = state.wet
  wetSlider.disabled = controlsDisabled
  const wetReset = el('wet-reset')
  wetReset.textContent = `${state.wet}%`
  wetReset.classList.toggle('is-neutral', state.wet === base.wet)
  wetReset.disabled = controlsDisabled

  const roomPct = Math.round(state.roomSize * 100)
  const baseRoomPct = Math.round(base.roomSize * 100)
  const roomSlider = el('room-size')
  roomSlider.value = roomPct
  roomSlider.disabled = controlsDisabled
  const roomReset = el('room-size-reset')
  roomReset.textContent = `${roomPct}%`
  roomReset.classList.toggle('is-neutral', roomPct === baseRoomPct)
  roomReset.disabled = controlsDisabled

  const dampPct = Math.round(state.damping * 100)
  const baseDampPct = Math.round(base.damping * 100)
  const dampSlider = el('damping')
  dampSlider.value = dampPct
  dampSlider.disabled = controlsDisabled
  const dampReset = el('damping-reset')
  dampReset.textContent = `${dampPct}%`
  dampReset.classList.toggle('is-neutral', dampPct === baseDampPct)
  dampReset.disabled = controlsDisabled

  const preSlider = el('pre-delay')
  preSlider.value = state.preDelayMs
  preSlider.disabled = controlsDisabled
  const preReset = el('pre-delay-reset')
  preReset.textContent = `${state.preDelayMs} ms`
  preReset.classList.toggle('is-neutral', state.preDelayMs === base.preDelayMs)
  preReset.disabled = controlsDisabled

  const widthSlider = el('width')
  widthSlider.value = state.width
  widthSlider.disabled = controlsDisabled
  const widthReset = el('width-reset')
  widthReset.textContent = `${state.width}%`
  widthReset.classList.toggle('is-neutral', state.width === base.width)
  widthReset.disabled = controlsDisabled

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

function applyManualPatch(patch, wakeFromBypass = false) {
  const nextPatch = { ...patch }
  if (wakeFromBypass && state.preset === 'bypass' && state.wet === 0 && nextPatch.wet === undefined) {
    nextPatch.wet = DEFAULT_SETTINGS.wet
  }
  state = normalizeSettings({ ...state, ...nextPatch, preset: 'custom' }, state)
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

    el('wet').oninput = () => {
      applyManualPatch({ wet: Number(el('wet').value) }, false)
    }

    el('wet-reset').onclick = () => {
      const base = getBaseline()
      if (state.wet === base.wet) return
      state = normalizeSettings({ ...state, wet: base.wet, preset: 'custom' }, state)
      scheduleChange()
    }

    el('room-size').oninput = () => {
      applyManualPatch({ roomSize: Math.round(Number(el('room-size').value)) / 100 }, true)
    }

    el('room-size-reset').onclick = () => {
      const base = getBaseline()
      if (Math.abs(state.roomSize - base.roomSize) < 1e-6) return
      state = normalizeSettings({ ...state, roomSize: base.roomSize, preset: 'custom' }, state)
      scheduleChange()
    }

    el('damping').oninput = () => {
      applyManualPatch({ damping: Math.round(Number(el('damping').value)) / 100 }, true)
    }

    el('damping-reset').onclick = () => {
      const base = getBaseline()
      if (Math.abs(state.damping - base.damping) < 1e-6) return
      state = normalizeSettings({ ...state, damping: base.damping, preset: 'custom' }, state)
      scheduleChange()
    }

    el('pre-delay').oninput = () => {
      applyManualPatch({ preDelayMs: Number(el('pre-delay').value) }, true)
    }

    el('pre-delay-reset').onclick = () => {
      const base = getBaseline()
      if (state.preDelayMs === base.preDelayMs) return
      state = normalizeSettings({ ...state, preDelayMs: base.preDelayMs, preset: 'custom' }, state)
      scheduleChange()
    }

    el('width').oninput = () => {
      applyManualPatch({ width: Number(el('width').value) }, true)
    }

    el('width-reset').onclick = () => {
      const base = getBaseline()
      if (state.width === base.width) return
      state = normalizeSettings({ ...state, width: base.width, preset: 'custom' }, state)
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
    select.items = REVERB_PRESETS.map((item) => ({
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
        notify('默认声场预设已保存。')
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
