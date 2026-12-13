import { app, BrowserWindow, dialog, globalShortcut, ipcMain, nativeTheme, net, protocol, screen } from 'electron'
import { existsSync } from 'node:fs'
import { copyFile, readFile, stat, writeFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { NativeSidecarHost } from '#native-sidecar'
import {
  attachWindowState,
  computeMiniModeBounds,
  createWindowStateStore,
  MINI_MODE_MIN_HEIGHT,
  MINI_MODE_MIN_WIDTH,
  MIN_WINDOW_HEIGHT,
  MIN_WINDOW_WIDTH,
  resolveBackgroundColor,
  resolveInitialBounds,
} from './window-state.mjs'
import { createMediaKeyEvent, createMediaKeysController } from './media-keys.mjs'
import { createTextFileDialogHandlers } from './file-dialogs.mjs'

protocol.registerSchemesAsPrivileged([
  {
    scheme: 'miaobb',
    privileges: {
      standard: true,
      secure: true,
      supportFetchAPI: true,
      corsEnabled: true,
      stream: true,
    },
  },
])

const currentDirectory = dirname(fileURLToPath(import.meta.url))
// Keep the established data directory across the display-name change.
app.setPath(
  'userData',
  process.env.MIAOBB_USER_DATA_DIR ??
    ['miaobbmusic-desktop', 'miaoBBMusic']
      .map((name) => join(app.getPath('appData'), name))
      .find((path) => existsSync(path)) ??
    join(app.getPath('appData'), 'miaobbmusic-desktop'),
)
app.setName('MiaoBili')

const fullscreenOrigins = new WeakMap()
const miniModeSnapshots = new WeakMap()
const isMiniMode = (win) => Boolean(win && miniModeSnapshots.has(win))

const textFileDialogs = createTextFileDialogHandlers({
  dialog,
  fsPromises: { readFile, stat, writeFile },
})

const windowStateStore = createWindowStateStore({
  filePath: join(app.getPath('userData'), 'window-state.json'),
  debounceMs: 300,
})

const mediaKeys = createMediaKeysController({
  globalShortcut,
  onCommand(command) {
    const target =
      BrowserWindow.getFocusedWindow() ??
      BrowserWindow.getAllWindows().find((win) => !win.isDestroyed())
    if (target && !target.isDestroyed()) {
      target.webContents.send('miao-native-event', createMediaKeyEvent(command))
    }
  },
})

const developmentWebUrl = process.env.MIAOBB_WEB_URL ?? 'http://127.0.0.1:4173/?host=desktop#/home'
const packagedWebPath = join(process.resourcesPath, 'web/index.html')
const nativeHost = new NativeSidecarHost({
  binaryPath: app.isPackaged
    ? join(process.resourcesPath, 'native/miaobb-native-host')
    : (process.env.MIAOBB_NATIVE_SIDECAR ??
      join(currentDirectory, '../../../target/debug/miaobb-native-host')),
  dataDirectory: process.env.MIAOBB_DATA_DIR ?? app.getPath('userData'),
  sourceMode: app.isPackaged ? 'bilibili' : (process.env.MIAOBB_SOURCE_MODE ?? 'bilibili'),
})

if (process.env.MIAOBB_CDP_PORT) {
  app.commandLine.appendSwitch('remote-debugging-port', process.env.MIAOBB_CDP_PORT)
}
// Chromium's Linux WebGPU backend uses Vulkan. There is no native texture IPC.
if (process.platform === 'linux') {
  app.commandLine.appendSwitch('enable-features', 'Vulkan')
  app.commandLine.appendSwitch('use-angle', 'vulkan')
}
app.commandLine.appendSwitch('autoplay-policy', 'no-user-gesture-required')

function trusted(candidate) {
  try {
    const url = new URL(candidate)
    return app.isPackaged
      ? url.protocol === 'miaobb:' && url.host === 'app'
      : url.origin === new URL(developmentWebUrl).origin
  } catch {
    return false
  }
}

function syncThemeModeFromSettings(settings) {
  if (!settings || typeof settings !== 'object') return
  if (typeof settings.themeMode === 'string') {
    windowStateStore.updateThemeMode(settings.themeMode)
  } else if (settings.followSystem === true) {
    windowStateStore.updateThemeMode('system')
  }
}

function createWindow() {
  const initial = resolveInitialBounds(windowStateStore.getState(), screen)
  const backgroundColor = resolveBackgroundColor(initial.themeMode, nativeTheme)
  const options = {
    width: initial.width,
    height: initial.height,
    minWidth: MIN_WINDOW_WIDTH,
    minHeight: MIN_WINDOW_HEIGHT,
    show: process.env.MIAOBB_WINDOW_VISIBLE !== 'false',
    title: 'MiaoBili',
    ...(existsSync(join(currentDirectory, '../build/icon.png')) ? { icon: join(currentDirectory, '../build/icon.png') } : {}),
    backgroundColor,
    webPreferences: {
      preload: join(currentDirectory, 'preload.cjs'),
      contextIsolation: true,
      sandbox: false,
      nodeIntegration: false,
    },
  }
  if (initial.x !== undefined && initial.y !== undefined) {
    options.x = initial.x
    options.y = initial.y
  }
  const window = new BrowserWindow(options)
  if (initial.isMaximized) {
    window.maximize()
  }
  attachWindowState({ window, store: windowStateStore, isMiniMode })
  window.on('closed', () => {
    miniModeSnapshots.delete(window)
    if (BrowserWindow.getAllWindows().length === 0) {
      mediaKeys.dispose()
    }
  })
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }))
  window.webContents.on('will-navigate', (event, url) => {
    if (!trusted(url)) event.preventDefault()
  })
  if (app.isPackaged) {
    void window.loadURL('miaobb://app/index.html#/home')
  } else {
    void window.loadURL(developmentWebUrl)
  }
}

ipcMain.handle('miao-native-request', async (event, method, payload = {}) => {
  if (!trusted(event.senderFrame?.url ?? '')) throw Error('UNTRUSTED_RENDERER')

  if (method === 'window.fullscreen') {
    const window = BrowserWindow.fromWebContents(event.sender)
    if (!window) throw Error('WINDOW_NOT_FOUND')
    if (payload.fullscreen === true && !fullscreenOrigins.has(window)) {
      fullscreenOrigins.set(window, window.isFullScreen())
    }
    const enabled =
      payload.restore === true
        ? (fullscreenOrigins.get(window) ?? window.isFullScreen())
        : payload.fullscreen === true
    if (payload.restore === true) fullscreenOrigins.delete(window)
    window.setFullScreen(enabled)
    return { fullscreen: enabled }
  }

  if (method === 'window.miniMode') {
    const window = BrowserWindow.fromWebContents(event.sender)
    if (!window) throw Error('WINDOW_NOT_FOUND')
    const enabled = Boolean(payload?.enabled)
    if (enabled) {
      if (window.isFullScreen()) {
        window.setFullScreen(false)
      }
      if (!miniModeSnapshots.has(window)) {
        const normalBounds =
          typeof window.getNormalBounds === 'function'
            ? window.getNormalBounds()
            : window.getBounds()
        miniModeSnapshots.set(window, {
          bounds: normalBounds,
          wasMaximized: window.isMaximized(),
        })
      }
      if (window.isMaximized()) {
        window.unmaximize()
      }
      const display =
        screen.getDisplayMatching(window.getBounds()) ?? screen.getPrimaryDisplay()
      const targetRect = computeMiniModeBounds(display?.workArea)
      window.setMinimumSize(MINI_MODE_MIN_WIDTH, MINI_MODE_MIN_HEIGHT)
      window.setBounds(targetRect)
      window.setAlwaysOnTop(true, 'floating')
      return { enabled: true, supported: true }
    }
    window.setAlwaysOnTop(false)
    window.setMinimumSize(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT)
    const snapshot = miniModeSnapshots.get(window)
    miniModeSnapshots.delete(window)
    if (snapshot) {
      const restored = resolveInitialBounds(snapshot.bounds, screen)
      if (restored.x !== undefined && restored.y !== undefined) {
        window.setBounds({
          x: restored.x,
          y: restored.y,
          width: restored.width,
          height: restored.height,
        })
      } else {
        window.setSize(restored.width, restored.height)
        window.center()
      }
      if (snapshot.wasMaximized) {
        window.maximize()
      }
    }
    return { enabled: false, supported: true }
  }

  if (method === 'window.mediaKeysActive') {
    return mediaKeys.setActive(Boolean(payload?.active))
  }

  if (method === 'system.saveTextFile') {
    return textFileDialogs.saveTextFile(payload)
  }

  if (method === 'system.saveBinaryFile') {
    return textFileDialogs.saveBinaryFile(payload)
  }

  if (method === 'system.openTextFile') {
    return textFileDialogs.openTextFile(payload)
  }

  if (method === 'plugins.pickImport') {
    const selected = await dialog.showOpenDialog({
      title: '导入 Web 插件',
      properties: ['openFile'],
      filters: [{ name: 'MiaoBili 插件', extensions: ['mbplugin'] }],
    })
    return { path: selected.canceled ? null : (selected.filePaths[0] ?? null) }
  }

  if (method === 'plugins.call' && payload.method === 'plugin.exportFile') {
    const source = await nativeHost.request('plugins.call', {
      id: payload.id,
      method: 'plugin.storage.resolve',
      payload: payload.payload ?? {},
    })
    const selected = await dialog.showSaveDialog({
      title: '导出文件',
      defaultPath: payload.payload?.suggestedName ?? 'export.dat',
    })
    if (selected.canceled || !selected.filePath) return { exported: false }
    await copyFile(source.path, selected.filePath)
    return { exported: true }
  }

  const result = await nativeHost.request(method, payload)
  if (method === 'settings.update') {
    syncThemeModeFromSettings(result)
  } else if (method === 'app.getBootstrapSnapshot' || method === 'app.getCoreSnapshot') {
    syncThemeModeFromSettings(result?.settings)
  }
  return result
})

app.whenReady().then(() => {
  if (app.isPackaged) {
    const root = dirname(packagedWebPath)
    protocol.handle('miaobb', (request) => {
      const url = new URL(request.url)
      const path = resolve(root, '.' + decodeURIComponent(url.pathname))
      if (url.host !== 'app' || !path.startsWith(root + '/')) {
        return new Response('Not found', { status: 404 })
      }
      return net.fetch(pathToFileURL(path).href)
    })
  }
  createWindow()
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow()
  })
})

app.on('window-all-closed', () => {
  mediaKeys.dispose()
  if (process.platform !== 'darwin') app.quit()
})
app.on('will-quit', () => {
  mediaKeys.dispose()
  windowStateStore.flush()
})
app.on('before-quit', () => {
  mediaKeys.dispose()
  windowStateStore.flush()
  nativeHost.close?.()
})
