import { defineComponent } from 'vue'
import { mount } from '@vue/test-utils'
import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  SHORTCUT_GROUPS,
  usePlayerShortcuts,
  type PlayerShortcutOptions,
} from '@/pages/player/hooks/usePlayerShortcuts'

function mountShortcuts(options: PlayerShortcutOptions) {
  let dispose!: () => void
  const Host = defineComponent({
    setup() {
      dispose = usePlayerShortcuts(options)
      return () => null
    },
  })
  const wrapper = mount(Host, { attachTo: document.body })
  return { wrapper, dispose }
}

function dispatchKey(
  target: EventTarget,
  key: string,
  init: KeyboardEventInit = {},
): KeyboardEvent {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init })
  target.dispatchEvent(event)
  return event
}

describe('usePlayerShortcuts', () => {
  it('exposes structured SHORTCUT_GROUPS for help dialog rendering', () => {
    expect(SHORTCUT_GROUPS.length).toBeGreaterThanOrEqual(3)
    for (const group of SHORTCUT_GROUPS) {
      expect(group.title.length).toBeGreaterThan(0)
      expect(group.items.length).toBeGreaterThan(0)
    }
  })

  it('handles every playback, audio, speed, danmaku, loop, queue, and help shortcut', () => {
    const handlers = {
      active: () => true,
      togglePlay: vi.fn(),
      seekBy: vi.fn(),
      seekPercent: vi.fn(),
      adjustVolume: vi.fn(),
      toggleMute: vi.fn(),
      toggleFullscreen: vi.fn(),
      onEscape: vi.fn(),
      stepSpeed: vi.fn(),
      toggleDanmaku: vi.fn(),
      setLoopA: vi.fn(),
      setLoopB: vi.fn(),
      clearLoop: vi.fn(),
      nextTrack: vi.fn(),
      prevTrack: vi.fn(),
      toggleHelp: vi.fn(),
    }

    const { wrapper } = mountShortcuts(handlers)

    expect(dispatchKey(window, ' ').defaultPrevented).toBe(true)
    expect(dispatchKey(window, 'k').defaultPrevented).toBe(true)
    expect(dispatchKey(window, 'K').defaultPrevented).toBe(true)
    expect(handlers.togglePlay).toHaveBeenCalledTimes(3)

    dispatchKey(window, 'ArrowLeft')
    dispatchKey(window, 'ArrowRight')
    dispatchKey(window, 'j')
    dispatchKey(window, 'l')
    expect(handlers.seekBy.mock.calls).toEqual([[-5000], [5000], [-10000], [10000]])

    dispatchKey(window, 'ArrowUp')
    dispatchKey(window, 'ArrowDown')
    expect(handlers.adjustVolume.mock.calls).toEqual([[0.05], [-0.05]])

    dispatchKey(window, 'm')
    dispatchKey(window, 'f')
    dispatchKey(window, 'Escape')
    expect(handlers.toggleMute).toHaveBeenCalledTimes(1)
    expect(handlers.toggleFullscreen).toHaveBeenCalledTimes(1)
    expect(handlers.onEscape).toHaveBeenCalledTimes(1)

    dispatchKey(window, '[')
    dispatchKey(window, ']')
    dispatchKey(window, '<', { shiftKey: true })
    dispatchKey(window, '>', { shiftKey: true })
    expect(handlers.stepSpeed.mock.calls).toEqual([[-1], [1], [-1], [1]])

    for (let digit = 0; digit <= 9; digit++) {
      dispatchKey(window, String(digit))
    }
    expect(handlers.seekPercent.mock.calls).toEqual([
      [0],
      [0.1],
      [0.2],
      [0.3],
      [0.4],
      [0.5],
      [0.6],
      [0.7],
      [0.8],
      [0.9],
    ])

    dispatchKey(window, 'd')
    dispatchKey(window, 'a')
    dispatchKey(window, 'b')
    dispatchKey(window, 'x')
    dispatchKey(window, 'n')
    dispatchKey(window, 'p')
    dispatchKey(window, '?', { shiftKey: true })

    expect(handlers.toggleDanmaku).toHaveBeenCalledTimes(1)
    expect(handlers.setLoopA).toHaveBeenCalledTimes(1)
    expect(handlers.setLoopB).toHaveBeenCalledTimes(1)
    expect(handlers.clearLoop).toHaveBeenCalledTimes(1)
    expect(handlers.nextTrack).toHaveBeenCalledTimes(1)
    expect(handlers.prevTrack).toHaveBeenCalledTimes(1)
    expect(handlers.toggleHelp).toHaveBeenCalledTimes(1)

    // Unrecognized key or Shift+digit is ignored without preventing default
    expect(dispatchKey(window, 'z').defaultPrevented).toBe(false)
    expect(dispatchKey(window, '5', { shiftKey: true }).defaultPrevented).toBe(false)

    wrapper.unmount()

    // Detaches cleanly on unmount
    dispatchKey(window, ' ')
    expect(handlers.togglePlay).toHaveBeenCalledTimes(3)
  })

  it('ignores shortcuts when inactive, defaultPrevented, modifier keys are held, or optional handlers are absent', () => {
    let isActive = false
    const togglePlay = vi.fn()
    const { wrapper } = mountShortcuts({
      active: () => isActive,
      togglePlay,
    })

    // Inactive
    expect(dispatchKey(window, ' ').defaultPrevented).toBe(false)
    expect(togglePlay).not.toHaveBeenCalled()

    isActive = true

    // Already defaultPrevented
    const prevented = new KeyboardEvent('keydown', { key: ' ', bubbles: true, cancelable: true })
    prevented.preventDefault()
    window.dispatchEvent(prevented)
    expect(togglePlay).not.toHaveBeenCalled()

    // Modifier keys ignored
    expect(dispatchKey(window, 'k', { metaKey: true }).defaultPrevented).toBe(false)
    expect(dispatchKey(window, 'k', { ctrlKey: true }).defaultPrevented).toBe(false)
    expect(dispatchKey(window, 'k', { altKey: true }).defaultPrevented).toBe(false)
    expect(togglePlay).not.toHaveBeenCalled()

    // Missing optional handler (bindArg returns undefined) does not preventDefault
    expect(dispatchKey(window, 'ArrowLeft').defaultPrevented).toBe(false)
    expect(dispatchKey(window, '0').defaultPrevented).toBe(false)

    wrapper.unmount()
  })

  afterEach(() => {
    document.body.replaceChildren()
  })

  it('ignores events originating from inputs, textareas, selects, contenteditable elements, open dialogs, and Space on interactive controls (UX1-06)', () => {
    const togglePlay = vi.fn()
    const toggleMute = vi.fn()
    const captureScreenshot = vi.fn()
    const { wrapper } = mountShortcuts({
      active: () => true,
      togglePlay,
      toggleMute,
      captureScreenshot,
    })

    const container = document.createElement('div')
    container.innerHTML = `
      <input id="in" />
      <textarea id="ta"></textarea>
      <select id="sel"></select>
      <div id="ce" contenteditable="true"><span id="ce-child"></span></div>
      <div id="ce-false" contenteditable="false"><button id="ce-false-btn"></button></div>
      <dialog id="dlg" open><button id="dlg-btn"></button></dialog>
      <div id="plain-div"></div>
      <button id="plain-btn"></button>
    `
    document.body.appendChild(container)

    // Any open <dialog open> suppresses single-key shortcuts globally (even dispatched on window/body)
    for (const id of ['in', 'ta', 'sel', 'ce', 'ce-child', 'dlg-btn', 'plain-div']) {
      const el = container.querySelector(`#${id}`)!
      expect(dispatchKey(el, ' ').defaultPrevented).toBe(false)
    }
    expect(dispatchKey(window, 'm').defaultPrevented).toBe(false)
    expect(dispatchKey(window, 's').defaultPrevented).toBe(false)
    expect(togglePlay).not.toHaveBeenCalled()
    expect(toggleMute).not.toHaveBeenCalled()
    expect(captureScreenshot).not.toHaveBeenCalled()

    // Close dialog: Space on focused <button> still yields to native button activation, while non-interactive elements & 'k' fire shortcuts
    container.querySelector('#dlg')!.remove()
    expect(dispatchKey(container.querySelector('#plain-btn')!, ' ').defaultPrevented).toBe(false)
    expect(togglePlay).not.toHaveBeenCalled()

    expect(dispatchKey(container.querySelector('#plain-div')!, ' ').defaultPrevented).toBe(true)
    expect(dispatchKey(container.querySelector('#ce-false-btn')!, 'k').defaultPrevented).toBe(true)
    expect(togglePlay).toHaveBeenCalledTimes(2)

    container.remove()
    wrapper.unmount()
  })

  it('gates D and C shortcuts cleanly when allowDanmaku / allowSubtitles return false and no-ops ? without toggleHelp (UXO #6)', () => {
    let danmakuAllowed = false
    let subtitlesAllowed = false
    const toggleDanmaku = vi.fn()
    const toggleSubtitles = vi.fn()
    const { wrapper } = mountShortcuts({
      active: () => true,
      allowDanmaku: () => danmakuAllowed,
      allowSubtitles: () => subtitlesAllowed,
      toggleDanmaku,
      toggleSubtitles,
    })

    expect(dispatchKey(window, 'd').defaultPrevented).toBe(false)
    expect(dispatchKey(window, 'c').defaultPrevented).toBe(false)
    expect(dispatchKey(window, '?', { shiftKey: true }).defaultPrevented).toBe(false)
    expect(toggleDanmaku).not.toHaveBeenCalled()
    expect(toggleSubtitles).not.toHaveBeenCalled()

    danmakuAllowed = true
    subtitlesAllowed = true
    expect(dispatchKey(window, 'd').defaultPrevented).toBe(true)
    expect(dispatchKey(window, 'c').defaultPrevented).toBe(true)
    expect(toggleDanmaku).toHaveBeenCalledTimes(1)
    expect(toggleSubtitles).toHaveBeenCalledTimes(1)

    wrapper.unmount()
  })
})
