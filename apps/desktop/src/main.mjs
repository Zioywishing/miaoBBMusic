import { app, BrowserWindow, ipcMain, powerMonitor } from 'electron'
import { dirname, join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { observePlatformConditions } from './platform-conditions.mjs'
import { NativeSidecarHost } from '#native-sidecar'

const currentDirectory = dirname(fileURLToPath(import.meta.url))
const cdpPort = process.env.MIAOBB_CDP_PORT
const developmentWebUrl = process.env.MIAOBB_WEB_URL ?? 'http://127.0.0.1:4173/?host=desktop#/search'
const packagedWebPath = join(process.resourcesPath, 'web/index.html')
const sidecarPath = process.env.MIAOBB_NATIVE_SIDECAR ?? (app.isPackaged
  ? join(process.resourcesPath, 'native/miaobb-native-host')
  : join(currentDirectory, '../../../target/debug/miaobb-native-host'))
const resolvedSidecarPath = app.isPackaged
  ? join(process.resourcesPath, 'native/miaobb-native-host')
  : sidecarPath
const nativeHost = new NativeSidecarHost({
  binaryPath: resolvedSidecarPath,
  mediaExecutable: app.isPackaged
    ? join(process.resourcesPath, 'native/media/ffmpeg')
    : join(currentDirectory, '../../../target/media-toolchain/linux/bin/ffmpeg'),
  dataDirectory: process.env.MIAOBB_DATA_DIR ?? app.getPath('userData'),
  sourceMode: app.isPackaged ? 'bilibili' : (process.env.MIAOBB_SOURCE_MODE ?? 'bilibili'),
})

if (cdpPort) app.commandLine.appendSwitch('remote-debugging-port', cdpPort)

function isTrustedRendererUrl(candidate) {
  try {
    if (app.isPackaged) {
      const rendererUrl = new URL(candidate)
      const packagedUrl = pathToFileURL(packagedWebPath)
      return rendererUrl.protocol === 'file:' && rendererUrl.pathname === packagedUrl.pathname
    }
    return new URL(candidate).origin === new URL(developmentWebUrl).origin
  } catch {
    return false
  }
}

function createWindow() {
  const window = new BrowserWindow({
    width: 1440,
    height: 940,
    minWidth: 960,
    minHeight: 680,
    show: process.env.MIAOBB_WINDOW_VISIBLE !== 'false',
    backgroundColor: '#f5f8fc',
    webPreferences: {
      preload: join(currentDirectory, 'preload.cjs'),
      contextIsolation: true,
      sandbox: true,
      nodeIntegration: false,
    },
  })
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }))
  window.webContents.on('will-navigate', (event, targetUrl) => {
    if (!isTrustedRendererUrl(targetUrl)) event.preventDefault()
  })
  if (app.isPackaged) void window.loadFile(packagedWebPath, { hash: '/search' })
  else void window.loadURL(developmentWebUrl)
}

ipcMain.handle('miao-native-request', (event, method, payload) => {
  if (!isTrustedRendererUrl(event.senderFrame?.url ?? '')) throw new Error('UNTRUSTED_RENDERER')
  return nativeHost.request(method, payload)
})

ipcMain.handle('miao-playback-request', async (event, method, payload) => {
  if (!isTrustedRendererUrl(event.senderFrame?.url ?? '')) throw new Error('UNTRUSTED_RENDERER')
  // Electron serializes thrown IPC errors and discards structured Native fields.
  // Carry the result as data so expected readiness failures retain their code.
  try { return { ok: true, value: await nativeHost.request(method, payload, 2) } }
  catch (error) {
    return { ok: false, error: {
      code: typeof error?.code === 'string' ? error.code : 'NATIVE_REQUEST_FAILED',
      category: typeof error?.category === 'string' ? error.category : 'transport',
      retryable: error?.retryable === true,
      recoveryAction: typeof error?.recoveryAction === 'string' ? error.recoveryAction : undefined,
    } }
  }
})

let stopConditions
app.whenReady().then(() => {
  stopConditions = observePlatformConditions(nativeHost, powerMonitor)
  createWindow()
  app.on('activate', () => { if (BrowserWindow.getAllWindows().length === 0) createWindow() })
})

app.on('window-all-closed', () => { if (process.platform !== 'darwin') app.quit() })
app.on('before-quit', () => { stopConditions?.(); nativeHost.close?.() })
