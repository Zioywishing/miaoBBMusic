import { test } from 'node:test'
import assert from 'node:assert/strict'
import {
  createMediaKeyEvent,
  createMediaKeysController,
  SHORTCUT_MAP,
} from '../src/media-keys.mjs'

function mockGlobalShortcut({ rejectKeys = new Set(), throwKeys = new Set() } = {}) {
  const callbacks = new Map()
  const calls = { register: [], unregister: [] }
  return {
    callbacks,
    calls,
    register(accelerator, cb) {
      calls.register.push(accelerator)
      if (throwKeys.has(accelerator)) throw new Error(`OS rejected ${accelerator}`)
      if (rejectKeys.has(accelerator)) return false
      callbacks.set(accelerator, cb)
      return true
    },
    unregister(accelerator) {
      calls.unregister.push(accelerator)
      callbacks.delete(accelerator)
    },
  }
}

test('media-keys registers all 4 accelerators when active, dispatches exact IPC payloads, and cleans up on idle/dispose', () => {
  const gs = mockGlobalShortcut()
  const received = []
  const ctrl = createMediaKeysController({
    globalShortcut: gs,
    onCommand: (command) => received.push(createMediaKeyEvent(command)),
  })

  const res = ctrl.setActive(true)
  assert.equal(res.active, true)
  assert.deepEqual(res.registered, SHORTCUT_MAP.map(([acc]) => acc))
  assert.equal(ctrl.isActive(), true)

  // Calling setActive(true) again is idempotent (no duplicate register calls)
  const countBefore = gs.calls.register.length
  ctrl.setActive(true)
  assert.equal(gs.calls.register.length, countBefore)

  // Trigger each shortcut and verify exact event payload
  for (const [acc] of SHORTCUT_MAP) {
    gs.callbacks.get(acc)()
  }
  assert.deepEqual(received, [
    { topic: 'desktop.mediaKey', payload: { command: 'toggle' }, revision: 0 },
    { topic: 'desktop.mediaKey', payload: { command: 'next' }, revision: 0 },
    { topic: 'desktop.mediaKey', payload: { command: 'prev' }, revision: 0 },
    { topic: 'desktop.mediaKey', payload: { command: 'stop' }, revision: 0 },
  ])

  // Deactivate (idle) unregisters all 4 shortcuts cleanly
  const off = ctrl.setActive(false)
  assert.deepEqual(off, { active: false, registered: [] })
  assert.equal(gs.callbacks.size, 0)
  assert.deepEqual(gs.calls.unregister, SHORTCUT_MAP.map(([acc]) => acc))
})

test('media-keys tolerates OS rejection/exceptions and only unregisters keys it successfully acquired', () => {
  const gs = mockGlobalShortcut({
    rejectKeys: new Set(['MediaStop']),
    throwKeys: new Set(['MediaPreviousTrack']),
  })
  const received = []
  const ctrl = createMediaKeysController({
    globalShortcut: gs,
    onCommand: (command) => received.push(command),
  })

  const res = ctrl.setActive(true)
  assert.equal(res.active, true)
  assert.deepEqual(res.registered, ['MediaPlayPause', 'MediaNextTrack'])

  gs.callbacks.get('MediaPlayPause')()
  assert.deepEqual(received, ['toggle'])

  // dispose() unregisters ONLY the 2 acquired shortcuts (never touches unacquired keys)
  ctrl.dispose()
  assert.deepEqual(gs.calls.unregister, ['MediaPlayPause', 'MediaNextTrack'])
  assert.equal(ctrl.isActive(), false)
  assert.deepEqual(ctrl.getRegistered(), [])
})
