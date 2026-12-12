import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname } from 'node:path'

export const WINDOW_STATE_VERSION = 1
export const DEFAULT_WINDOW_WIDTH = 1440
export const DEFAULT_WINDOW_HEIGHT = 940
export const MIN_WINDOW_WIDTH = 960
export const MIN_WINDOW_HEIGHT = 680
export const MIN_VISIBLE_WIDTH = 120
export const MIN_VISIBLE_HEIGHT = 80
export const DARK_BG_COLOR = '#141414'
export const LIGHT_BG_COLOR = '#ffffff'

export const MINI_MODE_WIDTH = 420
export const MINI_MODE_HEIGHT = 276
export const MINI_MODE_MIN_WIDTH = 360
export const MINI_MODE_MIN_HEIGHT = 240
export const MINI_MODE_MARGIN = 24

const VALID_THEME_MODES = new Set(['light', 'dark', 'system'])

export function defaultWindowState() {
  return {
    version: WINDOW_STATE_VERSION,
    width: DEFAULT_WINDOW_WIDTH,
    height: DEFAULT_WINDOW_HEIGHT,
    isMaximized: false,
    themeMode: 'light',
  }
}

export function resolveBackgroundColor(themeMode, nativeTheme) {
  if (themeMode === 'dark') return DARK_BG_COLOR
  if (themeMode === 'system' && Boolean(nativeTheme?.shouldUseDarkColors)) {
    return DARK_BG_COLOR
  }
  return LIGHT_BG_COLOR
}

export function isRectVisibleOnDisplays(rect, displays) {
  if (!rect || !Array.isArray(displays) || displays.length === 0) return false
  if (
    !Number.isFinite(rect.x) ||
    !Number.isFinite(rect.y) ||
    !Number.isFinite(rect.width) ||
    !Number.isFinite(rect.height)
  ) {
    return false
  }
  for (const display of displays) {
    const wa = display?.workArea
    if (!wa) continue
    const overlapW = Math.min(rect.x + rect.width, wa.x + wa.width) - Math.max(rect.x, wa.x)
    const overlapH = Math.min(rect.y + rect.height, wa.y + wa.height) - Math.max(rect.y, wa.y)
    if (overlapW >= MIN_VISIBLE_WIDTH && overlapH >= MIN_VISIBLE_HEIGHT) {
      return true
    }
  }
  return false
}

export function resolveInitialBounds(saved, screen) {
  const base = defaultWindowState()
  const raw = saved && typeof saved === 'object' ? saved : {}
  const themeMode = VALID_THEME_MODES.has(raw.themeMode) ? raw.themeMode : base.themeMode
  const isMaximized = Boolean(raw.isMaximized)

  let width = Number.isFinite(raw.width) ? Math.round(raw.width) : base.width
  let height = Number.isFinite(raw.height) ? Math.round(raw.height) : base.height
  width = Math.max(MIN_WINDOW_WIDTH, width)
  height = Math.max(MIN_WINDOW_HEIGHT, height)

  const displays = typeof screen?.getAllDisplays === 'function' ? screen.getAllDisplays() : []
  const primary =
    (typeof screen?.getPrimaryDisplay === 'function' ? screen.getPrimaryDisplay() : null) ??
    displays[0] ??
    null
  const primaryWorkArea = primary?.workArea ?? null

  if (primaryWorkArea) {
    const maxW = Math.max(1, Math.round(primaryWorkArea.width))
    const maxH = Math.max(1, Math.round(primaryWorkArea.height))
    width = Math.min(width, maxW)
    height = Math.min(height, maxH)
  }

  const hasCoords = Number.isFinite(raw.x) && Number.isFinite(raw.y)
  if (hasCoords) {
    const candidate = {
      x: Math.round(raw.x),
      y: Math.round(raw.y),
      width,
      height,
    }
    if (displays.length === 0 || isRectVisibleOnDisplays(candidate, displays)) {
      return {
        version: WINDOW_STATE_VERSION,
        ...candidate,
        isMaximized,
        themeMode,
      }
    }
  }

  // Off-screen or missing coordinates: omit x/y so Electron centers cleanly on primary display.
  return {
    version: WINDOW_STATE_VERSION,
    width,
    height,
    isMaximized,
    themeMode,
  }
}

export function computeMiniModeBounds(workArea) {
  const wa = workArea ?? { x: 0, y: 0, width: DEFAULT_WINDOW_WIDTH, height: DEFAULT_WINDOW_HEIGHT }
  const width = Math.min(MINI_MODE_WIDTH, Math.max(MINI_MODE_MIN_WIDTH, Math.round(wa.width)))
  const height = Math.min(MINI_MODE_HEIGHT, Math.max(MINI_MODE_MIN_HEIGHT, Math.round(wa.height)))
  const x = Math.round(wa.x + Math.max(0, wa.width - width - MINI_MODE_MARGIN))
  const y = Math.round(wa.y + Math.max(0, wa.height - height - MINI_MODE_MARGIN))
  return { x, y, width, height }
}

export function loadWindowState(filePath) {
  try {
    const raw = JSON.parse(readFileSync(filePath, 'utf8'))
    if (!raw || typeof raw !== 'object') return defaultWindowState()
    const state = {
      version: WINDOW_STATE_VERSION,
      width: Number.isFinite(raw.width) ? Math.round(raw.width) : DEFAULT_WINDOW_WIDTH,
      height: Number.isFinite(raw.height) ? Math.round(raw.height) : DEFAULT_WINDOW_HEIGHT,
      isMaximized: Boolean(raw.isMaximized),
      themeMode: VALID_THEME_MODES.has(raw.themeMode) ? raw.themeMode : 'light',
    }
    if (Number.isFinite(raw.x) && Number.isFinite(raw.y)) {
      state.x = Math.round(raw.x)
      state.y = Math.round(raw.y)
    }
    return state
  } catch {
    return defaultWindowState()
  }
}

export function createWindowStateStore({ filePath, debounceMs = 300, initialState } = {}) {
  let state = initialState
    ? { ...defaultWindowState(), ...initialState, version: WINDOW_STATE_VERSION }
    : filePath
      ? loadWindowState(filePath)
      : defaultWindowState()
  let timer = null
  let dirty = false

  function writeNow() {
    if (!filePath) return
    try {
      mkdirSync(dirname(filePath), { recursive: true })
      writeFileSync(filePath, JSON.stringify(state, null, 2) + '\n', 'utf8')
      dirty = false
    } catch {
      // Ignore transient disk write errors without crashing Electron main.
    }
  }

  function scheduleSave() {
    dirty = true
    if (timer) clearTimeout(timer)
    timer = setTimeout(() => {
      timer = null
      writeNow()
    }, debounceMs)
    if (typeof timer.unref === 'function') timer.unref()
  }

  function updateBounds(bounds, isMaximized) {
    if (!bounds || typeof bounds !== 'object') return
    if (
      !Number.isFinite(bounds.width) ||
      !Number.isFinite(bounds.height) ||
      bounds.width < MIN_WINDOW_WIDTH ||
      bounds.height < MIN_WINDOW_HEIGHT
    ) {
      return
    }
    const next = {
      ...state,
      version: WINDOW_STATE_VERSION,
      width: Math.round(bounds.width),
      height: Math.round(bounds.height),
      isMaximized: Boolean(isMaximized),
    }
    if (Number.isFinite(bounds.x) && Number.isFinite(bounds.y)) {
      next.x = Math.round(bounds.x)
      next.y = Math.round(bounds.y)
    }
    state = next
    scheduleSave()
  }

  function updateThemeMode(themeMode) {
    if (!VALID_THEME_MODES.has(themeMode) || state.themeMode === themeMode) return
    state = { ...state, themeMode }
    scheduleSave()
  }

  function flush() {
    if (timer) {
      clearTimeout(timer)
      timer = null
    }
    if (dirty || filePath) {
      writeNow()
    }
  }

  function dispose() {
    if (timer) {
      clearTimeout(timer)
      timer = null
    }
  }

  return {
    getState: () => ({ ...state }),
    updateBounds,
    updateThemeMode,
    flush,
    dispose,
  }
}

export function attachWindowState({ window, store, isMiniMode = () => false }) {
  const capture = () => {
    if (window.isDestroyed?.() || window.isFullScreen?.() || isMiniMode(window)) return
    const bounds =
      typeof window.getNormalBounds === 'function'
        ? window.getNormalBounds()
        : window.getBounds()
    store.updateBounds(bounds, Boolean(window.isMaximized?.()))
  }

  for (const eventName of ['resize', 'move', 'maximize', 'unmaximize']) {
    window.on(eventName, capture)
  }

  window.on('close', () => {
    capture()
    store.flush()
  })
}
