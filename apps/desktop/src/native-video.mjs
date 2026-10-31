import { sharedTexture } from 'electron'
import { createRequire } from 'node:module'
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
const require = createRequire(import.meta.url)

export async function createNativeVideo(window, addonPath, onError, generation = 0) {
  const bridge = require(addonPath)
  const directory = await mkdtemp(join(tmpdir(), 'miaobb-video-'))
  const receiverPath = join(directory, 'frames.sock'), localPath = join(directory, 'worker.sock')
  const receiver = bridge.createReceiver(receiverPath)
  let closed = false, started = false, logged = false
  async function run() {
    while (!closed && !window.isDestroyed()) {
      let frame
      try {
        frame = await bridge.receiveFrame(receiver)
        if (closed || window.isDestroyed()) { bridge.releaseFrame(frame.token); break }
        if (process.env.MIAOBB_VIDEO_DEBUG && !logged) { console.error("NATIVE_FRAME", JSON.stringify(frame)); logged = true }
        let released = false
        const release = () => { if (!released) { released = true; bridge.releaseFrame(frame.token) } }
        let imported
        try {
          imported = sharedTexture.importSharedTexture({
            textureInfo: {
              pixelFormat: frame.pixelFormat, codedSize: { width: frame.width, height: frame.height }, timestamp: frame.timestamp,
              visibleRect: { x: frame.crop[0], y: frame.crop[1], width: frame.crop[2] || frame.width, height: frame.crop[3] || frame.height },
              colorSpace: nativeColorSpace(frame.color),
              handle: { nativePixmap: {
                planes: frame.planes,
                modifier: frame.modifier, supportsZeroCopyWebGpuImport: false,
              } },
            },
            allReferencesReleased: release,
          })
          await sharedTexture.sendSharedTexture({ frame: window.webContents.mainFrame, importedSharedTexture: imported }, { generation, epoch: frame.epoch, ptsUs: frame.timestamp, color: frame.color, masteringDisplay: frame.masteringDisplay, contentLight: frame.contentLight })
        } catch (error) { if (!imported) release(); throw error }
        finally { imported?.release() }
      } catch (error) {
        if (!closed) onError(error)
        break
      }
    }
  }
  return {
    receiverPath, localPath, generation,
    start() { if (!started) { started = true; void run() } },
    close() { if (closed) return; closed = true; bridge.closeReceiver(receiver); void rm(directory, { recursive: true, force: true }) },
  }
}

function nativeColorSpace([primaries, transfer, matrix, range]) {
  return {
    primaries: ({ 1: 'bt709', 4: 'bt470m', 5: 'bt470bg', 6: 'smpte170m', 7: 'smpte240m', 8: 'film', 9: 'bt2020', 10: 'smptest428-1', 11: 'smptest431-2', 12: 'p3', 22: 'ebu-3213-e' })[primaries] ?? 'bt709',
    transfer: ({ 1: 'bt709', 4: 'gamma22', 5: 'gamma28', 6: 'smpte170m', 7: 'smpte240m', 8: 'linear', 9: 'log', 10: 'log-sqrt', 11: 'iec61966-2-4', 12: 'bt1361-ecg', 13: 'srgb', 14: 'bt2020-10', 15: 'bt2020-12', 16: 'pq', 17: 'smptest428-1', 18: 'hlg' })[transfer] ?? 'bt709',
    matrix: ({ 0: 'rgb', 1: 'bt709', 4: 'fcc', 5: 'bt470bg', 6: 'smpte170m', 7: 'smpte240m', 8: 'ycocg', 9: 'bt2020-ncl', 11: 'ydzdx' })[matrix] ?? 'bt709',
    range: range === 2 ? 'full' : range === 1 ? 'limited' : 'derived',
  }
}
