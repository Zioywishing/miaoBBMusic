import { test } from 'node:test'
import assert from 'node:assert/strict'
import { EventEmitter } from 'node:events'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
  attachWindowState,
  computeMiniModeBounds,
  createWindowStateStore,
  DARK_BG_COLOR,
  LIGHT_BG_COLOR,
  loadWindowState,
  MINI_MODE_HEIGHT,
  MINI_MODE_MARGIN,
  MINI_MODE_WIDTH,
  resolveBackgroundColor,
  resolveInitialBounds,
} from '../src/window-state.mjs'

function mockScreen(displays) {
  return {
    getAllDisplays: () => displays,
    getPrimaryDisplay: () => displays[0],
  }
}

test('resolveBackgroundColor eliminates cold-start flash for dark, light, and system modes', () => {
  assert.equal(resolveBackgroundColor('dark', { shouldUseDarkColors: false }), DARK_BG_COLOR)
  assert.equal(resolveBackgroundColor('dark', { shouldUseDarkColors: false }), '#141414')
  assert.equal(resolveBackgroundColor('light', { shouldUseDarkColors: true }), LIGHT_BG_COLOR)
  assert.equal(resolveBackgroundColor('light', { shouldUseDarkColors: true }), '#ffffff')
  assert.equal(resolveBackgroundColor('system', { shouldUseDarkColors: true }), DARK_BG_COLOR)
  assert.equal(resolveBackgroundColor('system', { shouldUseDarkColors: false }), LIGHT_BG_COLOR)
})

test('resolveInitialBounds keeps valid multi-display bounds and clamps disconnected monitors', () => {
  const dualScreen = mockScreen([
    { workArea: { x: 0, y: 0, width: 1920, height: 1040 } },
    { workArea: { x: 1920, y: 0, width: 2560, height: 1400 } },
  ])

  // Valid position on secondary display
  const onSecond = resolveInitialBounds(
    { x: 2050, y: 120, width: 1440, height: 900, isMaximized: false, themeMode: 'dark' },
    dualScreen,
  )
  assert.equal(onSecond.x, 2050)
  assert.equal(onSecond.y, 120)
  assert.equal(onSecond.width, 1440)
  assert.equal(onSecond.height, 900)
  assert.equal(onSecond.themeMode, 'dark')

  // External monitor unplugged -> off-screen coords are dropped & size clamped to primary workArea
  const singleSmall = mockScreen([{ workArea: { x: 0, y: 0, width: 1280, height: 760 } }])
  const clamped = resolveInitialBounds(
    { x: 2400, y: 120, width: 1600, height: 940, isMaximized: true, themeMode: 'system' },
    singleSmall,
  )
  assert.equal(clamped.x, undefined)
  assert.equal(clamped.y, undefined)
  assert.equal(clamped.width, 1280)
  assert.equal(clamped.height, 760)
  assert.equal(clamped.isMaximized, true)
  assert.equal(clamped.themeMode, 'system')

  // Minimum bounds enforced (960x680)
  const tiny = resolveInitialBounds(
    { x: 50, y: 50, width: 400, height: 300 },
    dualScreen,
  )
  assert.equal(tiny.width, 960)
  assert.equal(tiny.height, 680)
})

test('computeMiniModeBounds anchors compact 420x276 PiP window bottom-right with 24px margin', () => {
  const rect = computeMiniModeBounds({ x: 100, y: 40, width: 1920, height: 1040 })
  assert.deepEqual(rect, {
    width: MINI_MODE_WIDTH,
    height: MINI_MODE_HEIGHT,
    x: 100 + 1920 - MINI_MODE_WIDTH - MINI_MODE_MARGIN,
    y: 40 + 1040 - MINI_MODE_HEIGHT - MINI_MODE_MARGIN,
  })
})

test('createWindowStateStore debounces persistence, flushes cleanly, and recovers from corrupt JSON', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'miaobb-winstate-'))
  const filePath = join(dir, 'window-state.json')
  try {
    await writeFile(filePath, '{corrupt json', 'utf8')
    const recovered = loadWindowState(filePath)
    assert.equal(recovered.width, 1440)
    assert.equal(recovered.height, 940)

    const store = createWindowStateStore({ filePath, debounceMs: 40 })
    store.updateBounds({ x: 80, y: 60, width: 1300, height: 820 }, false)
    store.updateThemeMode('dark')
    // Wait for debounce to fire
    await new Promise((r) => setTimeout(r, 90))

    const loaded = loadWindowState(filePath)
    assert.equal(loaded.x, 80)
    assert.equal(loaded.y, 60)
    assert.equal(loaded.width, 1300)
    assert.equal(loaded.height, 820)
    assert.equal(loaded.themeMode, 'dark')

    // Synchronous flush persists immediately without waiting for timer
    store.updateBounds({ x: 120, y: 90, width: 1400, height: 880 }, true)
    store.flush()
    const flushed = loadWindowState(filePath)
    assert.equal(flushed.x, 120)
    assert.equal(flushed.isMaximized, true)
    store.dispose()
  } finally {
    await rm(dir, { recursive: true, force: true })
  }
})

test('attachWindowState guards normal bounds during fullscreen and PiP miniMode and flushes on close', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'miaobb-winattach-'))
  const filePath = join(dir, 'window-state.json')
  try {
    const store = createWindowStateStore({ filePath, debounceMs: 500 })
    let fullscreen = false
    let miniMode = false
    let maximized = false
    let bounds = { x: 100, y: 100, width: 1280, height: 800 }

    const fakeWin = new EventEmitter()
    fakeWin.isDestroyed = () => false
    fakeWin.isFullScreen = () => fullscreen
    fakeWin.isMaximized = () => maximized
    fakeWin.getNormalBounds = () => ({ ...bounds })
    fakeWin.getBounds = () => ({ ...bounds })

    attachWindowState({ window: fakeWin, store, isMiniMode: () => miniMode })

    // Normal resize updates state
    fakeWin.emit('resize')
    assert.equal(store.getState().width, 1280)

    // Enter PiP miniMode -> 420x276 resize must NOT overwrite saved normal bounds!
    miniMode = true
    bounds = { x: 1476, y: 740, width: 420, height: 276 }
    fakeWin.emit('resize')
    assert.equal(store.getState().width, 1280)

    // Enter fullscreen -> resize must NOT overwrite saved normal bounds!
    miniMode = false
    fullscreen = true
    bounds = { x: 0, y: 0, width: 1920, height: 1080 }
    fakeWin.emit('resize')
    assert.equal(store.getState().width, 1280)

    // Close flushes the preserved normal bounds to disk immediately
    fakeWin.emit('close')
    const disk = loadWindowState(filePath)
    assert.equal(disk.width, 1280)
    assert.equal(disk.height, 800)
    assert.equal(disk.x, 100)
    store.dispose()
  } finally {
    await rm(dir, { recursive: true, force: true })
  }
})
