import '@miaomusic/ui'
import { panelContext, request as call } from '@miaobb/plugin-sdk/panel'
import {
  DEFAULT_SETTINGS,
  TARGET_LUFS_OPTIONS,
  normalizeSettings,
  parametersToSettings,
  settingsToParameters,
} from './dsp.js'

const PLUGIN_ID = 'org.miaobb.pitch'
const NODE_ID = 'pitch'

const el = (id) => document.getElementById(id)

let playback = false
let busy = false
let changed = 0
let hasSource = true
let commitTimer = null
let persistTimer = null
let state = normalizeSettings(DEFAULT_SETTINGS)

function notify(text = '', isError = false) {
  const status = el('status')
  status.textContent = text
  status.classList.toggle('error', isError)
}

function formatSemitones(value) {
  const n = Math.round(Number(value) || 0)
  if (n === 0) return '原调'
  return `${n > 0 ? '+' : ''}${n} 半音`
}

function formatCents(value) {
  const n = Math.round(Number(value) || 0)
  if (n === 0) return '0¢'
  return `${n > 0 ? '+' : ''}${n}¢`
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
  notify('暂时无法应用升降调设置，请重试。', true)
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

  el('enabled').disabled = busy || !hasSource
  el('semitone-block').classList.toggle('is-disabled', controlsDisabled)
  el('cents-block').classList.toggle('is-disabled', controlsDisabled)

  const semiSlider = el('semitones')
  semiSlider.value = state.semitones
  semiSlider.disabled = controlsDisabled

  const semiReset = el('semi-reset')
  semiReset.textContent = formatSemitones(state.semitones)
  semiReset.classList.toggle('is-neutral', state.semitones === 0)
  semiReset.disabled = controlsDisabled

  el('semi-down').disabled = controlsDisabled || state.semitones <= -12
  el('semi-up').disabled = controlsDisabled || state.semitones >= 12

  const centsSlider = el('cents')
  centsSlider.value = state.cents
  centsSlider.disabled = controlsDisabled

  const centsReset = el('cents-reset')
  centsReset.textContent = formatCents(state.cents)
  centsReset.classList.toggle('is-neutral', state.cents === 0)
  centsReset.disabled = controlsDisabled

  const levelingSwitch = el('leveling')
  levelingSwitch.checked = Boolean(state.leveling)
  levelingSwitch.disabled = controlsDisabled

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

function renderSettingsControls() {
  el('target-lufs').value = String(state.targetLufs)
  el('default-leveling').checked = Boolean(state.leveling)
  el('default-limiter').checked = state.limiter !== false
}

async function init() {
  el(playback ? 'settings' : 'playback').remove()
  const stored = await call('plugin.settings.get')
  state = normalizeSettings(stored, DEFAULT_SETTINGS)

  if (playback) {
    el('playback').hidden = false
    await syncPlayback()

    el('enabled').onchange = () => {
      changed++
      renderPlaybackControls()
      void commit()
    }

    el('semi-down').onclick = () => {
      state = normalizeSettings({ ...state, semitones: state.semitones - 1 }, state)
      scheduleChange()
    }

    el('semi-up').onclick = () => {
      state = normalizeSettings({ ...state, semitones: state.semitones + 1 }, state)
      scheduleChange()
    }

    el('semi-reset').onclick = () => {
      if (state.semitones === 0) return
      state = normalizeSettings({ ...state, semitones: 0 }, state)
      scheduleChange()
      notify('已恢复原调。')
    }

    el('semitones').oninput = () => {
      state = normalizeSettings({ ...state, semitones: Number(el('semitones').value) }, state)
      scheduleChange()
    }

    el('cents').oninput = () => {
      state = normalizeSettings({ ...state, cents: Number(el('cents').value) }, state)
      scheduleChange()
    }

    el('cents-reset').onclick = () => {
      if (state.cents === 0) return
      state = normalizeSettings({ ...state, cents: 0 }, state)
      scheduleChange()
      notify('已重置精细调音。')
    }

    el('leveling').onchange = () => {
      state = normalizeSettings({ ...state, leveling: el('leveling').checked }, state)
      scheduleChange()
    }

    el('limiter').onchange = () => {
      state = normalizeSettings({ ...state, limiter: el('limiter').checked }, state)
      scheduleChange()
    }

    el('reset').onclick = () => {
      state = normalizeSettings(
        {
          semitones: 0,
          cents: 0,
          leveling: false,
          limiter: true,
          targetLufs: state.targetLufs,
        },
        state,
      )
      scheduleChange()
      notify('已恢复默认设置。')
    }
  } else {
    el('settings').hidden = false
    const select = el('target-lufs')
    select.items = TARGET_LUFS_OPTIONS.map((item) => ({
      value: String(item.value),
      label: item.label,
    }))
    renderSettingsControls()

    select.onchange = () =>
      run(async () => {
        const chosen = Number(select.value)
        state = normalizeSettings(
          await call('plugin.settings.set', { targetLufs: chosen }),
          state,
        )
        renderSettingsControls()
        notify('目标响度已保存。')
      })

    el('default-leveling').onchange = () =>
      run(async () => {
        state = normalizeSettings(
          await call('plugin.settings.set', { leveling: el('default-leveling').checked }),
          state,
        )
        renderSettingsControls()
        notify('已保存。')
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
