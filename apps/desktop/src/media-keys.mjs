export const SHORTCUT_MAP = Object.freeze([
  ['MediaPlayPause', 'toggle'],
  ['MediaNextTrack', 'next'],
  ['MediaPreviousTrack', 'prev'],
  ['MediaStop', 'stop'],
])

export function createMediaKeyEvent(command) {
  return {
    topic: 'desktop.mediaKey',
    payload: { command },
    revision: 0,
  }
}

export function createMediaKeysController({ globalShortcut, onCommand }) {
  const registered = new Set()
  let active = false

  function unregisterAll() {
    for (const accelerator of registered) {
      try {
        globalShortcut.unregister(accelerator)
      } catch {
        // Ignore platform errors during cleanup.
      }
    }
    registered.clear()
  }

  function setActive(nextActive) {
    const enabled = Boolean(nextActive)
    if (!enabled) {
      active = false
      unregisterAll()
      return { active: false, registered: [] }
    }
    active = true
    for (const [accelerator, command] of SHORTCUT_MAP) {
      if (registered.has(accelerator)) continue
      try {
        const ok = globalShortcut.register(accelerator, () => {
          if (active) onCommand(command)
        })
        if (ok) registered.add(accelerator)
      } catch {
        // OS or desktop environment may reject a global media accelerator; fail silently.
      }
    }
    return { active: true, registered: [...registered] }
  }

  function dispose() {
    setActive(false)
  }

  return {
    setActive,
    dispose,
    isActive: () => active,
    getRegistered: () => [...registered],
  }
}
