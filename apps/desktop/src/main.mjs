import { app, BrowserWindow, dialog, ipcMain, powerMonitor } from 'electron'
import { copyFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { observePlatformConditions } from './platform-conditions.mjs'
import { NativeSidecarHost } from '#native-sidecar'
import { MediaWorker } from './media-worker.mjs'
import { createNativeVideo } from './native-video.mjs'

const currentDirectory = dirname(fileURLToPath(import.meta.url))
const cdpPort = process.env.MIAOBB_CDP_PORT
const developmentWebUrl = process.env.MIAOBB_WEB_URL ?? 'http://127.0.0.1:4173/?host=desktop#/search'
const packagedWebPath = join(process.resourcesPath, 'web/index.html')
const sidecarPath = process.env.MIAOBB_NATIVE_SIDECAR ?? (app.isPackaged
  ? join(process.resourcesPath, 'native/miaobb-native-host')
  : join(currentDirectory, '../../../target/debug/' + (process.platform === 'win32' ? 'miaobb-native-host.exe' : 'miaobb-native-host')))
const resolvedSidecarPath = app.isPackaged
  ? join(process.resourcesPath, 'native/miaobb-native-host')
  : sidecarPath
const nativeHost = new NativeSidecarHost({
  binaryPath: resolvedSidecarPath,
  dataDirectory: process.env.MIAOBB_DATA_DIR ?? app.getPath('userData'),
  sourceMode: app.isPackaged ? 'bilibili' : (process.env.MIAOBB_SOURCE_MODE ?? 'bilibili'),
})
const mediaWorker = new MediaWorker(process.env.MIAOBB_MEDIA_WORKER ?? join(dirname(resolvedSidecarPath), 'miaobb-media-worker'))
const addonPath = process.env.MIAOBB_DESKTOP_BRIDGE ?? join(dirname(resolvedSidecarPath), 'miaobb-desktop-bridge.node')
const videoOutputs = new Map()
let videoGeneration = 0
mediaWorker.onRestart = async () => {
  runtimeConnection = undefined
  for (const [id, previous] of videoOutputs) {
    previous.close()
    const window = BrowserWindow.getAllWindows().find(window => window.webContents.id === id)
    if (!window) { videoOutputs.delete(id); continue }
    const video = await createNativeVideo(window, addonPath, error => { void mediaWorker.request('nativePlayer.outputFailed', { error: error.message }).catch(() => {}) }, ++videoGeneration)
    videoOutputs.set(id, video); video.start()
    video.configured = mediaWorker.request('nativePlayer.configureVideo', { receiverPath: video.receiverPath, localPath: video.localPath })
    await video.configured
  }
}
let runtimeConnection
function ensureMediaRuntime(refresh = false) {
  if (refresh) runtimeConnection = undefined
  return runtimeConnection ??= mediaWorker.request('nativePlayer.runtimeBridge').then(bridge => nativeHost.request('system.setMediaRuntimeBridge', bridge)).catch(error => { runtimeConnection = undefined; throw error })
}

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

async function createWindow() {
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
      sandbox: false,
      nodeIntegration: false,
    },
  })
  const video = await createNativeVideo(window, addonPath, error => {
    void mediaWorker.request('nativePlayer.outputFailed', { error: error.message }).catch(() => {})
  }, ++videoGeneration)
  videoOutputs.set(window.webContents.id, video)
  for (const event of ['show', 'hide', 'minimize', 'restore']) window.on(event, () => {
    void mediaWorker.request('nativePlayer.visibility', { visible: window.isVisible() && !window.isMinimized() }).catch(() => {})
  })
  const windowId = window.webContents.id
  window.once('closed', () => { videoOutputs.get(windowId)?.close(); videoOutputs.delete(windowId) })
  window.webContents.on('render-process-gone', (_event, details) => {
    console.error(`RENDER_PROCESS_GONE:${details.reason}:${details.exitCode}`)
    void mediaWorker.request('nativePlayer.outputFailed', { error: `RENDER_PROCESS_GONE:${details.reason}` }).catch(() => {})
  })
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }))
  window.webContents.on('will-navigate', (event, targetUrl) => {
    if (!isTrustedRendererUrl(targetUrl)) event.preventDefault()
  })
  if (app.isPackaged) void window.loadFile(packagedWebPath, { hash: '/search' })
  else void window.loadURL(developmentWebUrl)
}

ipcMain.handle('miao-video-ready', async event => {
  if (!isTrustedRendererUrl(event.senderFrame?.url ?? '')) throw new Error('UNTRUSTED_RENDERER')
  const video = videoOutputs.get(event.sender.id)
  if (!video) throw new Error('NATIVE_VIDEO_UNAVAILABLE')
  video.start()
  video.configured ??= mediaWorker.request('nativePlayer.configureVideo', { receiverPath: video.receiverPath, localPath: video.localPath }).catch(error => { video.configured = undefined; throw error })
  return video.configured
})

async function nativePlayerRequest(method, payload) {
  await ensureMediaRuntime(method === 'nativePlayer.open')
  if (method === 'nativePlayer.open') {
    const snapshot = await nativeHost.request('nativePlayer.snapshot', {})
    if (/NATIVE_CALL_TIMEOUT:|WorkTimeout\(/.test(snapshot.error ?? '')) {
      try {
        await nativeHost.request('system.prepareMediaRestart', {})
        await mediaWorker.restart(); await ensureMediaRuntime(true)
        await nativeHost.request('system.abandonPlayback', {})
        await nativeHost.request('system.restoreMediaRuntime', {})
      } catch (error) { await nativeHost.request('system.abortMediaRestart', { error: error.message }).catch(() => {}); throw error }
    }
  }
  const result = await nativeHost.request(method, payload)
  return { ...result, outputGeneration: [...videoOutputs.values()][0]?.generation ?? 0 }
}
async function changePlugin(method, payload) {
  await ensureMediaRuntime(true)
  if (!['plugins.activatePending', 'plugins.uninstall'].includes(method)) return nativeHost.request(method, payload)
  try {
    await nativeHost.request('system.prepareMediaRestart', { method, payload, excludePlugin: method === 'plugins.uninstall' ? payload.id : undefined })
    await mediaWorker.restart(); await ensureMediaRuntime(true)
    const result = await nativeHost.request(method, payload)
    await nativeHost.request('system.restoreMediaRuntime', {})
    return result
  } catch (error) {
    await nativeHost.request('system.abortMediaRestart', { error: error.message }).catch(() => {})
    throw error
  }
}

async function handleNativeRequest(event, method, payload = {}) {
  if (!isTrustedRendererUrl(event.senderFrame?.url ?? '')) throw new Error('UNTRUSTED_RENDERER')
  if (method === 'plugins.pickImport') {
    const result = await dialog.showOpenDialog({ title: '导入插件', properties: ['openFile'], filters: [{ name: 'miaoBBMusic 插件', extensions: ['mbplugin'] }] })
    return { path: result.canceled ? null : result.filePaths[0] ?? null }
  }
  if (method === 'plugins.call' && payload.method === 'plugin.exportFile') {
    const source = await nativeHost.request('plugins.call', { id: payload.id, method: 'plugin.storage.resolve', payload: payload.payload ?? {} })
    const selected = await dialog.showSaveDialog({ title: '导出插件文件', defaultPath: payload.payload?.suggestedName ?? 'export.dat' })
    if (selected.canceled || !selected.filePath) return { exported: false }
    await copyFile(source.path, selected.filePath)
    return { exported: true, path: selected.filePath }
  }
  if (method === 'plugins.call' && payload.method?.startsWith('nativePlayer.')) {
    await nativeHost.request('plugins.requireEnabled', { id: payload.id })
    return handleNativeRequest(event, payload.method, payload.payload ?? {})
  }
  if (method === 'nativePlayer.fullscreen') {
    const owner = BrowserWindow.fromWebContents(event.sender)
    owner?.setFullScreen(payload.fullscreen === true)
    return { fullscreen: payload.fullscreen === true }
  }
  if (method === 'nativePlayer.attachVideo') {
    const video = videoOutputs.get(event.sender.id)
    if (!video) throw new Error('NATIVE_VIDEO_UNAVAILABLE')
    video.start()
    video.configured ??= mediaWorker.request('nativePlayer.configureVideo', { receiverPath: video.receiverPath, localPath: video.localPath }).catch(error => { video.configured = undefined; throw error })
    await video.configured
    return { attached: true }
  }
  if (method === 'nativePlayer.videoLayout' || method === 'nativePlayer.detachVideo') return { attached: method !== 'nativePlayer.detachVideo' }
  if (method.startsWith('nativePlayer.')) return nativePlayerRequest(method, payload)
  if (['plugins.setEnabled', 'plugins.activatePending', 'plugins.uninstall'].includes(method)) return changePlugin(method, payload)
  return nativeHost.request(method, payload)
}
ipcMain.handle('miao-native-request', handleNativeRequest)

let stopConditions
app.whenReady().then(() => {
  void ensureMediaRuntime().catch(error => console.error(error.message))
  stopConditions = observePlatformConditions(nativeHost, powerMonitor)
  createWindow()
  app.on('activate', () => { if (BrowserWindow.getAllWindows().length === 0) createWindow() })
})

app.on('window-all-closed', () => { if (process.platform !== 'darwin') app.quit() })
app.on('before-quit', () => { stopConditions?.(); for (const video of videoOutputs.values()) video.close(); mediaWorker.close(); nativeHost.close?.() })
