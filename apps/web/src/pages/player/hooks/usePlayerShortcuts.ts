import { onBeforeUnmount, onMounted } from 'vue'

export interface ShortcutItem {
  readonly keys: readonly string[]
  readonly label: string
}

export interface ShortcutGroup {
  readonly title: string
  readonly items: readonly ShortcutItem[]
}

export const SHORTCUT_GROUPS: readonly ShortcutGroup[] = [
  {
    title: '播放控制',
    items: [
      { keys: ['Space', 'K'], label: '播放 / 暂停' },
      { keys: ['←', '→'], label: '快退 / 快进 5 秒' },
      { keys: ['J', 'L'], label: '快退 / 快进 10 秒' },
      { keys: ['0–9'], label: '跳转至 0%–90% 进度' },
      { keys: ['[', ']'], label: '降低 / 提高播放速度' },
      { keys: ['长按 →'], label: '2.0× 倍速快进（松手恢复）' },
    ],
  },
  {
    title: '声音与画面',
    items: [
      { keys: ['↑', '↓'], label: '增大 / 减小音量' },
      { keys: ['M'], label: '静音 / 取消静音' },
      { keys: ['F'], label: '切换全屏' },
      { keys: ['D'], label: '开关弹幕（开启弹幕后可用）' },
      { keys: ['C'], label: '开关字幕（开启字幕后可用）' },
      { keys: ['S'], label: '截取当前画面（PNG）' },
      { keys: ['Esc'], label: '关闭面板 / 退出全屏' },
    ],
  },
  {
    title: '播放与队列',
    items: [
      { keys: ['A'], label: '设定 A-B 循环起点' },
      { keys: ['B'], label: '设定 A-B 循环终点' },
      { keys: ['X'], label: '清除 A-B 循环' },
      { keys: ['N', 'P'], label: '下一个 / 上一个' },
      { keys: ['Alt + ↑', '↓'], label: '调整队列顺序（聚焦队列时）' },
    ],
  },
  {
    title: '导航与效率',
    items: [
      { keys: ['Ctrl / Cmd + K'], label: '打开快捷命令' },
      { keys: ['Ctrl / Cmd + Shift + M'], label: '桌面端小窗置顶' },
      { keys: ['R'], label: '刷新当前列表' },
      { keys: ['?'], label: '快捷键说明（播放页）' },
    ],
  },
]

export interface PlayerShortcutOptions {
  active: () => boolean
  allowDanmaku?: () => boolean
  allowSubtitles?: () => boolean
  togglePlay?: () => void
  seekBy?: (deltaMs: number) => void
  seekPercent?: (ratio: number) => void
  adjustVolume?: (delta: number) => void
  toggleMute?: () => void
  toggleFullscreen?: () => void
  onEscape?: () => void
  stepSpeed?: (delta: -1 | 1) => void
  toggleDanmaku?: () => void
  toggleSubtitles?: () => void
  toggleAudioFocus?: () => void
  setLoopA?: () => void
  setLoopB?: () => void
  clearLoop?: () => void
  nextTrack?: () => void
  prevTrack?: () => void
  toggleHelp?: () => void
  setBoost?: (active: boolean) => void
  captureScreenshot?: () => void
}

function isEditableOrDialogTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  if (['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)) return true
  const editable = target.closest('[contenteditable]')
  if (editable && editable.getAttribute('contenteditable') !== 'false') return true
  return Boolean(target.closest('dialog[open]'))
}

function isInteractiveSpaceTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  if (['BUTTON', 'A', 'SUMMARY'].includes(target.tagName)) return true
  return Boolean(
    target.closest(
      'button, a[href], summary, [role="button"], [role="switch"], [role="menuitem"], [role="menuitemradio"], [role="option"], [role="radio"], [role="tab"], [role="checkbox"], aside.plugin-panel',
    ),
  )
}

function bindArg<T>(handler: ((arg: T) => void) | undefined, arg: T): (() => void) | undefined {
  return handler ? () => handler(arg) : undefined
}

function resolveAction(event: KeyboardEvent, options: PlayerShortcutOptions): (() => void) | undefined {
  const { key } = event
  if (!event.shiftKey && key >= '0' && key <= '9') {
    return bindArg(options.seekPercent, Number(key) / 10)
  }
  const normalized = key.length === 1 ? key.toLowerCase() : key
  switch (normalized) {
    case ' ':
    case 'k':
      return options.togglePlay
    case 'ArrowLeft':
      return bindArg(options.seekBy, -5000)
    case 'ArrowRight':
      return bindArg(options.seekBy, 5000)
    case 'j':
      return bindArg(options.seekBy, -10000)
    case 'l':
      return bindArg(options.seekBy, 10000)
    case 'ArrowUp':
      return bindArg(options.adjustVolume, 0.05)
    case 'ArrowDown':
      return bindArg(options.adjustVolume, -0.05)
    case 'm':
      return options.toggleMute
    case 'f':
      return options.toggleFullscreen
    case 'Escape':
      return options.onEscape
    case '[':
    case '<':
      return bindArg(options.stepSpeed, -1)
    case ']':
    case '>':
      return bindArg(options.stepSpeed, 1)
    case 'd':
      return options.allowDanmaku && !options.allowDanmaku() ? undefined : options.toggleDanmaku
    case 'c':
      return options.allowSubtitles && !options.allowSubtitles() ? undefined : options.toggleSubtitles
    case 's':
      return options.captureScreenshot
    case 'a':
      return options.setLoopA
    case 'b':
      return options.setLoopB
    case 'x':
      return options.clearLoop
    case 'n':
      return options.nextTrack
    case 'p':
      return options.prevTrack
    case '?':
      return options.toggleHelp
    default:
      return undefined
  }
}

export function usePlayerShortcuts(options: PlayerShortcutOptions): () => void {
  let arrowRightBoosting = false

  const releaseArrowRightBoost = () => {
    if (!arrowRightBoosting) return
    arrowRightBoosting = false
    options.setBoost?.(false)
  }

  const onKeyDown = (event: KeyboardEvent) => {
    if (!options.active() || event.defaultPrevented) return
    if (event.metaKey || event.ctrlKey || event.altKey) return
    if (typeof document !== 'undefined' && document.querySelector('dialog[open]')) return
    if (isEditableOrDialogTarget(event.target)) return
    if (event.key === ' ' && isInteractiveSpaceTarget(event.target)) return
    if (event.key === 'ArrowRight' && event.repeat && options.setBoost) {
      event.preventDefault()
      if (!arrowRightBoosting) {
        arrowRightBoosting = true
        options.setBoost(true)
      }
      return
    }
    const action = resolveAction(event, options)
    if (!action) return
    event.preventDefault()
    action()
  }

  const onKeyUp = (event: KeyboardEvent) => {
    if (event.key === 'ArrowRight') {
      releaseArrowRightBoost()
    }
  }

  const onWindowBlur = () => {
    releaseArrowRightBoost()
  }

  const onVisibilityChange = () => {
    if (typeof document !== 'undefined' && document.hidden) {
      releaseArrowRightBoost()
    }
  }

  const dispose = () => {
    releaseArrowRightBoost()
    window.removeEventListener('keydown', onKeyDown)
    window.removeEventListener('keyup', onKeyUp)
    window.removeEventListener('blur', onWindowBlur)
    if (typeof document !== 'undefined') {
      document.removeEventListener('visibilitychange', onVisibilityChange)
    }
  }

  onMounted(() => {
    window.addEventListener('keydown', onKeyDown)
    window.addEventListener('keyup', onKeyUp)
    window.addEventListener('blur', onWindowBlur)
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', onVisibilityChange)
    }
  })
  onBeforeUnmount(dispose)

  return dispose
}
